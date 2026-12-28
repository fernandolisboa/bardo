//! The narration's wave: a way through it, with the check's notes on it,
//! and the words and the notes following (issue #904).

use std::time::Duration;

use bardo_app::bardo_domain::{ScenesForm, ScriptText, WordTiming, WordTimings, spoken_words};
use gpui_kit::{
    Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px, size,
};

use super::publish_tests::{STYLES, on_stage};
use super::{ProjectsScreen, Stage};
use crate::{kit, layout};

fn settle(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    // What scrolls as it is drawn asks for the frame after.
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

/// Where the narration is, whether it plays, and the word spoken.
fn heard(
    screen: &Entity<ProjectsScreen>,
    cx: &mut VisualTestContext,
) -> (Duration, bool, Option<usize>) {
    screen.update(cx, |screen, _| {
        let player = screen.player.as_ref().unwrap();
        (
            player.position(),
            player.is_playing(),
            player.current_word(),
        )
    })
}

fn click_wave(share: f32, cx: &mut VisualTestContext) {
    let wave = cx.debug_bounds("player-wave").unwrap();
    let at = point(wave.left() + wave.size.width * share, wave.center().y);
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
}

#[gpui_kit::test]
fn the_wave_moves_the_narration_and_its_words_follow(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (screen, cx) = on_stage(folder.path(), Stage::Narration, cx);
    // The line works while the wave is made; then the wave is there.
    cx.executor().allow_parking();
    settle(cx);
    let length = screen.update(cx, |screen, _| {
        let (id, wave) = screen.wave.as_ref().unwrap();
        let view = screen.narration.as_ref().unwrap();
        assert_eq!(*id, view.narration.as_ref().unwrap().id);
        assert!(wave.is_some(), "the bundled ffmpeg made it");
        view.narration.as_ref().unwrap().duration
    });
    assert!(kit::bars() > 100, "{}", kit::bars());

    // A press held moves nothing until it lets go.
    let wave = cx.debug_bounds("player-wave").unwrap();
    cx.simulate_mouse_down(wave.center(), MouseButton::Left, Modifiers::default());
    settle(cx);
    assert!(screen.update(cx, |screen, _| screen.player.is_none()));
    cx.simulate_mouse_up(wave.center(), MouseButton::Left, Modifiers::default());
    settle(cx);
    assert!(heard(&screen, cx).0 > Duration::ZERO);

    // Two clicks: the moment, then Play.
    click_wave(0.5, cx);
    let (at, playing, word) = heard(&screen, cx);
    assert!(
        at.abs_diff(length / 2) < Duration::from_millis(50),
        "{at:?}"
    );
    assert!(!playing && word.is_some());
    screen.update(cx, |screen, cx| screen.toggle_playback(cx));
    click_wave(0.9, cx);
    let (_, playing, later) = heard(&screen, cx);
    assert!(playing, "it goes on playing from there");
    assert!(later > word);

    // A word moves the wave as well: it is the same player's place.
    screen.update(cx, |screen, cx| screen.play_from(3, cx));
    assert_eq!(heard(&screen, cx).2, Some(3));

    // Words as long as a line, so that they do not all show at once.
    screen.update(cx, |screen, cx| {
        let view = screen.narration.as_mut().unwrap();
        let narration = view.narration.as_mut().unwrap();
        let text = vec!["signal".repeat(12); narration.words.len()].join(" ");
        let words = (spoken_words(&text).into_iter())
            .zip(narration.words.as_slice())
            .map(|(text, word)| WordTiming {
                text,
                ..word.clone()
            })
            .collect();
        narration.words = WordTimings::restore(&text, words).unwrap();
        narration.text = ScriptText::new(&text).unwrap();
        cx.notify();
    });
    settle(cx);
    let scrolled =
        |cx: &mut VisualTestContext| screen.update(cx, |screen, _| screen.words_scroll.offset().y);
    let scroll_to_start = |cx: &mut VisualTestContext| {
        screen.update(cx, |screen, cx| {
            screen.words_scroll.set_offset(point(px(0.), px(0.)));
            cx.notify();
        });
        settle(cx);
    };
    // As it plays on, with nobody moving it.
    let plays_on_to = |share: f32, cx: &mut VisualTestContext| {
        screen.update(cx, |screen, cx| {
            let player = screen.player.as_mut().unwrap();
            player.seek(length.mul_f32(share)).unwrap();
            cx.notify();
        });
        settle(cx);
    };
    scroll_to_start(cx);
    click_wave(0.95, cx);
    let end = scrolled(cx);
    assert!(end < px(0.), "moved by the wave, its word comes into view");
    plays_on_to(0.5, cx);
    // What comes after the word can be read: it is not on the last line.
    let (_, _, word) = heard(&screen, cx);
    screen.update(cx, |screen, _| {
        let words = &screen.words_scroll;
        let line = words.bounds_for_item(word.unwrap()).unwrap();
        let after = line.bottom() + words.offset().y + line.size.height;
        assert!(after <= words.bounds().bottom(), "{line:?} in {words:?}");
    });
    let middle = scrolled(cx);
    assert!(end < middle && middle < px(0.), "the words follow");
    // The user looks at the start: the next word leaves them there.
    scroll_to_start(cx);
    plays_on_to(0.6, cx);
    assert_eq!(scrolled(cx), px(0.));
}

#[gpui_kit::test]
fn a_mark_plays_its_note_and_shows_it(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (screen, cx) = on_stage(folder.path(), Stage::Narration, cx);
    cx.executor().allow_parking();
    settle(cx);
    let marks =
        |screen: &ProjectsScreen, cx: &gpui_kit::App| screen.narration_marks(screen.bardo.read(cx));
    let found = screen.update(cx, |screen, cx| marks(screen, cx));
    // The two open notes, each at its moment; the one put aside has none.
    assert_eq!(found.len(), 2);
    assert!(found.iter().any(|mark| mark.serious));
    assert!(found.iter().all(|mark| !mark.picked));

    for style in STYLES {
        cx.update(|_, cx| layout::show(style, ScenesForm::Table, cx));
        for (width, height) in [(1260., 780.), (640., 600.)] {
            cx.simulate_resize(size(kit::fixed(width), kit::fixed(height)));
            settle(cx);
            screen.update(cx, |screen, cx| {
                screen.page_scroll.set_offset(point(px(0.), px(0.)));
                screen.narration_check.unfolded = false;
                screen.narration_check.picked = None;
                cx.notify();
            });
            settle(cx);
            // The silence: a small note, folded under the others.
            let minor = found.iter().find(|mark| !mark.serious).unwrap();
            let name: &'static str = match minor.number {
                0 => "player-mark-0",
                1 => "player-mark-1",
                _ => "player-mark-2",
            };
            let mark = cx.debug_bounds(name).unwrap();
            cx.simulate_click(mark.center(), Modifiers::default());
            settle(cx);
            let (at, playing, _) = heard(&screen, cx);
            assert!(playing);
            assert_eq!(at, minor.at.saturating_sub(Duration::from_secs(1)));
            let note = cx.debug_bounds("narration-note-picked").unwrap();
            let view = screen.update(cx, |screen, _| screen.page_scroll.bounds());
            assert!(
                note.top() >= view.top() && note.bottom() <= view.bottom(),
                "{note:?} out of {view:?}, {style:?} at {width}"
            );
            // The next mark is at hand: the wave stays over the note.
            let wave = cx.debug_bounds("player-wave").unwrap();
            assert!(
                wave.top() >= view.top() && wave.bottom() <= note.top(),
                "{wave:?} with {note:?} in {view:?}, {style:?} at {width}"
            );
        }
    }

    // Going elsewhere lets the note go.
    screen.update(cx, |screen, cx| screen.go_to(Duration::ZERO, cx));
    settle(cx);
    assert!(cx.debug_bounds("narration-note-picked").is_none());

    // Compared with another narration, its moments are not this one's.
    screen.update(cx, |screen, cx| {
        let check = screen.narration.as_mut().unwrap().check.as_mut();
        check.unwrap().review.as_mut().unwrap().outdated = true;
        assert!(marks(screen, cx).is_empty());
    });
}
