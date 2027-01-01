//! What a list reads after it shows moves none of its rows, in every style
//! (issue #1058): a click lands on the row it was aimed at.

use bardo_app::bardo_domain::{
    KeyPayer, Money, Provider, ScenesForm, Stage, UiLanguage, UiStyle, VideoProjectId,
};
use bardo_app::{
    Destination, GuidePlace, NextAction, NextStep, ProviderEstimate, ShowcasePlace, SpendEstimate,
    StageNote, StageState, StageStatus, StepKind, VideoProgress,
};
use gpui_kit::{Bounds, Entity, Pixels, TestAppContext, VisualTestContext, size};
use std::time::{Duration, SystemTime};

use crate::attention_tests::shell_on;
use crate::covered_tests::Screen;
use crate::projects::ProjectsScreen;
use crate::{kit, layout};

/// The app's usual window, the narrowest, the class between them, one the
/// pages fill and one from 1600 px, where every style lists cards.
const WIDTHS: [f32; 5] = [1260., 640., 900., 1400., 1700.];

#[gpui_kit::test]
fn a_video_s_row_keeps_its_place_in_bancada(cx: &mut TestAppContext) {
    rows_keep_their_place(UiStyle::Bancada, cx);
}

#[gpui_kit::test]
fn a_video_s_row_keeps_its_place_in_palco(cx: &mut TestAppContext) {
    rows_keep_their_place(UiStyle::Palco, cx);
}

#[gpui_kit::test]
fn a_video_s_row_keeps_its_place_in_caderno(cx: &mut TestAppContext) {
    rows_keep_their_place(UiStyle::Caderno, cx);
}

fn rows_keep_their_place(style: UiStyle, cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    let projects = shell.read_with(cx, |shell, _| shell.projects_for_tests());
    let mut screen = Screen { shell, cx };
    for width in WIDTHS {
        let videos = GuidePlace::Screen(Destination::Videos);
        screen.open(style, videos, width, 900.);
        let said = format!("{style:?} at {width}");

        // As it opens, before a stage is read.
        projects.update(screen.cx, |projects, cx| projects.list_unread_for_tests(cx));
        let before = rows(screen.cx);
        assert!(before.len() >= 4, "{said}: {before:?}");
        let unread = |cx: &mut VisualTestContext| {
            projects.read_with(cx, |projects, _| projects.stages_to_read_for_tests())
        };
        assert!(unread(screen.cx) > 0, "{said}: all was read at once");
        while unread(screen.cx) > 0 {
            screen.cx.executor().advance_clock(Duration::from_millis(5));
            screen.cx.run_until_parked();
            assert_eq!(rows(screen.cx), before, "{said}");
        }

        // Nor does the longest a row can say, in either language.
        for language in [UiLanguage::EnUs, UiLanguage::PtBr] {
            let bardo = projects.read_with(screen.cx, |projects, _| projects.bardo_for_tests());
            bardo.update(screen.cx, |bardo, cx| {
                bardo.set_ui_language(language).unwrap();
                cx.notify();
            });
            screen.cx.run_until_parked();
            projects.update(screen.cx, |projects, cx| projects.list_unread_for_tests(cx));
            let before = rows(screen.cx);
            let mut state_top = None;
            for (what, next, note) in extremes() {
                say_of_all(&projects, &next, note, screen.cx);
                assert_eq!(rows(screen.cx), before, "{said}, {language:?}: {what}");
                // Bancada's table has the step in a column of its own.
                if style == UiStyle::Bancada && width < 1600. {
                    continue;
                }
                // With no state to say, the step takes its place: no hole.
                let top = |cx: &mut VisualTestContext, name| {
                    cx.debug_bounds(name).map(|bounds| bounds.origin.y)
                };
                let (state, step) = (top(screen.cx, "kept-state"), top(screen.cx, "kept-step"));
                state_top = state.or(state_top);
                if next.stage().is_none() {
                    assert_eq!(state, None, "{said}, {language:?}: {what}");
                    assert_eq!(step, state_top, "{said}, {language:?}: {what}");
                }
            }
        }
    }
}

/// A source video's row has its picture's slot before the picture is made.
#[gpui_kit::test]
fn a_source_video_keeps_its_place_as_its_picture_arrives(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    for style in [UiStyle::Bancada, UiStyle::Palco, UiStyle::Caderno] {
        cx.update(|_, cx| layout::show(style, ScenesForm::Table, cx));
        for width in [1260., 640.] {
            cx.simulate_resize(size(kit::fixed(width), kit::fixed(900.)));
            let place = ShowcasePlace::Place(GuidePlace::Screen(Destination::Highlights));
            shell.update_in(cx, |shell, window, cx| shell.show_place(place, window, cx));
            cx.run_until_parked();
            let highlights = shell.read_with(cx, |shell, _| shell.highlights_for_tests());
            highlights.update(cx, |highlights, cx| {
                highlights.forget_pictures_for_tests(cx)
            });
            draw(cx);
            let said = format!("{style:?} at {width}");
            assert!(
                cx.debug_bounds("list-view").is_some(),
                "{said}: the sources"
            );
            assert!(cx.debug_bounds("row-picture").is_some(), "{said}");
            // Nor as Bardo finds that their files are gone.
            let slot = cx.debug_bounds("row-picture");
            let list = cx.debug_bounds("list-view");
            highlights.update(cx, |highlights, cx| highlights.lose_files_for_tests(cx));
            draw(cx);
            assert_eq!(cx.debug_bounds("row-picture"), slot, "{said}");
            assert_eq!(cx.debug_bounds("list-view"), list, "{said}");
        }
    }
}

/// Draws the window as it stands, with nothing that waits run first.
fn draw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

/// Where the listed videos are, in their order.
fn rows(cx: &mut VisualTestContext) -> Vec<Bounds<Pixels>> {
    draw(cx);
    (0..16)
        .filter_map(|ix| cx.debug_bounds(format!("video-list-row-{ix}").leak()))
        .collect()
}

/// The shortest and the longest that is said of where a video stands.
fn extremes() -> Vec<(&'static str, NextStep, StageNote)> {
    let costs = |cents: u64, at_most: bool| SpendEstimate {
        providers: vec![ProviderEstimate {
            provider: Provider::Kling,
            amount: Some(Money::from_cents(cents)),
            spent: Money::default(),
            budget: None,
            level: None,
            paid_by: KeyPayer::App,
            at_most,
        }],
        ..SpendEstimate::default()
    };
    let to_do = |stage, step, estimate, finals| {
        NextStep::Do(NextAction {
            stage,
            step,
            estimate,
            finals,
        })
    };
    vec![
        (
            "a short step",
            to_do(Stage::Render, StepKind::Render, None, None),
            StageNote::RenderReady,
        ),
        (
            "the longest step",
            to_do(Stage::Scenes, StepKind::CheckWords(12), None, None),
            StageNote::CustomWords(12),
        ),
        (
            "a script to write again",
            to_do(
                Stage::Script,
                StepKind::RewriteScript,
                Some(costs(1240, false)),
                None,
            ),
            StageNote::ScriptBriefChanged,
        ),
        (
            "drafts and their finals",
            to_do(
                Stage::Clips,
                StepKind::AnimateClips(24),
                Some(costs(1240, false)),
                Some(costs(4860, false)),
            ),
            StageNote::Clips {
                done: 12,
                total: 24,
            },
        ),
        (
            "the most drafts may cost, and their finals",
            to_do(
                Stage::Clips,
                StepKind::AnimateClips(24),
                Some(costs(1240, true)),
                Some(costs(4860, false)),
            ),
            StageNote::ScriptToReview,
        ),
        (
            "the most it may cost",
            to_do(
                Stage::Clips,
                StepKind::AnimateClips(24),
                Some(costs(1240, true)),
                None,
            ),
            StageNote::Clips {
                done: 12,
                total: 24,
            },
        ),
        (
            "Bardo at work",
            NextStep::Working(Stage::Narration),
            StageNote::Working,
        ),
        (
            "a post on its way",
            NextStep::WaitingOnPost {
                at: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(1_790_000_000)),
            },
            StageNote::ExportReady,
        ),
        (
            "a post held",
            NextStep::WaitingOnPost { at: None },
            StageNote::ExportReady,
        ),
    ]
}

fn say_of_all(
    projects: &Entity<ProjectsScreen>,
    next: &NextStep,
    note: StageNote,
    cx: &mut VisualTestContext,
) {
    projects.update(cx, |projects, cx| {
        let status = next.stage().map(|stage| StageStatus {
            stage,
            state: StageState::Open,
            note,
        });
        let progress = VideoProgress {
            stages: [Stage::Script, Stage::Narration, Stage::Scenes, Stage::Clips]
                .map(|stage| StageStatus {
                    stage,
                    state: StageState::Open,
                    note,
                })
                .to_vec(),
            status,
            next: next.clone(),
            posted_at: None,
        };
        projects.read_for_tests(|_: VideoProjectId| Some(progress.clone()), cx);
    });
}
