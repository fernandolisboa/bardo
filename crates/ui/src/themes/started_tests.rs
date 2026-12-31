//! From an idea approved on Themes to its video, one press away (issue
//! #964): from the line that says it started, from the idea's card and
//! from the list of videos.

use bardo_app::bardo_domain::{
    ChannelDraft, Stage, ThemeId, ThemeStatus, UiStyle, VideoProjectId, WorldItemDraft,
    WorldItemId, WorldKind, WorldPick,
};
use bardo_app::{Destination, GuidePlace, Removable};
use gpui_kit::{Bounds, Entity, Modifiers, Pixels, TestAppContext};

use super::ThemesScreen;
use crate::attention_tests::shell_over;
use crate::covered_tests::Screen;
use crate::kit::reach::seen;
use crate::{headless, kit, layout};

const THEMES: GuidePlace = GuidePlace::Screen(Destination::Themes);
const WIDTHS: [(f32, f32); 2] = [(1260., 780.), (crate::MIN_WIDTH, crate::MIN_HEIGHT)];

/// Themes over a channel with a niche and no idea.
fn on_themes<'a>(cx: &'a mut TestAppContext) -> (Entity<ThemesScreen>, Screen<'a>) {
    let bardo = headless::bardo();
    bardo
        .create_channel(ChannelDraft {
            name: "Abyss".into(),
            niche: "deep sea creatures".into(),
            ..ChannelDraft::default()
        })
        .unwrap();
    let (shell, cx) = shell_over(bardo, cx);
    let themes = shell.read_with(cx, |shell, _| shell.themes_for_tests());
    (themes, Screen { shell, cx })
}

/// Adds an idea of the user's own, as the form does.
fn write(themes: &Entity<ThemesScreen>, title: &str, screen: &mut Screen) -> ThemeId {
    themes.update_in(screen.cx, |themes, window, cx| {
        themes.start_own_idea(window, cx);
        let field = themes.own_idea.as_ref().unwrap().title.clone();
        field.update(cx, |field, cx| {
            field.set_value(title.to_owned(), window, cx)
        });
        themes.save_own_idea(true, window, cx);
    });
    screen.cx.run_until_parked();
    themes.read_with(screen.cx, |themes, _| {
        let view = themes.view.as_ref().unwrap();
        let idea = view.themes.iter().find(|idea| idea.idea().title() == title);
        idea.expect("the idea").id
    })
}

/// A place of the open project's World.
fn harbour(themes: &Entity<ThemesScreen>, screen: &mut Screen) -> WorldItemId {
    let bardo = themes.read_with(screen.cx, |themes, _| themes.bardo.clone());
    bardo.read_with(screen.cx, |bardo, _| {
        let project = bardo.open_project().unwrap().unwrap().id;
        let draft = WorldItemDraft {
            name: "Harbour".into(),
            appearance: "A harbour at dawn, wooden boats".into(),
            ..WorldItemDraft::default()
        };
        let item = bardo.create_world_item(Some(project), WorldKind::Place, draft);
        item.unwrap().id
    })
}

/// Where the idea stands in the list.
fn place(themes: &Entity<ThemesScreen>, id: ThemeId, screen: &mut Screen) -> usize {
    themes.read_with(screen.cx, |themes, _| {
        let view = themes.view.as_ref().unwrap();
        view.themes.iter().position(|idea| idea.id == id).unwrap()
    })
}

/// The video that `id` started.
fn video(themes: &Entity<ThemesScreen>, id: ThemeId, screen: &mut Screen) -> VideoProjectId {
    themes.read_with(screen.cx, |themes, _| {
        let view = themes.view.as_ref().unwrap();
        let mut videos = view.projects.iter();
        videos.find(|video| video.theme == Some(id)).unwrap().id
    })
}

fn find(what: String, screen: &mut Screen) -> Option<Bounds<Pixels>> {
    // Test only, and a handful of names.
    screen.cx.debug_bounds(what.leak())
}

fn press(what: String, said: &str, screen: &mut Screen) {
    let at = find(what.clone(), screen).unwrap_or_else(|| panic!("{said}: no {what}"));
    screen.cx.simulate_click(at.center(), Modifiers::none());
    screen.cx.run_until_parked();
}

/// Who leads the window, and how many more ask to. A change of who leads
/// takes a frame to settle.
fn led(screen: &mut Screen) -> (Option<kit::Lead>, usize) {
    for _ in 0..2 {
        screen.cx.update(|window, cx| window.draw(cx).clear(cx));
    }
    kit::lead::on_screen()
}

/// Leaves Themes and comes back.
fn come_back(style: UiStyle, screen: &mut Screen) {
    let overview = GuidePlace::Screen(Destination::Overview);
    screen.open(style, overview, 1260., 1600.);
    screen.open(style, THEMES, 1260., 1600.);
}

/// The window shows `video` on its first stage.
fn opened(video: VideoProjectId, said: &str, screen: &mut Screen) {
    let shell = screen.shell.clone();
    let place = shell.read_with(screen.cx, |shell, _| shell.screen_for_tests());
    assert_eq!(place, Destination::Videos, "{said}");
    let projects = shell.read_with(screen.cx, |shell, _| shell.projects_for_tests());
    projects.read_with(screen.cx, |projects, _| {
        assert_eq!(projects.open_video(), Some(video), "{said}");
        assert_eq!(projects.current_stage(), Some(Stage::Script), "{said}");
    });
}

#[gpui_kit::test]
fn an_approved_idea_leads_to_its_video(cx: &mut TestAppContext) {
    let (themes, mut screen) = on_themes(cx);
    let screen = &mut screen;
    for style in UiStyle::ALL {
        for (width, height) in WIDTHS {
            let said = format!("{style:?} at {width}");
            screen.open(*style, THEMES, width, height);
            let idea = write(&themes, &said, screen);
            let ix = place(&themes, idea, screen);
            assert!(find(format!("theme-not-ranked-{ix}"), screen).is_some());
            // The list may have it under the fold.
            themes.update_in(screen.cx, |themes, window, cx| {
                themes.approve(idea, window, cx);
            });
            screen.cx.run_until_parked();
            let at = find("open-started-video".into(), screen).expect("Open video");
            assert!(
                at.right() <= kit::fixed(width) && at.bottom() <= kit::fixed(height),
                "{said}: {at:?}"
            );
            let (lead, contested) = led(screen);
            assert_eq!((lead, contested), (Some(kit::Lead::Decision), 0), "{said}");
            let ix = place(&themes, idea, screen);
            assert!(
                find(format!("theme-not-ranked-{ix}"), screen).is_none(),
                "{said}: an approved idea is asked for a ranking"
            );
            let video = video(&themes, idea, screen);
            press("open-started-video".into(), &said, screen);
            opened(video, &said, screen);
        }
    }
}

#[gpui_kit::test]
fn approve_and_open_with_the_pointer_and_the_keyboard(cx: &mut TestAppContext) {
    let (themes, mut screen) = on_themes(cx);
    let screen = &mut screen;
    let (width, height) = (1260., 1600.);
    screen.open(UiStyle::Bancada, THEMES, width, height);
    let first = write(&themes, "The squid that glows", screen);
    press("approve-theme-0".into(), "Approve", screen);
    let first_video = video(&themes, first, screen);
    let second = write(&themes, "The whale that fell", screen);
    themes.update_in(screen.cx, |themes, window, cx| {
        themes.approve(second, window, cx);
    });
    let second_video = video(&themes, second, screen);

    for style in UiStyle::ALL {
        // An idea's card, long after it was approved.
        let said = format!("{style:?}, the card");
        come_back(*style, screen);
        assert!(
            find("open-started-video".into(), screen).is_none(),
            "{said}"
        );
        let ix = place(&themes, first, screen);
        press(format!("open-theme-video-{ix}"), &said, screen);
        opened(first_video, &said, screen);

        // The list has the newest first.
        for (row, video) in [(0, second_video), (1, first_video)] {
            let said = format!("{style:?}, row {row}");
            come_back(*style, screen);
            press(format!("themes-video-{row}"), &said, screen);
            opened(video, &said, screen);
            come_back(*style, screen);
            screen.reach(&said, |screen| find(format!("themes-video-{row}"), screen));
            screen.enter();
            opened(video, &said, screen);
        }
    }
}

#[gpui_kit::test]
fn a_deleted_videos_idea_offers_another_and_no_way_to_it(cx: &mut TestAppContext) {
    let (themes, mut screen) = on_themes(cx);
    let screen = &mut screen;
    screen.open(UiStyle::Bancada, THEMES, 1260., 1600.);
    let idea = write(&themes, "The squid that glows", screen);
    press("approve-theme-0".into(), "Approve", screen);
    let gone = video(&themes, idea, screen);
    let bardo = themes.read_with(screen.cx, |themes, _| themes.bardo.clone());
    bardo.update(screen.cx, |bardo, _| {
        let target = Removable::Video(gone);
        let deletion = bardo.deletion(target, "The squid that glows", true);
        deletion.unwrap().run().unwrap();
    });
    come_back(UiStyle::Bancada, screen);
    assert!(find("open-theme-video-0".into(), screen).is_none());
    assert!(find("themes-video-0".into(), screen).is_none());

    themes.update_in(screen.cx, |themes, window, cx| {
        themes.start_again(idea, window, cx)
    });
    screen.cx.run_until_parked();
    let again = video(&themes, idea, screen);
    press("open-started-video".into(), "started again", screen);
    opened(again, "started again", screen);
}

#[gpui_kit::test]
fn open_video_leads_until_something_else_is_done(cx: &mut TestAppContext) {
    let (themes, mut screen) = on_themes(cx);
    let screen = &mut screen;
    screen.open(UiStyle::Bancada, THEMES, 1260., 1600.);
    write(&themes, "The squid that glows", screen);
    press("approve-theme-0".into(), "Approve", screen);
    assert_eq!(led(screen).0, Some(kit::Lead::Decision));
    themes.update_in(screen.cx, |themes, window, cx| {
        themes.start_own_idea(window, cx)
    });
    screen.cx.run_until_parked();
    // *Add* of the form leads now, and nothing else asks to.
    assert_eq!(led(screen), (Some(kit::Lead::Decision), 0));
    themes.update_in(screen.cx, |themes, _, cx| {
        themes.own_idea = None;
        cx.notify();
    });
    screen.cx.run_until_parked();
    assert_ne!(led(screen).0, Some(kit::Lead::Decision));
    assert!(find("open-started-video".into(), screen).is_some());
}

/// A form left open holds the lead when another idea is approved.
#[gpui_kit::test]
fn an_open_form_keeps_the_lead_over_open_video(cx: &mut TestAppContext) {
    let (themes, mut screen) = on_themes(cx);
    let screen = &mut screen;
    screen.open(UiStyle::Bancada, THEMES, 1260., 1600.);
    let ideas = ["The squid", "The whale", "The crab"].map(|title| write(&themes, title, screen));
    let edited = ideas[2];
    themes.update_in(screen.cx, |themes, window, cx| {
        themes.start_own_idea(window, cx);
        themes.approve(ideas[0], window, cx);
    });
    assert_eq!(led(screen), (Some(kit::Lead::Decision), 0), "own idea");
    themes.update_in(screen.cx, |themes, window, cx| {
        themes.own_idea = None;
        let view = themes.view.as_ref().unwrap();
        let idea = view.themes.iter().find(|idea| idea.id == edited);
        let idea = idea.unwrap().clone();
        themes.start_edit(&idea, window, cx);
        themes.approve(ideas[1], window, cx);
    });
    assert_eq!(led(screen), (Some(kit::Lead::Decision), 0), "edit");
}

/// Approve with the keyboard: *Open video* has the focus, so that Enter
/// again opens it, and the keyboard is not lost with the button pressed.
#[gpui_kit::test]
fn the_keyboard_goes_from_approve_to_open_video(cx: &mut TestAppContext) {
    let (themes, mut screen) = on_themes(cx);
    let screen = &mut screen;
    for style in UiStyle::ALL {
        for (width, height) in WIDTHS {
            let said = format!("{style:?} at {width}");
            screen.open(*style, THEMES, width, height);
            let idea = write(&themes, &said, screen);
            let ix = place(&themes, idea, screen);
            screen.reach(&said, |screen| find(format!("approve-theme-{ix}"), screen));
            screen.enter();
            let video = video(&themes, idea, screen);
            let open = find("open-started-video".into(), screen).expect("Open video");
            let focused = screen.cx.update(|window, cx| seen::focused(window, cx));
            let focused = focused.unwrap_or_else(|| panic!("{said}: the focus is lost"));
            assert!(
                open.contains(&focused.bounds.center()),
                "{said}: {:?}",
                focused.bounds
            );
            screen.enter();
            opened(video, &said, screen);
        }
    }
}

/// "Idea added. Rank the ideas…" is about an idea that waits for a ranking.
#[gpui_kit::test]
fn the_added_line_goes_with_what_was_added(cx: &mut TestAppContext) {
    let (themes, mut screen) = on_themes(cx);
    let screen = &mut screen;
    screen.open(UiStyle::Bancada, THEMES, 1260., 1600.);
    let said = |screen: &mut Screen| find("own-idea-saved".into(), screen).is_some();
    let other = write(&themes, "The whale that fell", screen);

    let approved = write(&themes, "The squid that glows", screen);
    assert!(said(screen));
    themes.update_in(screen.cx, |themes, _, cx| themes.discard(other, cx));
    screen.cx.run_until_parked();
    assert!(said(screen), "another idea went");
    themes.update_in(screen.cx, |themes, window, cx| {
        themes.approve(approved, window, cx);
    });
    screen.cx.run_until_parked();
    assert!(!said(screen), "approved");

    let discarded = write(&themes, "The crab with a hat", screen);
    assert!(said(screen));
    themes.update_in(screen.cx, |themes, _, cx| themes.discard(discarded, cx));
    screen.cx.run_until_parked();
    assert!(!said(screen), "discarded");

    write(&themes, "The eel that sings", screen);
    assert!(said(screen));
    themes.update_in(screen.cx, |themes, window, cx| {
        let view = themes.view.as_ref().unwrap();
        let mut ideas = view.themes.iter();
        let idea = ideas
            .find(|idea| idea.status() == ThemeStatus::Suggested)
            .unwrap()
            .clone();
        themes.start_edit(&idea, window, cx);
        themes.save_edit(window, cx);
    });
    screen.cx.run_until_parked();
    assert!(!said(screen), "edited");
}

/// What is typed under *Who appears* and not saved goes with the video.
#[gpui_kit::test]
fn open_video_keeps_an_instruction_typed_under_who_appears(cx: &mut TestAppContext) {
    let (themes, mut screen) = on_themes(cx);
    let screen = &mut screen;
    let item = harbour(&themes, screen);
    screen.open(UiStyle::Bancada, THEMES, 1260., 1600.);
    let idea = write(&themes, "The squid that glows", screen);
    press("approve-theme-0".into(), "Approve", screen);
    let video = video(&themes, idea, screen);
    let panel = themes.read_with(screen.cx, |themes, _| themes.who_appears.clone());
    panel.update_in(screen.cx, |panel, window, cx| {
        panel.pick_and_type_for_tests(item, "seen from the sea", window, cx)
    });
    // *Save* of the instruction leads while it waits.
    assert_eq!(led(screen), (Some(kit::Lead::Decision), 0));
    press("open-started-video".into(), "typed", screen);
    opened(video, "typed", screen);
    let bardo = themes.read_with(screen.cx, |themes, _| themes.bardo.clone());
    let shown = bardo.read_with(screen.cx, |bardo, _| bardo.who_appears(video).unwrap());
    let said: Vec<&str> = shown.picked.iter().map(|(_, said)| said.as_str()).collect();
    assert_eq!(said, ["seen from the sea"]);
}

/// One too long to save keeps the user on Themes, with the reason in view
/// and what was typed.
#[gpui_kit::test]
fn an_instruction_too_long_is_said_before_the_video_opens(cx: &mut TestAppContext) {
    let (themes, mut screen) = on_themes(cx);
    let screen = &mut screen;
    let item = harbour(&themes, screen);
    screen.open(
        UiStyle::Bancada,
        THEMES,
        crate::MIN_WIDTH,
        crate::MIN_HEIGHT,
    );
    let first = write(&themes, "The squid that glows", screen);
    let second = write(&themes, "The whale that fell", screen);
    themes.update_in(screen.cx, |themes, window, cx| {
        themes.approve(first, window, cx);
        let long = "a".repeat(WorldPick::MAX_INSTRUCTION_CHARS + 1);
        themes.who_appears.update(cx, |panel, cx| {
            panel.pick_and_type_for_tests(item, &long, window, cx)
        });
    });
    screen.cx.run_until_parked();
    let video = video(&themes, first, screen);
    themes.update_in(screen.cx, |themes, window, cx| {
        layout::show_in_inspector(Destination::Themes, cx);
        let end = themes.list_scroll.max_offset();
        themes.list_scroll.set_offset(-end);
        themes.open_video(video, window, cx);
        assert_eq!(themes.approve(second, window, cx), None);
        assert_eq!(themes.list_scroll.offset(), gpui_kit::Point::default());
        assert!(layout::inspector_closed(cx));
        assert!(themes.who_appears.read(cx).dirty(cx));
        assert_eq!(themes.started.as_ref().unwrap().video, video);
    });
    screen.cx.run_until_parked();
    let place = screen
        .shell
        .read_with(screen.cx, |shell, _| shell.screen_for_tests());
    assert_eq!(place, Destination::Themes);
}

#[gpui_kit::test]
fn approving_down_the_list_brings_the_way_to_the_video_into_view(cx: &mut TestAppContext) {
    let (themes, mut screen) = on_themes(cx);
    let screen = &mut screen;
    let ideas: Vec<ThemeId> = (0..8)
        .map(|ix| write(&themes, &format!("Idea number {ix}"), screen))
        .collect();
    let down = |screen: &mut Screen| {
        themes.update(screen.cx, |themes, cx| {
            let end = themes.list_scroll.max_offset();
            assert!(end.y > Pixels::ZERO, "the list does not scroll");
            themes.list_scroll.set_offset(-end);
            cx.notify();
        });
        screen.cx.run_until_parked();
    };
    let in_view = |said: &str, height: f32, screen: &mut Screen| {
        screen.cx.run_until_parked();
        let at = find("open-started-video".into(), screen).expect("Open video");
        assert!(
            at.top() >= Pixels::ZERO && at.bottom() <= kit::fixed(height),
            "{said}: {at:?}"
        );
    };
    let mut ideas = ideas.into_iter();
    for style in UiStyle::ALL {
        for (width, height) in WIDTHS {
            let said = format!("{style:?} at {width}");
            screen.open(*style, THEMES, width, height);
            down(screen);
            let idea = ideas.next().unwrap();
            themes.update_in(screen.cx, |themes, window, cx| {
                themes.approve(idea, window, cx);
            });
            in_view(&said, height, screen);

            let gone = video(&themes, idea, screen);
            let title = themes.read_with(screen.cx, |themes, _| {
                themes.started.as_ref().unwrap().title.clone()
            });
            let bardo = themes.read_with(screen.cx, |themes, _| themes.bardo.clone());
            bardo.update(screen.cx, |bardo, _| {
                let deletion = bardo.deletion(Removable::Video(gone), &title, true);
                deletion.unwrap().run().unwrap();
            });
            down(screen);
            themes.update_in(screen.cx, |themes, window, cx| {
                themes.start_again(idea, window, cx)
            });
            in_view(&format!("{said}, another"), height, screen);
        }
    }
}

/// An idea that waits is found by its title in *Search or go to…*, from
/// another screen and in another channel and niche than the ones shown, and
/// its card has the keyboard, whole and in view (#1019).
#[gpui_kit::test]
fn an_idea_found_in_the_search_opens_on_itself(cx: &mut TestAppContext) {
    let (themes, mut screen) = on_themes(cx);
    let screen = &mut screen;
    screen.open(UiStyle::Bancada, THEMES, 1260., 1600.);
    let sought = write(&themes, "The squid that glows", screen);
    // Newer ones stand over it.
    for n in 0..8 {
        write(&themes, &format!("Another idea, {n}"), screen);
    }
    let bardo = themes.read_with(screen.cx, |themes, _| themes.bardo.clone());
    let other = bardo.read_with(screen.cx, |bardo, _| {
        let draft = ChannelDraft {
            name: "Bones".into(),
            niche: "dinosaurs".into(),
            ..ChannelDraft::default()
        };
        bardo.create_channel(draft).unwrap().id
    });
    for style in UiStyle::ALL {
        for (width, height) in WIDTHS {
            let said = format!("{style:?} at {width}");
            screen.open(*style, THEMES, width, height);
            themes.update_in(screen.cx, |themes, window, cx| {
                themes.reload_channels(window, cx);
                themes.show_channel(other, window, cx);
                assert!(themes.view.as_ref().unwrap().themes.is_empty());
            });
            let overview = GuidePlace::Screen(Destination::Overview);
            screen.open(*style, overview, width, height);
            screen.cx.simulate_keystrokes("ctrl-k");
            screen.cx.simulate_input("squid that glows");
            screen.cx.simulate_keystrokes("enter");
            screen.cx.run_until_parked();
            for _ in 0..3 {
                screen.cx.update(|window, cx| window.draw(cx).clear(cx));
                screen.cx.run_until_parked();
            }
            let shell = screen.shell.clone();
            let at = shell.read_with(screen.cx, |shell, _| shell.screen_for_tests());
            assert_eq!(at, Destination::Themes, "{said}");
            let ix = place(&themes, sought, screen);
            themes.update_in(screen.cx, |themes, window, cx| {
                assert!(themes.sought_keys.is_focused(window), "{said}");
                assert_eq!(themes.shown(cx).1.as_deref(), Some("deep sea creatures"));
            });
            let card = find(format!("theme-{ix}"), screen).expect("its card");
            assert!(
                card.top() >= kit::fixed(0.) && card.top() < kit::fixed(height * 0.8),
                "{said}: {card:?}"
            );
            let approve = find(format!("approve-theme-{ix}"), screen).unwrap();
            assert!(
                approve.bottom() <= kit::fixed(height),
                "{said}: {approve:?}"
            );
            // Tab goes on to its own buttons.
            let (_, seen) = screen.key("tab", &said);
            assert!(approve.contains(&seen.bounds.center()), "{said}: {seen:?}");
        }
    }
}
