//! What issue #880 set right and a photograph of one width would not
//! hold: figures whose words stay whole, a row's buttons side by side, and
//! a notice that keeps its width beside what it lists.

use bardo_app::bardo_domain::{ScenesForm, UiLanguage, UiStyle, UiTheme};
use bardo_app::{Destination, GuidePlace, ShowcasePlace, StageState, TextRole};
use gpui_kit::prelude::*;
use gpui_kit::{Context, FontWeight, SharedString, TestAppContext, Window, div, size};

use crate::appearance::look;
use crate::attention_tests::shell_on;
use crate::{appearance, kit, layout};

const STYLES: [UiStyle; 3] = [UiStyle::Bancada, UiStyle::Palco, UiStyle::Caderno];

fn screen(screen: Destination) -> ShowcasePlace {
    ShowcasePlace::Place(GuidePlace::Screen(screen))
}

#[gpui_kit::test]
fn overview_follows_a_job_that_costs_saw_first(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    shell.update_in(cx, |shell, window, cx| {
        shell.show_place(screen(Destination::Overview), window, cx)
    });
    cx.run_until_parked();
    shell.update(cx, |shell, cx| {
        assert!(shell.overview_has_content_for_tests(cx));
        shell.costs_follows_a_job_for_tests(cx);
        assert!(!shell.overview_has_content_for_tests(cx));
    });
    cx.run_until_parked();
    shell.update(cx, |shell, cx| {
        assert!(shell.overview_has_content_for_tests(cx));
    });
}

#[gpui_kit::test]
fn a_figures_card_holds_the_longest_word_of_its_label(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    shell.update(cx, |shell, cx| {
        shell.bardo().update(cx, |bardo, cx| {
            bardo.set_ui_language(UiLanguage::PtBr).unwrap();
            cx.notify();
        });
    });
    shell.update_in(cx, |shell, window, cx| {
        shell.show_place(screen(Destination::Performance), window, cx)
    });
    let (normal, semibold) = (FontWeight::NORMAL, FontWeight::SEMIBOLD);
    // High contrast draws outlines twice as thick, in a font of its own.
    for theme in [UiTheme::Graphite, UiTheme::HighContrastDark] {
        for style in STYLES {
            cx.update(|_, cx| {
                layout::show(style, ScenesForm::Gallery, cx);
                appearance::show(theme, cx);
            });
            for width in [640., 700., 1000., 1260.] {
                cx.simulate_resize(size(kit::fixed(width), kit::fixed(900.)));
                cx.run_until_parked();
                for (selector, word, weight) in [
                    ("figure-Visualizações", "Visualizações", normal),
                    ("figure-Comentários", "Comentários", normal),
                    ("figure-Publicações", "Publicações", normal),
                    // What stands beside the value.
                    ("figure-Publicações", "sincronizadas", semibold),
                ] {
                    let said = format!("{word} in {style:?}, {theme:?} at {width}");
                    // Bancada and Caderno may say the figures in a line.
                    let Some(card) = cx.debug_bounds(selector) else {
                        assert!(style != UiStyle::Palco, "no {said}");
                        continue;
                    };
                    let least = cx.update(|window, cx| {
                        let t = look(cx).tokens;
                        let pad = t.panel.to_pixels(window.rem_size()) + t.border_width;
                        let word = kit::text_width(word, TextRole::Body, weight, None, window, cx);
                        // Caderno's figures have no box around them.
                        if style == UiStyle::Caderno {
                            word
                        } else {
                            word + pad * 2.
                        }
                    });
                    assert!(
                        card.size.width >= least,
                        "{card:?} breaks {said}: {least:?}"
                    );
                }
            }
        }
    }
}

#[gpui_kit::test]
fn a_budgets_two_buttons_stay_side_by_side(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    shell.update_in(cx, |shell, window, cx| {
        shell.show_place(screen(Destination::Costs), window, cx)
    });
    for style in STYLES {
        cx.update(|_, cx| layout::show(style, ScenesForm::Gallery, cx));
        for width in [640., 1260.] {
            cx.simulate_resize(size(kit::fixed(width), kit::fixed(1400.)));
            cx.run_until_parked();
            let said = format!("{style:?} at {width}");
            let both = cx.debug_bounds("budget-actions");
            let both = both.unwrap_or_else(|| panic!("no budget in {said}"));
            assert!(both.size.width > both.size.height * 1.5, "{both:?} {said}");
            assert!(both.right() <= kit::fixed(width), "{both:?} cut in {said}");
        }
    }
}

struct Listing;

impl Render for Listing {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let reason = "The channel or one of its videos uses a narrator, product or \
                      learned style of this project, or was written with its template.";
        div().size_full().child(
            div().w(kit::fixed(320.)).child(
                kit::notice_listing(
                    kit::Tone::Warning,
                    "This channel can't change projects now:",
                    [SharedString::from(reason)],
                    cx,
                )
                .debug_selector(|| "listing".into()),
            ),
        )
    }
}

/// The sentence shared its row with the reasons, and broke to a letter a
/// line.
#[gpui_kit::test]
fn a_notice_keeps_its_width_beside_what_it_lists(cx: &mut TestAppContext) {
    let bardo = crate::headless::bardo();
    cx.update(|cx| {
        gpui_kit::init(cx);
        let choices = crate::appearance::Choices::of(&bardo);
        crate::appearance::init(UiStyle::Bancada, choices, cx);
    });
    let (_, cx) = cx.add_window_view(|_, _| Listing);
    cx.run_until_parked();
    let tall = cx.debug_bounds("listing").unwrap().size.height;
    // Two lines of the sentence and at most six of the reason.
    assert!(tall < kit::fixed(180.), "{tall:?}");
}

/// A video's strip as the narrow shell shows it: every stage has something
/// nobody looked at, and the last is on screen.
struct Strip(&'static str, bool);

impl Render for Strip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let stage = |ix: usize| kit::StripStage {
            name: self.0.into(),
            fact: "3 to review".into(),
            state: StageState::Attention,
            unseen: true,
            unsaved: self.1,
            current: ix == 8,
            on_pick: None,
        };
        div().size_full().child(
            div()
                .flex()
                // What Palco's page leaves it in a window of 640.
                .w(kit::fixed(528.))
                .debug_selector(|| "strip".into())
                .child(kit::stage_strip(
                    (0..9).map(stage).collect(),
                    kit::fixed(44.),
                )),
        )
    }
}

/// Issue #934: the eye of the stage on screen was cut at the strip's end.
#[gpui_kit::test]
fn the_stage_on_screen_shows_its_eye_whole_in_the_narrow_shell(cx: &mut TestAppContext) {
    let bardo = crate::headless::bardo();
    cx.update(|cx| {
        gpui_kit::init(cx);
        let choices = crate::appearance::Choices::of(&bardo);
        crate::appearance::init(UiStyle::Palco, choices, cx);
    });
    let (view, cx) = cx.add_window_view(|_, _| Strip("Publish", false));
    for theme in [UiTheme::Graphite, UiTheme::HighContrastDark] {
        for name in ["Publish", "Publicação"] {
            cx.update(|_, cx| appearance::show(theme, cx));
            view.update(cx, |view, cx| {
                view.0 = name;
                cx.notify();
            });
            cx.run_until_parked();
            let strip = cx.debug_bounds("strip").unwrap();
            let eye = cx.debug_bounds("stage-on-screen-eye").expect("the eye");
            assert!(
                eye.right() <= strip.right(),
                "{eye:?} cut at {strip:?}: {name}, {theme:?}"
            );
        }
    }
    // A text not saved is said with a pencil in the eye's place (#953).
    assert!(cx.debug_bounds("stage-unsaved-8").is_none());
    view.update(cx, |view, cx| {
        view.1 = true;
        cx.notify();
    });
    cx.run_until_parked();
    let strip = cx.debug_bounds("strip").unwrap();
    let pencil = cx.debug_bounds("stage-unsaved-8").expect("the pencil");
    assert!(pencil.right() <= strip.right());
    assert!(cx.debug_bounds("stage-on-screen-eye").is_none());
}

/// Issue #934: "US$ 47,25" broke inside the number in a wide font.
#[gpui_kit::test]
fn the_months_spend_stays_on_one_line_on_the_overview(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    shell.update(cx, |shell, cx| {
        shell.bardo().update(cx, |bardo, cx| {
            bardo.set_ui_language(UiLanguage::PtBr).unwrap();
            cx.notify();
        });
    });
    shell.update_in(cx, |shell, window, cx| {
        shell.show_place(screen(Destination::Overview), window, cx)
    });
    for theme in [UiTheme::Graphite, UiTheme::HighContrastDark] {
        for style in STYLES {
            cx.update(|_, cx| {
                layout::show(style, ScenesForm::Gallery, cx);
                appearance::show(theme, cx);
            });
            for width in [640., 1260.] {
                cx.simulate_resize(size(kit::fixed(width), kit::fixed(1400.)));
                cx.run_until_parked();
                let said = format!("{style:?}, {theme:?} at {width}");
                let spent = cx.debug_bounds("overview-spent");
                let tall = spent.unwrap_or_else(|| panic!("no {said}")).size.height;
                let line = cx.update(|window, cx| {
                    let size = look(cx).tokens.text(TextRole::Display);
                    size.to_pixels(window.rem_size()) * 1.618
                });
                assert!(
                    tall <= line + kit::fixed(1.),
                    "{tall:?} is two lines: {said}"
                );
            }
        }
    }
}
