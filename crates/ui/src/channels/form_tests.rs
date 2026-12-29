//! What Channels opens on, what a new channel asks for and when *Save* is
//! on (issue #871).

use bardo_app::bardo_domain::{ProjectDraft, ScenesForm, TourId, UiStyle};
use bardo_app::{Destination, SaveBar};
use gpui_kit::{TestAppContext, VisualTestContext, size};

use super::*;
use crate::form_tests::{check, check_measures, press, screen};
use crate::headless;

const SAVE: &str = "save-channel";
const EXTRAS: [&str; 5] = [
    "channel-look",
    "channel-videos",
    "channel-production",
    "channel-editing",
    "channel-graphics",
];

fn channel(bardo: &Bardo, name: &str) -> ChannelId {
    let draft = ChannelDraft {
        name: name.into(),
        ..ChannelDraft::default()
    };
    bardo.create_channel(draft).unwrap().id
}

fn project(bardo: &Bardo, name: &str) {
    let draft = ProjectDraft {
        name: name.into(),
        ..ProjectDraft::default()
    };
    bardo.create_project(draft).unwrap();
}

fn name(screen: &Entity<ChannelsScreen>, name: &str, cx: &mut VisualTestContext) {
    screen.update_in(cx, |screen, window, cx| {
        let name = name.to_owned();
        screen
            .name
            .update(cx, |input, cx| input.set_value(name, window, cx));
        cx.notify();
    });
}

fn reload(screen: &Entity<ChannelsScreen>, cx: &mut VisualTestContext) {
    screen.update_in(cx, |screen, window, cx| screen.reload(window, cx));
}

fn shown(screen: &Entity<ChannelsScreen>, cx: &mut VisualTestContext) -> Option<ChannelId> {
    screen.read_with(cx, |screen, _| screen.editing)
}

#[gpui_kit::test]
fn save_follows_the_form(cx: &mut TestAppContext) {
    let (screen, cx) = screen(headless::bardo(), ChannelsScreen::new, cx);
    let bar = |cx: &mut VisualTestContext| screen.read_with(cx, |screen, cx| screen.bar(cx));

    let nameless = SaveBar::Missing(Text::ChannelFieldError(ChannelFieldError::NameRequired));
    check(SAVE, bar(cx), nameless, true, cx);
    press(SAVE, cx);
    assert_eq!(shown(&screen, cx), None);
    name(&screen, "Abyss", cx);
    check(SAVE, bar(cx), SaveBar::Changed, true, cx);

    press(SAVE, cx);
    let id = shown(&screen, cx).expect("it was saved");
    assert_eq!(bar(cx), SaveBar::Unchanged);
    screen.update_in(cx, |screen, window, cx| screen.edit(id, window, cx));
    check(SAVE, bar(cx), SaveBar::Unchanged, false, cx);
    name(&screen, "Abyss at night", cx);
    check(SAVE, bar(cx), SaveBar::Changed, false, cx);
    name(&screen, "", cx);
    check(SAVE, bar(cx), nameless, false, cx);
}

#[gpui_kit::test]
fn it_opens_on_the_channel_used_last_and_stays_where_the_user_went(cx: &mut TestAppContext) {
    let bardo = headless::bardo();
    project(&bardo, "Science");
    let (space, deep) = (channel(&bardo, "Space"), channel(&bardo, "Abyss"));
    let (screen, cx) = screen(bardo, ChannelsScreen::new, cx);
    assert_eq!(shown(&screen, cx), Some(deep), "the first by name");
    let bar = |cx: &mut VisualTestContext| screen.read_with(cx, |screen, cx| screen.bar(cx));
    assert_eq!(bar(cx), SaveBar::Unchanged, "opening is no edit");

    // A channel picked, or *New channel*, stays over a reload.
    screen.update_in(cx, |screen, window, cx| screen.edit(space, window, cx));
    reload(&screen, cx);
    assert_eq!(shown(&screen, cx), Some(space));
    screen.update_in(cx, |screen, window, cx| screen.start_new(window, cx));
    reload(&screen, cx);
    assert_eq!(shown(&screen, cx), None);

    // Another project opens on a channel of its own, or on a blank form.
    let bardo = screen.read_with(cx, |screen, _| screen.bardo.clone());
    bardo.update(cx, |bardo, _| project(bardo, "Cooking"));
    reload(&screen, cx);
    assert_eq!(shown(&screen, cx), None);
    let bread = bardo.update(cx, |bardo, _| channel(bardo, "Bread"));
    reload(&screen, cx);
    assert_eq!(shown(&screen, cx), Some(bread));
}

#[gpui_kit::test]
fn what_changed_elsewhere_shows_and_what_is_typed_stays(cx: &mut TestAppContext) {
    let bardo = headless::bardo();
    let deep = channel(&bardo, "Abyss");
    let (screen, cx) = screen(bardo, ChannelsScreen::new, cx);
    let bardo = screen.read_with(cx, |screen, _| screen.bardo.clone());
    let rename = |to: &str, cx: &mut VisualTestContext| {
        bardo.update(cx, |bardo, _| {
            let mut draft = ChannelDraft::from(&bardo.channels().unwrap()[0].details);
            draft.name = to.into();
            bardo.update_channel(deep, draft).unwrap();
        });
        reload(&screen, cx);
    };
    let typed = |cx: &mut VisualTestContext| {
        screen.read_with(cx, |screen, cx| screen.name.read(cx).value().to_string())
    };
    rename("The abyss", cx);
    assert_eq!(typed(cx), "The abyss");
    let bar = screen.read_with(cx, |screen, cx| screen.bar(cx));
    assert_eq!(bar, SaveBar::Unchanged);
    name(&screen, "Down there", cx);
    rename("Abyss", cx);
    assert_eq!(typed(cx), "Down there", "an edit is never thrown away");
}

#[gpui_kit::test]
fn a_new_channel_shows_what_it_needs_and_says_the_rest_in_a_few_lines(cx: &mut TestAppContext) {
    let (screen, cx) = screen(headless::bardo(), ChannelsScreen::new, cx);
    let values = |id: &str| -> &'static str { format!("{id}-values").leak() };
    let mut wrapped = false;
    for style in [UiStyle::Bancada, UiStyle::Palco, UiStyle::Caderno] {
        cx.update(|_, cx| crate::layout::show(style, ScenesForm::Table, cx));
        for width in [640., 1400.] {
            cx.simulate_resize(size(kit::fixed(width), kit::fixed(1000.)));
            cx.run_until_parked();
            for id in EXTRAS {
                let line = cx.debug_bounds(values(id));
                let line = line.unwrap_or_else(|| panic!("{id}, {style:?} at {width}"));
                // Cut at three lines, and not at one (#975).
                assert!(line.size.height < kit::fixed(69.), "{line:?} of {id}");
                wrapped |= line.size.height > kit::fixed(26.);
                assert!(line.right() <= kit::fixed(width), "{line:?} of {id}");
            }
        }
    }
    assert!(wrapped);
    let said = screen.read_with(cx, |screen, cx| screen.values(Extra::Videos, cx));
    assert!(
        said.contains(": ") && said.contains(kit::SEPARATOR),
        "{said}"
    );

    // Its name opens and closes it.
    press("channel-look", cx);
    assert!(cx.debug_bounds(values("channel-look")).is_none());
    press("channel-look", cx);
    assert!(cx.debug_bounds(values("channel-look")).is_some());

    // Saved, it is a channel like any other: all of it shows.
    name(&screen, "Abyss", cx);
    press(SAVE, cx);
    for id in EXTRAS {
        assert!(cx.debug_bounds(values(id)).is_none(), "{id}");
        assert!(cx.debug_bounds(id).is_none(), "{id}");
    }
}

/// A value typed wrong in a closed group would be refused with nothing on
/// screen to correct.
#[gpui_kit::test]
fn a_group_with_something_wrong_in_it_opens(cx: &mut TestAppContext) {
    let (screen, cx) = screen(headless::bardo(), ChannelsScreen::new, cx);
    name(&screen, "Abyss", cx);
    screen.update_in(cx, |screen, window, cx| {
        let long = "a".repeat(20_000);
        screen
            .aesthetic_notes
            .update(cx, |input, cx| input.set_value(long, window, cx));
        cx.notify();
    });
    press(SAVE, cx);
    assert_eq!(shown(&screen, cx), None);
    assert!(cx.debug_bounds("channel-look").is_some());
    assert!(cx.debug_bounds("channel-look-values").is_none());
}

/// The colour that was refused opened its group far below, out of sight.
#[gpui_kit::test]
fn a_colour_refused_brings_its_group_into_view_and_it_still_closes(cx: &mut TestAppContext) {
    let (screen, cx) = screen(headless::bardo(), ChannelsScreen::new, cx);
    cx.simulate_resize(size(kit::fixed(640.), kit::fixed(600.)));
    name(&screen, "Abyss", cx);
    screen.update_in(cx, |screen, window, cx| {
        let graphics = screen.graphics.clone();
        graphics.update(cx, |form, cx| form.type_a_wrong_colour(window, cx));
    });
    // Pressed again, it opens no twice over.
    for _ in 0..2 {
        screen.update(cx, |screen, _| {
            screen.form_scroll.set_offset(point(px(0.), px(0.)))
        });
        press(SAVE, cx);
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        let view = screen.read_with(cx, |screen, _| screen.form_scroll.bounds());
        let colour = cx.debug_bounds("graphics-colour-0").unwrap();
        assert!(
            colour.top() >= view.top() && colour.bottom() <= view.bottom(),
            "{colour:?} out of {view:?}"
        );
        // With the line that says what is wrong with it, under it.
        let why = cx.debug_bounds("field-error").unwrap();
        assert!(why.top() >= colour.bottom());
        assert!(why.bottom() <= view.bottom(), "{why:?} out of {view:?}");
    }
    // Its name is above the colour: back into view before the press.
    let view = screen.read_with(cx, |screen, _| screen.form_scroll.bounds());
    let up = view.top() - cx.debug_bounds("channel-graphics").unwrap().top();
    screen.update(cx, |screen, cx| {
        let offset = screen.form_scroll.offset() + point(px(0.), up);
        screen.form_scroll.set_offset(offset);
        cx.notify();
    });
    press("channel-graphics", cx);
    assert!(cx.debug_bounds("channel-graphics-values").is_some());
}

/// Only the name of a closed group took the press, not the line under it.
#[gpui_kit::test]
fn a_closed_group_opens_by_its_values_too(cx: &mut TestAppContext) {
    let (_, cx) = screen(headless::bardo(), ChannelsScreen::new, cx);
    for (values, picker) in [
        ("channel-look-values", "channel-look"),
        ("channel-graphics-values", "channel-graphics"),
    ] {
        press(values, cx);
        assert!(cx.debug_bounds(values).is_none(), "{values} still shows");
        press(picker, cx);
        assert!(cx.debug_bounds(values).is_some(), "{values} is gone");
    }
}

/// The step that speaks of the themes and the look lit the niche alone on a
/// new channel, whose look is in a group of its own.
#[gpui_kit::test]
fn the_tour_lights_the_look_it_speaks_of(cx: &mut TestAppContext) {
    for saved in [false, true] {
        let bardo = headless::bardo();
        if saved {
            channel(&bardo, "Abyss");
        }
        let (screen, cx) = screen(bardo, ChannelsScreen::new, cx);
        reload(&screen, cx);
        screen.update(cx, |screen, cx| {
            screen.bardo.update(cx, |bardo, cx| {
                bardo
                    .start_tour(TourId::Channels, Destination::Channels, false)
                    .unwrap();
                cx.notify();
            });
        });
        let mut lit = Vec::new();
        while let Some(step) =
            screen.read_with(cx, |screen, cx| screen.bardo.read(cx).tour_step(false))
        {
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
            if let Some(TourAnchor::Control(control)) = step.anchor {
                let found = cx.update(|window, cx| {
                    crate::tour::find(TourAnchor::Control(control), window, cx)
                });
                assert!(found.is_some(), "nothing is lit for {control:?}");
                lit.push(control);
                if control == Control::ChannelLook {
                    let closed = cx.debug_bounds("channel-look-values");
                    assert!(closed.is_none(), "the look is lit closed");
                }
            }
            screen.update(cx, |screen, cx| {
                screen.bardo.update(cx, |bardo, cx| {
                    bardo.tour_next();
                    cx.notify();
                });
            });
        }
        assert!(lit.contains(&Control::ChannelLook), "{lit:?}");
    }
}

#[gpui_kit::test]
fn with_no_project_open_nothing_typed_turns_save_on(cx: &mut TestAppContext) {
    let bardo = headless::bardo();
    project(&bardo, "Science");
    bardo.open_loose_videos().unwrap();
    let (screen, cx) = screen(bardo, ChannelsScreen::new, cx);
    for typed in ["", "Abyss"] {
        name(&screen, typed, cx);
        let bar = screen.read_with(cx, |screen, cx| screen.bar(cx));
        assert_eq!(bar, SaveBar::Missing(Text::ChannelNeedsProject));
    }
}

#[gpui_kit::test]
fn a_frame_of_a_saved_channel_measures_each_part_a_few_times(cx: &mut TestAppContext) {
    let bardo = headless::bardo();
    let id = channel(&bardo, "Abyss");
    let (screen, cx) = screen(bardo, ChannelsScreen::new, cx);
    screen.update_in(cx, |screen, window, cx| {
        screen.reload(window, cx);
        screen.edit(id, window, cx);
    });
    check_measures(cx);
}

/// With a learned style in use, its panel is the deepest part of the form
/// (issue #947).
#[gpui_kit::test]
fn a_frame_of_a_channel_with_a_learned_style_measures_each_part_a_few_times(
    cx: &mut TestAppContext,
) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = headless::showcase(folder.path());
    let id = headless::channel_with_a_style(&bardo);
    let (screen, cx) = screen(bardo, ChannelsScreen::new, cx);
    screen.update_in(cx, |screen, window, cx| {
        screen.reload(window, cx);
        screen.edit(id, window, cx);
    });
    check_measures(cx);
}
