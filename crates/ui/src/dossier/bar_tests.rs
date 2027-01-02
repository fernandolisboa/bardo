//! What waits stands first on a dossier's Entries tab (issue #969): the
//! list starts high, confirming leads, and the AI review is a button of
//! the bar.

use bardo_app::bardo_domain::{EntryState, Mark, Provider, Stage, UiLanguage, UiStyle};
use bardo_app::{BudgetConsent, Control, GuidePlace, Text, TourAnchor};
use gpui_kit::{Bounds, Entity, Modifiers, Pixels, TestAppContext, VisualTestContext, point};

use super::{DossierPanel, DossierTab, Notice};
use crate::attention_tests::shell_on;
use crate::covered_tests::Screen;
use crate::{kit, tour};

/// Where the list may start in a window of 1000 x 700, with a notice up.
const LIST_BY: f32 = 220.;
const STYLES: [UiStyle; 3] = [UiStyle::Bancada, UiStyle::Palco, UiStyle::Caderno];
const DOSSIER: GuidePlace = GuidePlace::Stage(Stage::Dossier);

fn panel(screen: &mut Screen) -> Entity<DossierPanel> {
    let projects = (screen.shell).read_with(screen.cx, |shell, _| shell.projects_for_tests());
    projects.read_with(screen.cx, |projects, _| projects.dossier_for_tests())
}

/// Where a control of the bar is, as a tour finds it.
fn control(control: Control, screen: &mut Screen) -> Bounds<Pixels> {
    screen
        .cx
        .update(|window, cx| tour::find(TourAnchor::Control(control), window, cx))
        .unwrap_or_else(|| panic!("no {control:?}"))
        .bounds
}

fn press(at: Bounds<Pixels>, screen: &mut Screen) {
    screen.cx.simulate_click(at.center(), Modifiers::none());
    screen.cx.run_until_parked();
}

/// Who leads the window, and how many more ask to: a change of who leads
/// takes a frame to settle.
fn led(screen: &mut Screen) -> (Option<kit::Lead>, usize) {
    for _ in 0..2 {
        screen.cx.update(|window, cx| window.draw(cx).clear(cx));
    }
    kit::lead::on_screen()
}

#[gpui_kit::test]
fn the_list_starts_high_in_every_style(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    let mut screen = Screen { shell, cx };
    for style in STYLES {
        screen.open(style, DOSSIER, 1000., 700.);
        let line = screen.cx.debug_bounds("attention-line");
        assert!(line.is_some(), "{style:?}: a notice is up");
        assert_eq!(screen.cx.debug_bounds("dossier-review-card"), None);
        let list = screen.cx.debug_bounds("dossier-list").expect("the list");
        assert!(list.top() <= kit::fixed(LIST_BY), "{style:?}: {list:?}");
        // The bar is one line.
        let [tabs, add, confirm] = [
            Control::DossierTabs,
            Control::DossierAdd,
            Control::DossierConfirmAll,
        ]
        .map(|of| control(of, &mut screen));
        for action in [add, confirm] {
            assert!(
                action.top() < tabs.bottom() && action.bottom() > tabs.top(),
                "{style:?}: {action:?} beside {tabs:?}"
            );
        }
        // In the window Bardo opens in, the filters fit the title's line,
        // but for Caderno, whose page keeps a narrower measure.
        if style == UiStyle::Caderno {
            continue;
        }
        screen.open(style, DOSSIER, 1260., 780.);
        let list = screen.cx.debug_bounds("dossier-list").expect("the list");
        let filters = screen.cx.debug_bounds("dossier-filters").unwrap();
        assert!(
            filters.top() - list.top() < kit::fixed(40.),
            "{style:?}: {filters:?} in {list:?}"
        );
    }
}

#[gpui_kit::test]
fn confirming_leads_while_entries_wait_then_adding(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    let mut screen = Screen { shell, cx };
    screen.open(UiStyle::Bancada, DOSSIER, 1000., 700.);
    let panel = panel(&mut screen);
    let waiting = |screen: &mut Screen| {
        panel.read_with(screen.cx, |panel, _| panel.dossier().unwrap().waiting())
    };
    assert!(waiting(&mut screen) > 0);
    assert_eq!(led(&mut screen), (Some(kit::Lead::NextStep), 0));

    // Scrolled down, its question is brought into view, and leads.
    let page = (screen.shell)
        .read_with(screen.cx, |shell, _| shell.projects_for_tests())
        .read_with(screen.cx, |projects, _| projects.page_scroll_for_tests());
    page.set_offset(point(kit::fixed(0.), kit::fixed(-200.)));
    let confirm = control(Control::DossierConfirmAll, &mut screen);
    press(confirm, &mut screen);
    let ask = screen.cx.debug_bounds("dossier-confirm-all-ask");
    let ask = ask.expect("the question");
    assert!(
        ask.top() > confirm.bottom() && ask.bottom() < kit::fixed(700.),
        "{ask:?}"
    );
    assert_eq!(led(&mut screen), (Some(kit::Lead::Decision), 0));
    // Pressed again, it takes the question back.
    press(confirm, &mut screen);
    assert_eq!(screen.cx.debug_bounds("dossier-confirm-all-ask"), None);

    // An open form leads by its own *Save*, and takes the keyboard.
    let add = control(Control::DossierAdd, &mut screen);
    press(add, &mut screen);
    assert_eq!(led(&mut screen), (Some(kit::Lead::Decision), 0));
    panel.update_in(screen.cx, |panel, window, cx| {
        assert!(kit::holds_focus(&panel.name, window, cx));
        panel.close_form(window, cx);
        panel.confirm_all(window, cx);
    });
    screen.cx.run_until_parked();
    // The one that holds a number is confirmed on its row: pressing again
    // would do nothing, so the button does not lead to it.
    assert_eq!(waiting(&mut screen), 1);
    assert_eq!(led(&mut screen), (None, 0));

    panel.update_in(screen.cx, |panel, window, cx| {
        let entries = panel.dossier().unwrap().entries();
        let left: Vec<_> = (entries.iter())
            .filter(|entry| entry.state == EntryState::Suggested)
            .map(|entry| entry.id)
            .collect();
        for entry in left {
            panel.set_state(entry, EntryState::Confirmed, window, cx);
        }
    });
    screen.cx.run_until_parked();
    assert_eq!(waiting(&mut screen), 0);
    assert_eq!(led(&mut screen), (Some(kit::Lead::Create), 0));
}

#[gpui_kit::test]
fn the_review_opens_from_the_bar(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    let mut screen = Screen { shell, cx };
    for style in STYLES {
        for (width, height) in [(1000., 700.), (crate::MIN_WIDTH, crate::MIN_HEIGHT)] {
            screen.open(style, DOSSIER, width, height);
            let said = format!("{style:?} at {width}");
            let button = control(Control::DossierReview, &mut screen);
            press(button, &mut screen);
            let card = screen.cx.debug_bounds("dossier-review-card").expect(&said);
            let list = screen.cx.debug_bounds("dossier-list").expect(&said);
            assert!(card.bottom() <= list.top(), "{said}: {card:?} {list:?}");
            assert!(card.top() >= button.bottom(), "{said}: {card:?}");
            press(button, &mut screen);
            assert_eq!(screen.cx.debug_bounds("dossier-review-card"), None);
            for of in [
                Control::DossierTabs,
                Control::DossierAdd,
                Control::DossierConfirmAll,
            ] {
                let at = control(of, &mut screen);
                assert!(at.right() <= kit::fixed(width), "{said}: {of:?} {at:?}");
            }
        }
    }
    // It is about the entries: the other tabs have no button of it.
    let panel = panel(&mut screen);
    panel.update(screen.cx, |panel, cx| {
        panel.tab = DossierTab::Research;
        cx.notify();
    });
    // What a frame drew is found in the next one too.
    led(&mut screen);
    let review = TourAnchor::Control(Control::DossierReview);
    let found = (screen.cx).update(|window, cx| tour::find(review, window, cx).is_some());
    assert!(!found);
}

#[gpui_kit::test]
fn what_the_bar_opens_is_in_view_with_the_review_open(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    let mut screen = Screen { shell, cx };
    let (width, height) = (crate::MIN_WIDTH, crate::MIN_HEIGHT);
    for language in [UiLanguage::EnUs, UiLanguage::PtBr] {
        let bardo = (screen.shell).read_with(screen.cx, |shell, _| shell.bardo());
        bardo.update(screen.cx, |bardo, cx| {
            bardo.set_ui_language(language).unwrap();
            cx.notify();
        });
        for style in STYLES {
            screen.open(style, DOSSIER, width, height);
            let said = format!("{style:?} in {language:?}");
            let review = control(Control::DossierReview, &mut screen);
            for (of, opened) in [
                (Control::DossierConfirmAll, "dossier-confirm-all-ask"),
                (Control::DossierAdd, "dossier-form-name"),
            ] {
                press(review, &mut screen);
                assert!(screen.cx.debug_bounds("dossier-review-card").is_some());
                let button = control(of, &mut screen);
                press(button, &mut screen);
                // What scrolls into view is there a frame later.
                led(&mut screen);
                let at = screen.cx.debug_bounds(opened).expect(&said);
                assert!(
                    at.top() >= button.bottom() && at.bottom() <= kit::fixed(height),
                    "{said}: {opened} {at:?}"
                );
                assert_eq!(screen.cx.debug_bounds("dossier-review-card"), None);
            }
            // One of them at a time.
            assert_eq!(screen.cx.debug_bounds("dossier-confirm-all-ask"), None);
            let panel = panel(&mut screen);
            panel.update_in(screen.cx, |panel, window, cx| panel.close_form(window, cx));
            screen.cx.run_until_parked();
        }
    }
}

#[gpui_kit::test]
fn that_the_dossier_is_busy_is_no_longer_said_once_it_is_not(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    let mut screen = Screen { shell, cx };
    screen.open(UiStyle::Bancada, DOSSIER, 1260., 780.);
    panel(&mut screen).update(screen.cx, |panel, cx| {
        // A change was refused while a run, now over, was at work.
        panel.notice = Some(Notice::Error(Text::DossierBusy));
        panel.refused = Some(Text::DossierBusy);
        panel.bible_refused = Some(Text::DossierBusy);
        panel.revision = panel.revision.wrapping_sub(1);
        panel.seen = (Vec::new(), true, None);
        panel.poll(cx);
        assert!(panel.notice.is_none());
        assert!(panel.refused.is_none() && panel.bible_refused.is_none());
    });
}

#[gpui_kit::test]
fn a_research_that_cannot_start_says_why_beside_its_button(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    let mut screen = Screen { shell, cx };
    screen.open(UiStyle::Bancada, DOSSIER, 1260., 780.);
    let panel = panel(&mut screen);
    // No key is saved here. At the top of the page, what it says would be
    // out of sight.
    screen.cx.update(|window, cx| {
        panel.update(cx, |panel, cx| {
            panel.tab = DossierTab::Research;
            panel.set_mark(Mark::Fiction, true, window, cx);
        })
    });
    screen.cx.run_until_parked();
    screen.cx.update(|window, cx| {
        panel.update(cx, |panel, cx| {
            panel.research(BudgetConsent::Confirmed, window, cx);
            assert!(panel.refused.is_some() && panel.notice.is_none());
            panel.write_bible(BudgetConsent::Confirmed, window, cx);
            assert!(panel.bible_refused.is_some() && panel.notice.is_none());
            cx.notify();
        })
    });
    screen.cx.run_until_parked();
    for said in ["dossier-research-refused", "dossier-bible-refused"] {
        assert!(screen.cx.debug_bounds(said).is_some(), "{said}");
    }
    // Any job that moves shows the video again: what is missing stays said.
    let show = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            panel.update(cx, |panel, cx| {
                let video = panel.video;
                panel.show(video, window, cx);
                (panel.refused.is_some(), panel.bible_refused.is_some())
            })
        })
    };
    assert_eq!(show(screen.cx), (true, true));
    // Back from Settings, with the keys saved.
    screen.cx.update(|_, cx| {
        panel.read(cx).bardo.clone().update(cx, |bardo, _| {
            for (provider, key) in [
                (Provider::Claude, "sk-ant-api03-bar-tests-0001"),
                (Provider::Firecrawl, "fc-bar-tests-0123456789"),
            ] {
                bardo.save_provider_key(provider, key).unwrap();
            }
        })
    });
    assert_eq!(show(screen.cx), (false, false));
}

#[gpui_kit::test]
fn a_question_refused_says_why_in_its_card(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    let mut screen = Screen { shell, cx };
    screen.open(UiStyle::Bancada, DOSSIER, 1260., 780.);
    let panel = panel(&mut screen);
    // Nothing is typed. At the top of the page, what it says would be out
    // of sight.
    screen.cx.update(|window, cx| {
        panel.update(cx, |panel, cx| {
            panel.tab = DossierTab::Research;
            panel.add_question(window, cx);
            assert!(panel.question_refused.is_some() && panel.notice.is_none());
            cx.notify();
        })
    });
    screen.cx.run_until_parked();
    let said = "dossier-question-refused";
    assert!(screen.cx.debug_bounds(said).is_some());
    screen.cx.update(|window, cx| {
        panel.update(cx, |panel, cx| {
            panel.new_question.update(cx, |input, cx| {
                input.set_value("Who kept the tapes?", window, cx)
            });
            panel.add_question(window, cx);
            assert!(panel.question_refused.is_none() && panel.notice.is_none());
        })
    });
}
