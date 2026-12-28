//! The first use on the Overview (#902): a fresh install reaches a first
//! idea through the three buttons alone, in every interface style, in both
//! languages and at the narrowest window.

use bardo_app::bardo_domain::{ChannelDraft, Provider, ScenesForm, UiLanguage, UiStyle};
use bardo_app::{Bardo, Destination, GuidePlace, PointerTarget, SettingsTab, ShowcasePlace};
use gpui_kit::{Entity, Modifiers, TestAppContext, VisualTestContext, size};

use crate::attention_tests::shell_at_first;
use crate::guide::GuideEvent;
use crate::shell::Shell;
use crate::{headless, kit, layout};

const STYLES: [UiStyle; 3] = [UiStyle::Bancada, UiStyle::Palco, UiStyle::Caderno];
/// Does something elsewhere that a step counts.
type Make = fn(&mut Bardo);

const OVERVIEW: GuidePlace = GuidePlace::Screen(Destination::Overview);

fn show(shell: &Entity<Shell>, place: GuidePlace, cx: &mut VisualTestContext) {
    shell.update_in(cx, |shell, window, cx| {
        shell.show_place(ShowcasePlace::Place(place), window, cx);
    });
    cx.run_until_parked();
}

fn press(what: &'static str, cx: &mut VisualTestContext) {
    let button = cx
        .debug_bounds(what)
        .unwrap_or_else(|| panic!("no {what} to press"));
    cx.simulate_click(button.center(), Modifiers::none());
    cx.run_until_parked();
}

fn wide(cx: &mut VisualTestContext) {
    cx.simulate_resize(size(kit::fixed(1280.), kit::fixed(800.)));
    cx.run_until_parked();
}

fn channel(bardo: &Bardo) {
    bardo
        .create_channel(ChannelDraft {
            name: "Abyss".into(),
            niche: "deep sea creatures".into(),
            ..ChannelDraft::default()
        })
        .unwrap();
}

fn writer(bardo: &mut Bardo) {
    bardo
        .save_provider_key(Provider::Claude, "sk-ant-api03-first-steps-0001")
        .unwrap();
}

fn ranking(bardo: &mut Bardo) {
    bardo
        .save_provider_key(Provider::TypeSafe, "ts-test-key-0123456789")
        .unwrap();
}

/// The three steps are whole inside the window, each with its end inside
/// it, and what is under them too.
fn check(what: &str, cx: &mut VisualTestContext) {
    let window = cx.update(|window, _| window.viewport_size());
    let mut above = kit::fixed(0.);
    for (row, end) in [
        ("step-0", "step-end-0"),
        ("step-1", "step-end-1"),
        ("step-2", "step-end-2"),
    ] {
        let row = cx
            .debug_bounds(row)
            .unwrap_or_else(|| panic!("no {row}: {what}"));
        let end = cx.debug_bounds(end).unwrap();
        assert!(row.top() >= above, "{what}: {row:?} over the one before");
        assert!(row.right() <= window.width, "{what}: {row:?}");
        assert!(
            end.size.width > kit::fixed(0.)
                && end.left() >= row.left()
                && end.right() <= row.right()
                && end.bottom() <= row.bottom(),
            "{what}: {end:?} out of {row:?}"
        );
        above = row.bottom();
    }
    let under = cx.debug_bounds("first-steps-under").unwrap();
    assert!(
        under.top() >= above && under.right() <= window.width,
        "{what}: {under:?}"
    );
}

#[gpui_kit::test]
fn the_steps_are_whole_in_every_style_language_and_width(cx: &mut TestAppContext) {
    let (shell, cx) = shell_at_first(headless::bardo(), cx);
    let bardo = shell.read_with(cx, |shell, _| shell.bardo());
    let made: [(&str, Make); 4] = [
        ("fresh", |_| {}),
        ("a channel", |bardo| channel(bardo)),
        ("a writer", writer),
        ("the AI", ranking),
    ];
    for (said, make) in made {
        bardo.update(cx, |bardo, cx| {
            make(bardo);
            cx.notify();
        });
        for language in [UiLanguage::EnUs, UiLanguage::PtBr] {
            bardo.update(cx, |bardo, cx| {
                bardo.set_ui_language(language).unwrap();
                cx.notify();
            });
            for style in STYLES {
                cx.update(|_, cx| layout::show(style, ScenesForm::Table, cx));
                for (width, height) in [(1280., 800.), (640., 600.)] {
                    cx.simulate_resize(size(kit::fixed(width), kit::fixed(height)));
                    cx.run_until_parked();
                    let what = format!("{said}, {language:?}, {style:?} at {width}");
                    check(&what, cx);
                    assert!(cx.debug_bounds("empty-state").is_none(), "{what}");
                    // One button leads, and no other asked to.
                    let led = kit::lead::on_screen();
                    assert_eq!(led, (Some(kit::Lead::NextStep), 0), "{what}");
                }
            }
        }
    }
}

#[gpui_kit::test]
fn a_fresh_install_reaches_an_idea_through_the_buttons_alone(cx: &mut TestAppContext) {
    let (shell, cx) = shell_at_first(headless::bardo(), cx);
    wide(cx);
    let bardo = shell.read_with(cx, |shell, _| shell.bardo());
    let shown = |cx: &mut VisualTestContext| shell.read_with(cx, |shell, _| shell.shown_screen());

    press("step-end-0", cx);
    assert_eq!(shown(cx), Destination::Channels);
    cx.simulate_input("Abyss");
    let typed = shell.read_with(cx, |shell, cx| shell.new_channel_name(cx));
    assert_eq!(typed, "Abyss", "the form is ready to type in");
    bardo.update(cx, |bardo, _| channel(bardo));

    show(&shell, OVERVIEW, cx);
    press("step-end-1", cx);
    assert_eq!(shown(cx), Destination::Settings);
    let tab = |cx: &mut VisualTestContext| shell.read_with(cx, |shell, cx| shell.settings_tab(cx));
    assert_eq!(tab(cx), SettingsTab::Keys);
    // Saved while the Overview is behind: it follows.
    bardo.update(cx, |bardo, cx| {
        bardo
            .save_provider_key(Provider::OpenAi, "sk-proj-first-steps-0123456789")
            .unwrap();
        cx.notify();
    });
    show(&shell, OVERVIEW, cx);
    press("step-end-1", cx);
    assert_eq!(tab(cx), SettingsTab::Work, "who writes is chosen there");
    bardo.update(cx, |bardo, _| writer(bardo));
    show(&shell, OVERVIEW, cx);
    press("step-end-1", cx);
    assert_eq!(tab(cx), SettingsTab::Keys);
    bardo.update(cx, |bardo, _| ranking(bardo));

    show(&shell, OVERVIEW, cx);
    press("step-end-2", cx);
    assert_eq!(shown(cx), Destination::Themes);

    // The first video ends the first use.
    bardo.update(cx, |bardo, _| {
        let channel = bardo.channels().unwrap().remove(0).id;
        let idea = bardo
            .write_theme(
                channel,
                "deep sea creatures",
                None,
                "Why squids glow",
                "",
                "",
            )
            .unwrap();
        bardo.approve_theme(idea.id).unwrap();
    });
    show(&shell, OVERVIEW, cx);
    assert!(cx.debug_bounds("step-0").is_none());
    assert!(cx.debug_bounds("overview-spent").is_some());
}

/// The tour and the import are the steps' own buttons: neither is offered
/// again beside them, nor after *Skip*.
#[gpui_kit::test]
fn nothing_else_is_offered_beside_the_steps(cx: &mut TestAppContext) {
    let (shell, cx) = shell_at_first(headless::bardo(), cx);
    wide(cx);
    let bardo = shell.read_with(cx, |shell, _| shell.bardo());
    let offered = |cx: &mut VisualTestContext| {
        cx.debug_bounds("guide-card").is_some()
            || bardo.read_with(cx, |bardo, _| {
                bardo.tour_offer() || bardo.settings_offer().is_some()
            })
    };
    assert!(cx.debug_bounds("step-0").is_some());
    assert!(!offered(cx));

    press("first-steps-tour", cx);
    assert!(
        shell
            .read_with(cx, |shell, cx| shell.tour_step(cx))
            .is_some()
    );
    shell.update_in(cx, |shell, window, cx| {
        shell.guide_event(GuideEvent::Close, window, cx);
    });
    cx.run_until_parked();
    assert_eq!(shell.read_with(cx, |shell, cx| shell.tour_step(cx)), None);

    press("first-steps-skip", cx);
    assert!(cx.debug_bounds("step-0").is_none());
    assert!(cx.debug_bounds("empty-state").is_some());
    assert!(!offered(cx));

    // The guide's link brings them back, on the Overview already or not.
    for from in [OVERVIEW, GuidePlace::Screen(Destination::Guide)] {
        bardo.update(cx, |bardo, _| bardo.skip_first_steps(true).unwrap());
        show(&shell, GuidePlace::Screen(Destination::Costs), cx);
        show(&shell, from, cx);
        shell.update_in(cx, |shell, window, cx| {
            let steps = PointerTarget::parse("overview#overview-first-steps").unwrap();
            shell.show_pointer(steps, window, cx);
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("step-0").is_some(), "from {from:?}");
        assert!(cx.debug_bounds("guide-card").is_some(), "lit from {from:?}");
    }
}

#[gpui_kit::test]
fn a_file_the_installer_gave_is_still_offered(cx: &mut TestAppContext) {
    let mut bardo = headless::bardo();
    bardo.offer_settings_file("keys.bardo-settings".into());
    let (shell, cx) = shell_at_first(bardo, cx);
    wide(cx);
    let bardo = shell.read_with(cx, |shell, _| shell.bardo());
    assert!(cx.debug_bounds("step-0").is_some());
    assert!(bardo.read_with(cx, |bardo, _| bardo.settings_offer().is_some()));
}

/// A bar and the tour's offer would hide the button of a small window: the
/// offer waits, wherever the user goes, and comes once the bar is answered.
#[gpui_kit::test]
fn the_tours_offer_waits_for_the_bar(cx: &mut TestAppContext) {
    let mut bardo = headless::bardo();
    bardo.skip_first_steps(true).unwrap();
    bardo.offer_settings_file("keys.bardo-settings".into());
    let (shell, cx) = shell_at_first(bardo, cx);
    wide(cx);
    let bardo = shell.read_with(cx, |shell, _| shell.bardo());
    for place in [Destination::Costs, Destination::Overview] {
        show(&shell, GuidePlace::Screen(place), cx);
        assert!(cx.debug_bounds("guide-card").is_none(), "{place:?}");
    }
    bardo.update(cx, |bardo, cx| {
        bardo.take_settings_offer();
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("guide-card").is_some());
}

#[gpui_kit::test]
fn the_import_opens_the_backup_place(cx: &mut TestAppContext) {
    let (shell, cx) = shell_at_first(headless::bardo(), cx);
    wide(cx);
    press("first-steps-import", cx);
    assert_eq!(
        shell.read_with(cx, |shell, cx| shell.settings_tab(cx)),
        SettingsTab::Backup
    );
}
