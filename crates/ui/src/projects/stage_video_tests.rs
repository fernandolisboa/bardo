//! What plays on Render, Publish and Highlight, and when it is freed
//! (issue #905).

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use bardo_app::bardo_domain::{
    AspectRatio, NetworkAccountId, ProfileId, Render, RenderId, RenderRepository as _,
};
use bardo_app::{ExportBlock, Film, FilmOf, StageVideo};
use gpui_kit::{Entity, TestAppContext, VisualTestContext, size};

use super::super::publish_tests::{STYLES, on_stage, render_ready, shows};
use super::super::{EditorAt, OpenEditor, ProjectsScreen, Stage};
use crate::dossier::DossierChanged;
use crate::kit::{self, PlayerAct};
use crate::layout;

/// A highlight's page had two buttons that open the editor (issue #975).
#[gpui_kit::test]
fn a_highlight_opens_the_editor_from_one_button(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (screen, cx) = on_stage(folder.path(), Stage::Highlight, cx);
    assert!(shows("edit-highlight-video", cx));
    assert!(!shows("stage-video-edit", cx));
    let asked = Rc::new(RefCell::new(None));
    let heard = Rc::clone(&asked);
    let _listening = cx.update(|_, cx| {
        cx.subscribe(&screen, move |_, event: &OpenEditor, _| {
            *heard.borrow_mut() = Some(event.project);
        })
    });
    let open = cx.debug_bounds("edit-highlight-video").unwrap();
    cx.simulate_click(open.center(), gpui_kit::Modifiers::default());
    cx.run_until_parked();
    assert_eq!(asked.take(), screen.update(cx, |screen, _| screen.project));
}

/// Waits for real work: the proxies' job, a picture from ffmpeg.
pub(in crate::projects) fn until(
    what: &str,
    screen: &Entity<ProjectsScreen>,
    cx: &mut VisualTestContext,
    met: impl Fn(&ProjectsScreen) -> bool,
) {
    for _ in 0..600 {
        cx.run_until_parked();
        if screen.update(cx, |screen, _| met(screen)) {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
        screen.update_in(cx, |screen, window, cx| {
            // The shell reads the video again as its jobs move.
            if screen.stage_player.film().is_none() {
                screen.load(window, cx);
            }
            cx.notify();
        });
    }
    let shown = screen.update(cx, |screen, _| format!("{:?}", screen.stage_player.shown));
    panic!("{what}: {shown}");
}

pub(in crate::projects) fn with_picture(screen: &ProjectsScreen) -> bool {
    (screen.stage_player.player.as_ref()).is_some_and(|player| player.frame.is_some())
}

fn film(screen: &Entity<ProjectsScreen>, cx: &mut VisualTestContext) -> Film {
    screen.update(cx, |screen, _| screen.stage_player.film().unwrap().clone())
}

/// The first target whose file has this shape.
fn target_of(screen: &ProjectsScreen, aspect: AspectRatio) -> NetworkAccountId {
    let review = screen.render_review.as_ref().unwrap();
    (review.targets.iter())
        .find(|target| target.preset.aspect == aspect && !target.last_current)
        .unwrap()
        .account
}

fn pick(screen: &Entity<ProjectsScreen>, aspect: AspectRatio, cx: &mut VisualTestContext) {
    screen.update(cx, |screen, cx| {
        screen.selected_target = Some(target_of(screen, aspect));
        cx.notify();
    });
    until("a picture", screen, cx, with_picture);
}

#[gpui_kit::test]
fn a_stage_plays_its_video_and_frees_it(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (screen, cx) = on_stage(folder.path(), Stage::Render, cx);
    cx.executor().allow_parking();
    pick(&screen, AspectRatio::Landscape, cx);
    let wide = film(&screen, cx);
    assert_eq!(
        (wide.of, wide.aspect),
        (FilmOf::Cut, AspectRatio::Landscape)
    );
    let state = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        screen.update(cx, |screen, _| {
            (
                screen.stage_player.position(),
                screen.stage_player.is_playing(),
            )
        })
    };
    assert_eq!(state(cx), (Duration::ZERO, false), "at rest until asked");

    // Paused somewhere, another network's shape stands there too.
    let there = wide.duration / 2;
    let act = |act: PlayerAct, cx: &mut VisualTestContext| {
        screen.update(cx, |screen, cx| screen.act_on_stage_video(act, cx));
    };
    act(PlayerAct::Go(there), cx);
    pick(&screen, AspectRatio::Vertical, cx);
    assert_eq!(film(&screen, cx).aspect, AspectRatio::Vertical);
    assert_eq!(state(cx), (there, false));

    // Reading the video again leaves it playing.
    act(PlayerAct::Toggle, cx);
    screen.update_in(cx, |screen, window, cx| {
        screen.load(window, cx);
        cx.notify();
    });
    assert!(state(cx).1);

    // *Open the edit* goes to the same moment.
    let asked = Rc::new(RefCell::new(None));
    let heard = Rc::clone(&asked);
    let _listening = cx.update(|_, cx| {
        cx.subscribe(&screen, move |_, event: &OpenEditor, _| {
            *heard.borrow_mut() = Some(event.at);
        })
    });
    act(PlayerAct::Toggle, cx);
    let (at, playing) = state(cx);
    assert!(!playing && at >= there);
    let open = cx.debug_bounds("stage-video-edit").unwrap().center();
    cx.simulate_click(open, gpui_kit::Modifiers::default());
    cx.run_until_parked();
    assert_eq!(asked.take(), Some(EditorAt::Moment(at)));

    // Off the stage there is no player and no picture; back, it is where
    // it was left.
    screen.update_in(cx, |screen, window, cx| {
        screen.show_stage(Stage::Script, window, cx);
    });
    cx.run_until_parked();
    screen.update(cx, |screen, _| {
        assert!(screen.stage_player.player.is_none());
        assert!(screen.stage_player.wave.is_none());
    });
    screen.update_in(cx, |screen, window, cx| {
        screen.show_stage(Stage::Render, window, cx);
    });
    until("a picture", &screen, cx, with_picture);
    assert_eq!(state(cx), (at, false));

    // Off the screen, the shell asks for the same.
    act(PlayerAct::Toggle, cx);
    screen.update_in(cx, |screen, window, cx| {
        screen.rest_stage_video(window, cx);
        assert!(screen.stage_player.player.is_none());
        assert!(screen.stage_player.shown.is_none());
    });
}

/// A file for one of the video's networks, as a render leaves it.
pub(crate) fn rendered(
    folder: &std::path::Path,
    screen: &Entity<ProjectsScreen>,
    cx: &mut VisualTestContext,
) -> Render {
    screen.update_in(cx, |screen, window, cx| {
        let review = screen.render_review.as_ref().unwrap();
        let target = &review.targets[0];
        let project = screen.project.unwrap();
        let mut render = Render {
            id: RenderId::new(),
            owner: ProfileId::new(),
            project,
            account: target.account,
            network: target.network,
            preset: target.preset,
            file: "rendered.mkv".into(),
            encoder: "libopenh264".into(),
            duration: Duration::from_secs(1),
            size_bytes: 1,
            loudness: None,
            cut: "an earlier one".into(),
            timing: None,
            credits: Default::default(),
            excerpts: None,
            graphics: None,
            job: None,
            warnings: Vec::new(),
            shows: Vec::new(),
            rendered_at: std::time::SystemTime::now(),
        };
        let bardo = screen.bardo.read(cx);
        render.owner = render_ready(bardo).owner;
        let path = bardo.render_path(&render);
        let clip = (std::fs::read_dir(path.parent().unwrap()).unwrap())
            .map(|entry| entry.unwrap().path())
            .find(|path| {
                path.extension()
                    .is_some_and(|kind| kind == "mp4" || kind == "mkv")
            })
            .expect("the showcase has clips");
        std::fs::copy(clip, path).unwrap();
        let database = bardo_storage::Database::open(&folder.join("bardo.db")).unwrap();
        database.save_render(&render).unwrap();
        screen.selected_network = Some(render.network);
        screen.load(window, cx);
        cx.notify();
        render
    })
}

#[gpui_kit::test]
fn publish_plays_the_file_that_goes_out(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (screen, cx) = on_stage(folder.path(), Stage::Publish, cx);
    cx.executor().allow_parking();
    let render = rendered(folder.path(), &screen, cx);
    until("a picture", &screen, cx, with_picture);
    let shown = film(&screen, cx);
    assert_eq!((shown.of, shown.duration), (FilmOf::File, render.duration));
    assert!(cx.debug_bounds("stage-video").is_some());

    // Render shows the same file, which stops on the way and stays there.
    screen.update(cx, |screen, cx| {
        screen.selected_target = Some(render.account);
        screen.act_on_stage_video(PlayerAct::Toggle, cx);
        assert!(screen.stage_player.is_playing());
    });
    for stage in [Stage::Render, Stage::Publish] {
        screen.update_in(cx, |screen, window, cx| {
            screen.show_stage(stage, window, cx);
        });
        until("a picture", &screen, cx, with_picture);
        screen.update(cx, |screen, _| {
            assert!(!screen.stage_player.is_playing(), "{stage:?}");
        });
    }

    // Beside a wide one too, what is said of the file has room to be read.
    screen.update(cx, |screen, _| {
        let Some(StageVideo::Film(film)) = &mut screen.stage_player.shown else {
            panic!("the file plays");
        };
        std::sync::Arc::make_mut(film).aspect = AspectRatio::Landscape;
    });
    for style in STYLES {
        cx.update(|_, cx| layout::show(style, bardo_app::bardo_domain::ScenesForm::Table, cx));
        for width in [1260., 1000., 640.] {
            cx.simulate_resize(size(kit::fixed(width), kit::fixed(780.)));
            cx.run_until_parked();
            let picture = cx.debug_bounds("stage-video").unwrap();
            let texts = cx.debug_bounds("stage-video-texts").unwrap();
            let beside = texts.left() > picture.right();
            assert!(
                !beside || texts.size.width >= kit::fixed(super::FACTS),
                "{style:?} {width}: {texts:?}"
            );
            // The post's texts come before it, at the panel's width (#984).
            let post = cx.debug_bounds("post-head-title").unwrap();
            assert!(post.bottom() <= picture.top(), "{style:?} {width}");
            assert!(texts.right() <= kit::fixed(width), "{style:?} {width}");
        }
    }

    // One never rendered has nothing to watch.
    screen.update(cx, |screen, cx| {
        let view = screen.export_view.as_ref().unwrap();
        let none = view.targets.iter().find(|target| target.render.is_none());
        screen.selected_network = Some(none.unwrap().network);
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("stage-video").is_none());

    // A file that went says so in the player's place.
    let path = screen.update(cx, |screen, cx| screen.bardo.read(cx).render_path(&render));
    std::fs::remove_file(path).unwrap();
    screen.update_in(cx, |screen, window, cx| {
        screen.selected_network = Some(render.network);
        screen.load(window, cx);
        cx.notify();
    });
    cx.run_until_parked();
    screen.update(cx, |screen, _| {
        assert_eq!(screen.stage_player.shown, Some(StageVideo::FileGone));
        assert!(screen.stage_player.player.is_none());
    });
    assert!(cx.debug_bounds("stage-video").is_some());
}

/// In every style, wide and narrow: the picture has its shape, fits its
/// column and leaves the wave under it in the window.
#[gpui_kit::test]
fn the_picture_keeps_its_shape_and_fits(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (screen, cx) = on_stage(folder.path(), Stage::Render, cx);
    cx.executor().allow_parking();
    for (aspect, shape) in [
        (AspectRatio::Landscape, 16. / 9.),
        (AspectRatio::Vertical, 9. / 16.),
    ] {
        pick(&screen, aspect, cx);
        for style in STYLES {
            for (width, height) in [(1260., 780.), (640., 900.)] {
                cx.update(|_, cx| {
                    layout::show(style, bardo_app::bardo_domain::ScenesForm::Table, cx)
                });
                cx.update(|_, cx| {
                    // As the shell says it.
                    let window = layout::Room {
                        window: width,
                        height,
                        ..layout::Room::default()
                    };
                    layout::set_room(window, cx);
                });
                cx.simulate_resize(size(kit::fixed(width), kit::fixed(height)));
                cx.run_until_parked();
                let at = format!("{style:?} {aspect:?} {width}");
                let picture = cx.debug_bounds("stage-video").unwrap();
                let found = picture.size.width / picture.size.height;
                assert!((found - shape).abs() < 0.02, "{at}: {found}");
                assert!(picture.right() <= kit::fixed(width), "{at}");
                assert!(picture.size.height > kit::fixed(120.), "{at}");
                let wave = cx.debug_bounds("player-wave").unwrap();
                assert!(wave.size.width > kit::fixed(90.), "{at}: {wave:?}");
                assert!(wave.top() >= picture.bottom(), "{at}");
            }
        }
    }
}

/// A file deleted while another stage was on screen is said to be gone as
/// Publish opens, by its row as by the player.
#[gpui_kit::test]
fn publish_looks_for_its_files_as_it_opens(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (screen, cx) = on_stage(folder.path(), Stage::Publish, cx);
    let render = rendered(folder.path(), &screen, cx);
    let file = screen.update(cx, |screen, cx| {
        screen.pick_stage(Stage::Script, cx);
        screen.bardo.read(cx).render_path(&render)
    });
    let mut removed = Ok(());
    for _ in 0..200 {
        cx.run_until_parked();
        removed = std::fs::remove_file(&file);
        if removed.is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    removed.expect("nothing holds the file once another stage is open");
    screen.update(cx, |screen, cx| {
        screen.pick_stage(Stage::Publish, cx);
        let view = screen.export_view.as_ref().unwrap();
        let mut targets = view.targets.iter();
        let target = targets.find(|target| target.network == render.network);
        assert!(target.unwrap().file_gone);
    });
}

/// A credit turned on or a declaration removed on Dossier reaches Render
/// and Publish at once: the file made before is out of date.
#[gpui_kit::test]
fn a_change_of_the_credits_reads_the_renders_again(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (screen, cx) = on_stage(folder.path(), Stage::Dossier, cx);
    let render = rendered(folder.path(), &screen, cx);
    let database = bardo_storage::Database::open(&folder.path().join("bardo.db")).unwrap();
    let again = Render {
        encoder: "another".into(),
        ..render
    };
    database.save_render(&again).unwrap();
    let encoder = |screen: &ProjectsScreen| {
        let view = screen.export_view.as_ref().unwrap();
        let target = (view.targets.iter()).find(|target| target.network == again.network);
        target.unwrap().render.as_ref().unwrap().encoder.clone()
    };
    screen.update(cx, |screen, cx| {
        assert_ne!(encoder(screen), "another");
        let media = screen.dossier.read(cx).media().clone();
        media.update(cx, |_, cx| cx.emit(DossierChanged));
    });
    cx.run_until_parked();
    screen.update(cx, |screen, _| assert_eq!(encoder(screen), "another"));

    // The words of a file declared again say it too, as they are saved.
    let told = Rc::new(RefCell::new(0));
    let heard = Rc::clone(&told);
    let media = screen.update(cx, |screen, cx| screen.dossier.read(cx).media().clone());
    let _listening = cx.update(|_, cx| {
        cx.subscribe(&media, move |_, _: &DossierChanged, _| {
            *heard.borrow_mut() += 1
        })
    });
    media.update_in(cx, |media, window, cx| {
        media.edit_first_for_tests(window, cx);
        media.save_for_tests(window, cx);
    });
    cx.run_until_parked();
    let said = media.read_with(cx, |media, _| media.said_for_tests());
    assert_eq!(*told.borrow(), 1, "{said}");
}

/// A rendered file moved or deleted is not ready to publish: its row, its
/// box and the way back to Render say so (issue #962).
#[gpui_kit::test]
fn a_file_that_is_gone_leads_back_to_render(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (screen, cx) = on_stage(folder.path(), Stage::Publish, cx);
    let render = rendered(folder.path(), &screen, cx);
    let bardo_export = |cx: &mut VisualTestContext| {
        screen.update(cx, |screen, _| {
            let view = screen.export_view.as_ref().unwrap();
            let target = (view.targets.iter())
                .find(|target| target.network == render.network)
                .unwrap();
            (target.file_gone, target.block())
        })
    };
    assert_eq!(bardo_export(cx), (false, None));
    assert!(screen.update(cx, |screen, _| screen.chosen_networks()) == [render.network]);

    // Deleted while the stage is open, with another network picked, since
    // Windows keeps a file that plays: *Export* on what was read before
    // starts nothing.
    let file = screen.update_in(cx, |screen, window, cx| {
        let view = screen.export_view.as_ref().unwrap();
        let other = (view.targets.iter())
            .map(|target| target.network)
            .find(|network| *network != render.network)
            .unwrap();
        screen.pick_network(other, window, cx);
        screen.bardo.read(cx).render_path(&render)
    });
    let mut removed = Ok(());
    for _ in 0..200 {
        cx.run_until_parked();
        removed = std::fs::remove_file(&file);
        if removed.is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    removed.expect("nothing holds the file once another network is picked");
    assert!(shows("export-start", cx));
    press("export-start", cx);
    press("export-confirm", cx);
    screen.update_in(cx, |screen, window, cx| {
        assert!(screen.export_error.is_some());
        screen.pick_network(render.network, window, cx);
        screen.load(window, cx);
        assert!(screen.export_view.as_ref().unwrap().export_job.is_none());
        assert_eq!(screen.chosen_networks(), []);
    });
    assert_eq!(bardo_export(cx), (true, Some(ExportBlock::FileGone)));
    assert!(!shows("export-start", cx));

    // In every style, whole in a narrow window, with the way to Render.
    for style in STYLES {
        cx.update(|_, cx| {
            layout::show(style, bardo_app::bardo_domain::ScenesForm::Table, cx);
            layout::set_inspector_over("Close".into(), "Open".into(), Some(true), cx);
        });
        for width in [640., 1000., 1400.] {
            cx.simulate_resize(size(kit::fixed(width), kit::fixed(4000.)));
            assert!(shows("export-render-again", cx), "{style:?} at {width}");
            let button = cx.debug_bounds("export-render-again").unwrap();
            assert!(
                button.right() <= kit::fixed(width),
                "{button:?} in {style:?} at {width}"
            );
        }
    }
    press("export-render-again", cx);
    screen.update(cx, |screen, _| {
        assert_eq!(screen.stage, Stage::Render);
        assert_eq!(screen.selected_target, Some(render.account));
        assert!(screen.chosen_targets().contains(&render.account));
    });
}

/// A file of an earlier cut exports, once the user has read how many of
/// those chosen are (issue #962).
#[gpui_kit::test]
fn a_file_of_an_earlier_cut_asks_before_it_is_exported(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (screen, cx) = on_stage(folder.path(), Stage::Publish, cx);
    let render = rendered(folder.path(), &screen, cx);
    let job = |cx: &mut VisualTestContext| {
        screen.update_in(cx, |screen, window, cx| {
            screen.load(window, cx);
            screen.export_view.as_ref().unwrap().export_job.is_some()
        })
    };
    assert!(!shows("export-question", cx));
    press("export-start", cx);
    assert!(!job(cx), "asked, not started");

    // Its own buttons answer it, in every style and a narrow window.
    for style in STYLES {
        cx.update(|_, cx| {
            layout::show(style, bardo_app::bardo_domain::ScenesForm::Table, cx);
        });
        for width in [640., 1000., 1400.] {
            cx.simulate_resize(size(kit::fixed(width), kit::fixed(2000.)));
            assert!(shows("export-question", cx), "{style:?} at {width}");
            assert!(!shows("export-start", cx), "{style:?} at {width}");
            let card = cx.debug_bounds("export-question").unwrap();
            let yes = cx.debug_bounds("export-confirm").unwrap();
            assert!(
                yes.right() <= card.right() && card.right() <= kit::fixed(width),
                "{yes:?} in {card:?}, {style:?} at {width}"
            );
        }
    }

    // Another choice of networks is another question.
    screen.update(cx, |screen, cx| {
        screen.toggle_network(render.network, false, cx);
        screen.toggle_network(render.network, true, cx);
    });
    assert!(!shows("export-question", cx));
    press("export-start", cx);
    press("export-confirm", cx);
    assert!(job(cx));
    assert!(!shows("export-question", cx));
}

/// The question before a render or an export takes the place of the button
/// that asked: the keyboard goes to its answer, and back with *Go back*
/// (issue #536).
#[gpui_kit::test]
fn the_question_takes_the_keyboard_and_gives_it_back(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (screen, cx) = on_stage(folder.path(), Stage::Render, cx);
    let enter = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.simulate_keystrokes("enter");
        cx.simulate_event(gpui_kit::KeyUpEvent {
            keystroke: gpui_kit::Keystroke::parse("enter").unwrap(),
        });
        cx.run_until_parked();
    };
    screen.update_in(cx, |screen, window, cx| {
        let review = screen.render_review.as_ref().unwrap();
        let found = screen.bardo.read(cx).render_checks(review).run().unwrap();
        screen.render_found = Some(found);
        screen.load(window, cx);
        let account = screen.render_review.as_ref().unwrap().targets[0].account;
        screen.toggle_target(account, true, cx);
    });
    let held = |screen: &Entity<ProjectsScreen>, cx: &mut VisualTestContext| {
        screen.update_in(cx, |_, window, cx| window.focused(cx))
    };
    press("render-start", cx);
    assert!(shows("render-confirm", cx));
    let answer = held(&screen, cx);
    assert!(answer.is_some());
    press("render-confirm-back", cx);
    assert!(!shows("render-confirm", cx) && shows("render-start", cx));
    // Enter asks again, on the button that took the keyboard back.
    let asks = held(&screen, cx);
    assert!(asks.is_some() && asks != answer);
    enter(cx);
    assert!(shows("render-confirm", cx));
    assert!(held(&screen, cx).is_some_and(|now| Some(now) != asks));

    // The same on Publish, for a file of an earlier cut.
    let folder = tempfile::tempdir().unwrap();
    let (screen, cx) = on_stage(folder.path(), Stage::Publish, cx);
    rendered(folder.path(), &screen, cx);
    press("export-start", cx);
    assert!(shows("export-confirm", cx));
    press("export-confirm-back", cx);
    assert!(!shows("export-confirm", cx) && shows("export-start", cx));
    enter(cx);
    assert!(shows("export-confirm", cx));
    enter(cx);
    screen.update(cx, |screen, _| {
        assert!(screen.export_view.as_ref().unwrap().export_job.is_some());
    });
}

fn press(id: &'static str, cx: &mut VisualTestContext) {
    assert!(shows(id, cx), "no {id}");
    let at = cx.debug_bounds(id).unwrap().center();
    cx.simulate_click(at, gpui_kit::Modifiers::default());
    cx.run_until_parked();
}
