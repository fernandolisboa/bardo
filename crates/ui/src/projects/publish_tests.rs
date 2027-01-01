//! The numbers of Render and Publish follow the ticks, and what a network
//! says of itself keeps its words whole in a narrow window (issue #874).

use bardo_app::bardo_domain::{
    CaptionStyle, Job, JobKind, Network, ScenesForm, UiLanguage, UiStyle, VideoProject,
};
use bardo_app::{Bardo, EditAction, TextRole};
use gpui_kit::{
    AppContext as _, Entity, FontWeight, TestAppContext, VisualTestContext, point, size,
};

use super::export::Rewrite;
use super::{ProjectsScreen, Stage};
use crate::{appearance, kit, layout};

pub(super) const STYLES: [UiStyle; 3] = [UiStyle::Bancada, UiStyle::Palco, UiStyle::Caderno];

pub(crate) fn render_ready(bardo: &Bardo) -> VideoProject {
    bardo
        .channels()
        .unwrap()
        .into_iter()
        .flat_map(|channel| bardo.video_projects(channel.id).unwrap())
        .find(|video| video.title == bardo_e2e::seed::PROJECT_TITLE)
        .unwrap()
}

pub(super) fn on_stage<'a>(
    folder: &std::path::Path,
    stage: Stage,
    cx: &'a mut TestAppContext,
) -> (Entity<ProjectsScreen>, &'a mut VisualTestContext) {
    let bardo = crate::headless::showcase(folder);
    let project = render_ready(&bardo);
    cx.update(|cx| {
        gpui_kit::init(cx);
        appearance::init(UiStyle::Bancada, appearance::Choices::of(&bardo), cx);
        layout::follow(&bardo, cx);
    });
    let bardo = cx.new(|_| bardo);
    let (screen, cx) = cx.add_window_view(|window, cx| ProjectsScreen::new(bardo, window, cx));
    screen.update_in(cx, |screen, window, cx| {
        screen.show_project(project.id, window, cx);
        screen.show_stage(stage, window, cx);
    });
    cx.simulate_resize(size(kit::fixed(1400.), kit::fixed(1000.)));
    (screen, cx)
}

/// Whether `id` is on screen, a price in its label or not.
pub(super) fn shows(id: &'static str, cx: &mut VisualTestContext) -> bool {
    cx.run_until_parked();
    cx.debug_bounds(id).is_some()
}

#[gpui_kit::test]
fn the_render_counts_the_ticks_and_offers_what_it_waits_for(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (screen, cx) = on_stage(folder.path(), Stage::Render, cx);
    let total = screen.update_in(cx, |screen, window, cx| {
        let review = screen.render_review.as_ref().unwrap();
        let found = screen.bardo.read(cx).render_checks(review).run().unwrap();
        screen.render_found = Some(found);
        screen.load(window, cx);
        let review = screen.render_review.as_ref().unwrap();
        // Every network ticked, whatever its last file says.
        let all: Vec<_> = (review.targets.iter())
            .filter(|target| target.can_render())
            .map(|target| target.account)
            .collect();
        for account in &all {
            screen.toggle_target(*account, true, cx);
        }
        assert_eq!(screen.chosen_targets(), all);
        assert!(all.len() > 1, "one network says nothing of a count");
        screen.toggle_target(all[0], false, cx);
        assert_eq!(screen.chosen_targets(), all[1..]);
        // Another network's settings leave it out still.
        screen.selected_target = Some(all[1]);
        screen.fill_render_settings(true, window, cx);
        screen.save_render_settings(false, window, cx);
        assert_eq!(screen.chosen_targets(), all[1..]);
        all.len()
    });
    assert!(shows("render-start", cx));
    assert!(!shows("render-compose", cx));

    // Something to compose holds the button, never the ticks.
    screen.update(cx, |screen, cx| {
        let review = screen.render_review.as_mut().unwrap();
        review.scenes_to_compose = true;
        review.scenes_can_compose = 2;
        assert_eq!(screen.chosen_targets().len(), total - 1);
        cx.notify();
    });
    assert!(shows("render-compose", cx));
    assert!(!shows("render-start", cx));
    // While they are made there is nothing to press.
    screen.update(cx, |screen, cx| {
        screen.render_review.as_mut().unwrap().composing = true;
        cx.notify();
    });
    assert!(!shows("render-compose", cx));
    assert!(!shows("render-start", cx));
}

/// Composing a scene changes the cut while the last one is still being
/// checked: the stage stayed on *Checking* with nothing to press.
#[gpui_kit::test]
fn a_cut_that_moves_while_it_is_checked_is_checked_again(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (screen, cx) = on_stage(folder.path(), Stage::Render, cx);
    screen.update_in(cx, |screen, window, cx| {
        assert!(screen.render_checking.is_some());
        let id = screen.project.unwrap();
        screen.bardo.update(cx, |bardo, _| {
            let mut editor = bardo.open_editor(id).unwrap();
            let style = EditAction::SetCaptionStyle(CaptionStyle::Punch);
            bardo.edit(&mut editor, style).unwrap();
        });
        screen.load(window, cx);
        assert!(!screen.render_review.as_ref().unwrap().is_checked());
    });
    cx.run_until_parked();
    screen.update(cx, |screen, _| {
        assert!(screen.render_review.as_ref().unwrap().is_checked());
    });
}

#[gpui_kit::test]
fn one_networks_texts_ask_before_they_replace_what_is_typed(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (screen, cx) = on_stage(folder.path(), Stage::Publish, cx);
    screen.update_in(cx, |screen, window, cx| {
        screen.pick_network(Network::YouTube, window, cx);
        // Words typed and not saved count as the user's.
        screen.use_title("Typed and not saved".to_owned(), window, cx);
        let of = Rewrite::One(Network::YouTube);
        screen.ask_generate_metadata(of, window, cx);
        assert_eq!(screen.confirm_metadata, Some(of));
        // The question goes with the network it is about.
        screen.pick_network(Network::TikTok, window, cx);
        assert_eq!(screen.confirm_metadata, None);
        screen.use_title("x".to_owned(), window, cx);
    });
}

/// The next post opened as far down as the last one was left, past the
/// button that sends it.
#[gpui_kit::test]
fn another_network_shows_its_post_from_the_top(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (screen, cx) = on_stage(folder.path(), Stage::Publish, cx);
    screen.update_in(cx, |screen, window, cx| {
        screen.pick_network(Network::YouTube, window, cx);
        let top = screen.publish_scroll.offset();
        let down = point(top.x, top.y - kit::fixed(120.));
        screen.publish_scroll.set_offset(down);
        // The one already shown stays where it is being read.
        screen.pick_network(Network::YouTube, window, cx);
        assert_eq!(screen.publish_scroll.offset(), down);
        screen.pick_network(Network::TikTok, window, cx);
        assert_eq!(screen.publish_scroll.offset(), top);
    });
}

/// The top of the stage is out of sight from the button, so what happens
/// after it is pressed is said where it is.
#[gpui_kit::test]
fn one_networks_rewrite_says_beside_its_texts_how_it_goes(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (screen, cx) = on_stage(folder.path(), Stage::Publish, cx);
    cx.simulate_resize(size(kit::fixed(1400.), kit::fixed(4000.)));
    let button = |cx: &mut VisualTestContext| {
        shows("metadata-rewrite-one", cx) || shows("priced-metadata-rewrite-one", cx)
    };
    screen.update_in(cx, |screen, window, cx| {
        screen.export_summary.as_mut().unwrap().rendered = 1;
        screen.pick_network(Network::YouTube, window, cx);
    });
    assert!(button(cx));
    screen.update(cx, |screen, cx| {
        let view = screen.export_view.as_mut().unwrap();
        let owner = screen.bardo.read(cx).profile().id;
        view.metadata_job = Some(Job::new(owner, JobKind::Metadata, "{}"));
        view.writing = vec![Network::YouTube];
        cx.notify();
    });
    assert!(shows("rewrite-running", cx));
    assert!(!button(cx));
    // Another network's button waits in its place.
    screen.update(cx, |screen, cx| {
        screen.export_view.as_mut().unwrap().writing = vec![Network::TikTok];
        cx.notify();
    });
    assert!(!shows("rewrite-running", cx));
    assert!(button(cx));

    // Without a key it cannot start, and says so there and only there.
    screen.update_in(cx, |screen, window, cx| {
        screen.export_view.as_mut().unwrap().metadata_job = None;
        screen.ask_generate_metadata(Rewrite::One(Network::YouTube), window, cx);
        assert!(screen.rewrite_error.is_some());
        assert_eq!(screen.export_error, None);
        screen.export_summary.as_mut().unwrap().rendered = 1;
    });
    assert!(shows("rewrite-error", cx));
    screen.update_in(cx, |screen, window, cx| {
        screen.pick_network(Network::TikTok, window, cx);
        assert_eq!(screen.rewrite_error, None);
    });
}

#[gpui_kit::test]
fn a_networks_line_and_its_notes_break_between_words(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (screen, cx) = on_stage(folder.path(), Stage::Publish, cx);
    for language in [UiLanguage::PtBr, UiLanguage::EnUs] {
        screen.update(cx, |screen, cx| {
            screen.bardo.update(cx, |bardo, cx| {
                bardo.set_ui_language(language).unwrap();
                cx.notify();
            });
        });
        cx.run_until_parked();
        screen.update_in(cx, |screen, window, cx| {
            screen.show_stage(Stage::Publish, window, cx);
            screen.pick_network(Network::YouTube, window, cx);
            // The stage opens once a file is rendered; what is measured
            // here says the same without one.
            screen.export_summary.as_mut().unwrap().rendered = 1;
            // Open over the list where the window is narrow.
            layout::set_inspector_over("Close".into(), "Open".into(), Some(true), cx);
        });
        // The longest word of each, as it is drawn.
        let (fact, kind) = match language {
            UiLanguage::PtBr => ("renderizadas", "cumprida"),
            UiLanguage::EnUs => ("rendered", "promise"),
        };
        for style in STYLES {
            cx.update(|_, cx| layout::show(style, ScenesForm::Table, cx));
            for width in [640., 700., 1000.] {
                cx.simulate_resize(size(kit::fixed(width), kit::fixed(4000.)));
                cx.run_until_parked();
                let said = format!("{language:?}, {style:?} at {width}");
                let mut wide = |word: &'static str, role, weight| {
                    cx.update(|window, cx| kit::text_width(word, role, weight, None, window, cx))
                };
                let fact = wide(fact, TextRole::Body, FontWeight::NORMAL);
                let kind = wide(kind, TextRole::Caption, FontWeight::SEMIBOLD);
                let line = cx.debug_bounds("export-facts");
                let line = line.unwrap_or_else(|| panic!("no facts in {said}"));
                assert!(line.size.width > fact, "{line:?} in {said}");
                assert!(line.right() <= kit::fixed(width), "{line:?} in {said}");
                let head = cx.debug_bounds("post-head-title");
                let head = head.unwrap_or_else(|| panic!("no post in {said}"));
                assert!(head.size.width > fact, "{head:?} in {said}");
                let note = cx.debug_bounds("note-kind");
                let note = note.unwrap_or_else(|| panic!("no note in {said}"));
                assert!(note.size.width >= kind, "{note:?} in {said}");
                let acts = cx.debug_bounds("note-acts").unwrap();
                assert!(
                    acts.left() >= note.right() || acts.top() >= note.bottom(),
                    "{acts:?} over {note:?} in {said}"
                );
                // That Claude is writing them, here and at the top.
                let write = |on: bool, cx: &mut VisualTestContext| {
                    screen.update(cx, |screen, cx| {
                        let owner = screen.bardo.read(cx).profile().id;
                        let view = screen.export_view.as_mut().unwrap();
                        view.metadata_job = on.then(|| Job::new(owner, JobKind::Metadata, "{}"));
                        view.writing = on.then_some(Network::YouTube).into_iter().collect();
                        cx.notify();
                    });
                    cx.run_until_parked();
                };
                write(true, cx);
                let column = cx.debug_bounds("rewrite-column").unwrap();
                for line in ["rewrite-running", "metadata-running"] {
                    let line = cx.debug_bounds(line).unwrap();
                    assert!(
                        line.right() <= column.right() + kit::fixed(0.5),
                        "{line:?} past {column:?} in {said}"
                    );
                }
                write(false, cx);
            }
        }
    }
}
