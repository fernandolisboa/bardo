//! A price sits with its button (issue #875): in its label, or right
//! under it where the label does not hold it, and it never leaves a bar
//! before its button does.

use std::path::Path;

use bardo_app::bardo_domain::{ScenesForm, Stage, UiStyle};
use bardo_app::{GuidePlace, ShowcasePlace};
use gpui_kit::prelude::*;
use gpui_kit::{Context, SharedString, TestAppContext, Window, div, size};

use super::choice_tests::sources;
use super::tests::{init, measured, read};
use super::*;
use crate::parts::{Action, Price, Toolbar};
use crate::{appearance, layout};

/// The buttons that may spend and that a screen builds without a price, by
/// file, and why.
const UNPRICED: [(&str, usize, &str); 6] = [
    ("guide_screen.rs", 1, "its label says the price already"),
    (
        "highlights/batch.rs",
        2,
        "goes on with a batch that stopped",
    ),
    (
        "highlights/finding.rs",
        1,
        "goes on with a search that stopped",
    ),
    ("jobs.rs", 2, "tries a job again"),
    (
        "projects/highlight.rs",
        2,
        "goes on with a highlight that stopped",
    ),
    ("projects/scenes.rs", 1, "composes a picture, which is free"),
];

/// The names of `what` in the screens' own code, by file.
fn found(what: impl Fn(&str) -> usize) -> Vec<(String, usize)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    sources(&root, &mut files);
    let mut found: Vec<(String, usize)> = files
        .iter()
        .filter_map(|path| {
            let name = path.strip_prefix(&root).unwrap().to_string_lossy();
            let name = name.replace('\\', "/");
            if name.starts_with("kit/") || name == "spend.rs" {
                return None;
            }
            let count = what(&std::fs::read_to_string(path).unwrap());
            (count > 0).then_some((name, count))
        })
        .collect();
    found.sort();
    found
}

/// A cost line is written by `spend.rs` alone, which gives a button its
/// price and a review before a large step its line.
#[test]
fn no_screen_writes_a_price_beside_a_button_by_itself() {
    let lines = [
        ".cost_line(",
        ".ceiling_line(",
        ".cost_line_text(",
        ".cost_parts(",
    ];
    let written = found(|source| {
        lines
            .iter()
            .map(|call| source.matches(call).count())
            .sum::<usize>()
    });
    assert_eq!(
        written,
        [],
        "give the button its price with `kit::paid` or `Action::price`"
    );
    // *Estimated cost* is for the review before a large step.
    let reviews: Vec<String> = found(|source| source.matches("review_cost(").count())
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(
        reviews,
        [
            "highlights/batch.rs",
            "highlights/posting.rs",
            "pose_sheet.rs",
            "projects/upload.rs"
        ]
    );
}

/// A press that asks about the budget may spend: the button it belongs to
/// is one that carries its price.
#[test]
fn a_button_that_spends_is_built_with_its_price() {
    let plain = found(|source| {
        source
            .match_indices("BudgetConsent::Ask")
            .filter(|(at, _)| {
                let before = &source[..*at];
                let last = |what: &str| before.rfind(what);
                let built = [last("kit::button("), last("kit::button_with_icon(")]
                    .into_iter()
                    .flatten()
                    .max();
                let other = [
                    "kit::paid(",
                    "Action::on(",
                    "tool_button(",
                    "primary_button(",
                    "\n    fn ",
                    "\n    pub(super) fn ",
                    "\n    pub(crate) fn ",
                    "\n    pub fn ",
                ]
                .into_iter()
                .filter_map(last)
                .max();
                built > other
            })
            .count()
    });
    let allowed: Vec<(String, usize)> = UNPRICED
        .iter()
        .map(|(file, count, _)| ((*file).to_owned(), *count))
        .collect();
    assert_eq!(plain, allowed, "build it with `kit::paid`");
}

fn price() -> Price {
    Price {
        amount: Some("about $0.21".into()),
        brief: Some("~$0.21".into()),
        ..Price::default()
    }
    .with("at most $0.40")
    .with("with the picture check")
}

/// A stage's toolbar with two paid actions, one leading, in a bar `0` px
/// wide.
struct Bar(f32);

impl Render for Bar {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let action = |id: &'static str, label: &'static str, asked: Asked| {
            Action::on(id, label, asked, |_, _, _| {}).price(Some(price()))
        };
        let tools = Toolbar {
            actions: vec![
                action("plan", "Plan again", Rank::Secondary.into()).icon(IconName::RefreshCw),
                action("draw", "Draw the 12 missing images", Lead::NextStep.into()),
            ],
            ..Toolbar::default()
        };
        div()
            .w(fixed(self.0))
            .child(toolbar_line(tools, scaled_px(44.)))
    }
}

/// Palco's Clips toolbar dropped the price of *Animate the hook* at
/// 1260 px, and *Plan scenes* had none.
#[gpui_kit::test]
fn a_bar_keeps_the_price_of_each_of_its_buttons(cx: &mut TestAppContext) {
    init(cx);
    let (bar, cx) = cx.add_window_view(|_, _| Bar(1200.));
    cx.simulate_resize(size(fixed(1600.), fixed(400.)));
    for &style in UiStyle::ALL {
        cx.update(|_, cx| appearance::restyle(style, cx));
        let mut widths = Vec::new();
        for width in [1400., 1000., 800., 640., 560.] {
            bar.update(cx, |bar, cx| {
                bar.0 = width;
                cx.notify();
            });
            cx.run_until_parked();
            for id in ["priced-plan", "priced-draw"] {
                let bounds = (cx.debug_bounds(id))
                    .unwrap_or_else(|| panic!("{id} at {width}, {style:?}: no price"));
                assert!(bounds.right() <= fixed(width), "{id} at {width}, {style:?}");
                widths.push((id, bounds.size.width));
            }
        }
        let of = |id: &str| -> Vec<Pixels> {
            (widths.iter())
                .filter(|(name, _)| *name == id)
                .map(|(_, width)| *width)
                .collect()
        };
        let (plan, draw) = (of("priced-plan"), of("priced-draw"));
        assert!(draw.windows(2).all(|two| two[0] == two[1]), "{draw:?}");
        assert!(plan.last() < plan.first(), "its name leaves: {plan:?}");
    }
}

/// A paid button that passes a budget, with its info mark and a second
/// button, in a column `0` px wide, held in each of the ways screens do.
struct Passing(f32, usize);

const HELD_IN: usize = 5;

impl Render for Passing {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let price = Price {
            crossings: vec![
                "Passes Claude's budget for the month ($14.45 of $14.46): pressing asks first"
                    .into(),
            ],
            ..price()
        };
        let named = |name: &'static str, width: f32| {
            div()
                .debug_selector(move || name.to_owned())
                .flex_none()
                .w(fixed(width))
                .h(fixed(16.))
        };
        let button = paid("draw", "Draw portrait again", Rank::Secondary, Some(price))
            .mark(named("mark", 16.))
            .beside(named("cancel", 60.));
        let column = div()
            .w(fixed(self.0))
            .debug_selector(|| "column".to_owned());
        match self.1 {
            0 => column.child(button),
            1 => column.child(h_flex().child(button)),
            2 => column.child(h_flex().gap_2().flex_wrap().items_center().child(button)),
            3 => column.child(v_flex().gap_1().child(super::buttons().child(button))),
            _ => column.child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .child(named("other", 60.))
                    .child(button),
            ),
        }
    }
}

/// The budget wraps inside the column, and the mark and *Cancel* stay by
/// the button, whose amount may be under it.
#[gpui_kit::test]
fn a_budget_it_passes_wraps_and_pushes_nothing_away(cx: &mut TestAppContext) {
    init(cx);
    let (shown, cx) = cx.add_window_view(|_, _| Passing(900., 0));
    cx.simulate_resize(size(fixed(1200.), fixed(800.)));
    for &style in UiStyle::ALL {
        cx.update(|_, cx| appearance::restyle(style, cx));
        for held in 0..HELD_IN {
            let mut heights = Vec::new();
            for width in [900., 420., 240.] {
                shown.update(cx, |shown, cx| {
                    *shown = Passing(width, held);
                    cx.notify();
                });
                cx.run_until_parked();
                let at = format!("{style:?}, held in {held}, {width} px");
                let mut of = |name| {
                    cx.debug_bounds(name)
                        .unwrap_or_else(|| panic!("{name}, {at}"))
                };
                let (column, budget) = (of("column"), of("crossing"));
                let (mark, cancel) = (of("mark"), of("cancel"));
                let button = cx
                    .debug_bounds("priced-draw")
                    .or_else(|| cx.debug_bounds("draw"));
                let button = button.unwrap();
                for piece in [budget, mark, cancel, button] {
                    assert!(
                        piece.right() <= column.right() + fixed(0.5),
                        "{at}: {piece:?}"
                    );
                }
                let apart = mark.left() - button.right();
                assert!(apart >= fixed(0.) && apart < fixed(12.), "{at}: {apart:?}");
                assert!(
                    (mark.center().y - button.center().y).abs() < fixed(3.),
                    "{at}"
                );
                assert!(
                    budget.top() >= cancel.bottom(),
                    "{at}: the budget goes last"
                );
                heights.push(budget.size.height);
            }
            assert!(heights[2] > heights[0], "{style:?}, {held}: {heights:?}");
        }
    }
}

/// A paid button in a column `0` px wide.
struct Column(f32);

impl Render for Column {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let label: SharedString = "Draw portrait again".into();
        let button = paid("draw", label, Rank::Secondary, Some(price()));
        div()
            .w(fixed(self.0))
            .child(measured("paid", button).max_w_full())
    }
}

#[gpui_kit::test]
fn a_price_its_button_does_not_hold_goes_right_under_it(cx: &mut TestAppContext) {
    init(cx);
    let (column, cx) = cx.add_window_view(|_, _| Column(900.));
    let mut draw = |width: f32| {
        column.update(cx, |column, cx| {
            column.0 = width;
            cx.notify();
        });
        cx.run_until_parked();
        assert!(read("paid.right") - read("paid.left") <= width, "{width}");
        let held = cx.debug_bounds("priced-draw").is_some();
        assert_ne!(held, cx.debug_bounds("draw").is_some(), "one of the two");
        (held, read("paid"))
    };
    let (held, line) = draw(900.);
    assert!(held, "in the label");
    let (held, under) = draw(420.);
    assert!(held && under > line, "the rest under the button");
    let (held, lowest) = draw(200.);
    assert!(!held && lowest > line, "the amount under it too");
}

/// *Plan scenes* and what the Clips stage animates say their price in
/// every style, whatever the window's width.
#[gpui_kit::test]
fn the_stages_say_what_their_actions_cost(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = crate::headless::showcase(folder.path());
    let (shell, cx) = crate::attention_tests::shell_over(bardo, cx);
    for (stage, id) in [
        (Stage::Scenes, "priced-plan-scenes"),
        (Stage::Clips, "priced-animate-missing-clips"),
    ] {
        let place = ShowcasePlace::Place(GuidePlace::Stage(stage));
        shell.update_in(cx, |shell, window, cx| shell.show_place(place, window, cx));
        for &style in UiStyle::ALL {
            cx.update(|_, cx| layout::show(style, ScenesForm::Table, cx));
            for width in [640., 1000., 1260., 1900.] {
                cx.simulate_resize(size(fixed(width), fixed(780.)));
                cx.run_until_parked();
                let shown = (cx.debug_bounds(id))
                    .unwrap_or_else(|| panic!("{id} in {style:?} at {width}: no price"));
                assert!(shown.right() <= fixed(width), "{id} in {style:?}, {width}");
            }
        }
    }
}

/// With a picture missing and the scenes out of date, planning again leads
/// and drawing stands beside it: the bar folds the drawing and never cuts
/// the amount of what leads (#535).
#[gpui_kit::test]
fn the_plan_out_of_date_keeps_its_amount_beside_the_missing_pictures(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = crate::headless::showcase_changed(folder.path(), |_, db| {
        db.execute_for_tests(
            "UPDATE scene SET image_file = NULL, image_generation_id = NULL WHERE position = 0;
             UPDATE scene SET text = text || ' Then it was gone.' WHERE position = 0;
             UPDATE scene_plan SET narration_id = id;",
        )
        .unwrap();
    });
    let (shell, cx) = crate::attention_tests::shell_over(bardo, cx);
    let place = ShowcasePlace::Place(GuidePlace::Stage(Stage::Scenes));
    shell.update_in(cx, |shell, window, cx| shell.show_place(place, window, cx));
    for &style in UiStyle::ALL {
        cx.update(|_, cx| layout::show(style, ScenesForm::Table, cx));
        for width in [640., 1000., 1260., 1900.] {
            cx.simulate_resize(size(fixed(width), fixed(780.)));
            cx.run_until_parked();
            let at = format!("{style:?}, {width}");
            let [bar, plan, draw] = [
                "toolbar-bar",
                "priced-plan-scenes",
                "priced-generate-scene-images",
            ]
            .map(|id| {
                cx.debug_bounds(id)
                    .unwrap_or_else(|| panic!("no {id}: {at}"))
            });
            assert!(draw.right() <= plan.left(), "{at}");
            assert!(plan.right() <= bar.right(), "{at}: {plan:?} {bar:?}");
        }
    }
}
