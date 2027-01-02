//! Publish starts with publishing (issue #984): what leads the post of the
//! picked network, for each thing that can be next, and that it is in view
//! in the window Bardo opens in.

use std::time::{Duration, SystemTime};

use bardo_app::bardo_domain::{
    AdReviewItem, Export, ExportRepository as _, Job, JobId, JobKind, JobRepository as _, Network,
    PostLink, Publication, PublicationId, PublicationKind, Render, RenderId, RenderRepository as _,
    Upload, UploadFailure, UploadStatus, VideoFormat, VideoProject, Visibility,
};
use bardo_app::{
    Bardo, ConnectionState, ExportTarget, GuidePlace, PublishedPost, Stage, Text, UploadReview,
    UploadState,
};
use gpui_kit::{Entity, Focusable as _, Modifiers, TestAppContext, VisualTestContext};

use super::ProjectsScreen;
use super::publish_tests::STYLES;
use crate::attention_tests::shell_on;
use crate::leading_tests::{in_view, leads, open};
use crate::{kit, layout};

type Videos = Entity<ProjectsScreen>;

/// The post of the picked network, ready to go: a file of the video as it
/// is, texts that fit and nothing exported or posted.
struct Ready {
    target: ExportTarget,
    review: UploadReview,
}

fn ready(folder: &std::path::Path, videos: &Videos, cx: &mut VisualTestContext) -> Ready {
    videos.update_in(cx, |screen, window, cx| {
        let review = screen.render_review.as_ref().unwrap();
        let target = (review.targets.iter())
            .find(|target| target.network == Network::YouTube)
            .unwrap();
        let bardo = screen.bardo.read(cx);
        let render = Render {
            id: RenderId::new(),
            owner: bardo.profile().id,
            project: screen.project.unwrap(),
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
            rendered_at: SystemTime::now(),
        };
        std::fs::write(bardo.render_path(&render), "a video").unwrap();
        let database = bardo_storage::Database::open(&folder.join("bardo.db")).unwrap();
        database.save_render(&render).unwrap();
        screen.pick_network(Network::YouTube, window, cx);
        screen.load(window, cx);
        let view = screen.export_view.as_ref().unwrap();
        let mut target = screen.shown_network(view).unwrap().clone();
        target.render_current = true;
        let mut review = screen.upload_now.clone().unwrap();
        review.render_current = true;
        review.connection = ConnectionState::Connected {
            channel: "Space Archives".into(),
        };
        assert!(review.can_upload(), "{:?}", review.block());
        assert_eq!(target.block(), None);
        Ready { target, review }
    })
}

/// Shows `target` as the picked network's, with its upload's review where
/// Bardo uploads to it.
fn show(
    videos: &Videos,
    target: &ExportTarget,
    review: Option<&UploadReview>,
    cx: &mut VisualTestContext,
) {
    videos.update(cx, |screen, cx| {
        screen.export_summary.as_mut().unwrap().rendered = 1;
        let view = screen.export_view.as_mut().unwrap();
        view.targets = vec![target.clone()];
        view.export_job = None;
        screen.selected_network = Some(target.network);
        screen.upload_now = review.cloned();
        screen.upload_draft = None;
        // An ad's items, read and acknowledged.
        let items = view.ad.as_ref().map(|ad| ad.keys()).unwrap_or_default();
        screen.ad_acknowledged = items.iter().map(|key| key.to_string()).collect();
        cx.notify();
    });
}

fn exported(target: &ExportTarget) -> ExportTarget {
    let render = target.render.as_ref().unwrap();
    ExportTarget {
        last: Some(Export {
            project: render.project,
            owner: render.owner,
            network: target.network,
            account: target.account,
            package: "a package".into(),
            video_file: "video.mp4".into(),
            render: render.id,
            post: String::new(),
            exported_at: SystemTime::now(),
        }),
        last_current: true,
        ..target.clone()
    }
}

fn posted(target: &ExportTarget) -> ExportTarget {
    let render = target.render.as_ref().unwrap();
    let now = SystemTime::now();
    ExportTarget {
        posted: Some(PublishedPost {
            publication: Publication {
                id: PublicationId::new(),
                owner: render.owner,
                project: render.project,
                account: target.account,
                network: target.network,
                render: render.id,
                link: Some(
                    PostLink::parse(Network::YouTube, "https://youtu.be/dQw4w9WgXcQ").unwrap(),
                ),
                kind: PublicationKind::Manual,
                posted_at: now,
                linked_at: now,
                checked_at: None,
                missing_since: None,
                insights_id: None,
            },
            history: Vec::new(),
            retention: None,
            access: None,
        }),
        ..exported(target)
    }
}

fn upload_is_scheduled(publication: &Publication) -> bool {
    (publication.upload()).is_some_and(|upload| upload.status == UploadStatus::Scheduled)
}

/// What an upload that is not over offers leads: its time, another go, or
/// now.
fn each_state_leads(videos: &Videos, ready: &Ready, what: &str, cx: &mut VisualTestContext) {
    let failed = videos.read_with(cx, |screen, cx| {
        let jobs = screen.bardo.read(cx).jobs();
        let job = jobs.iter().find(|job| job.can_retry());
        job.expect("a job that failed, in the showcase").id()
    });
    let tomorrow = SystemTime::now() + Duration::from_secs(24 * 60 * 60);
    let upload = |status, publish_at| Upload {
        status,
        publish_at,
        ..Upload::queued(Visibility::Public, failed)
    };
    let refused = UploadStatus::Failed(UploadFailure::UploadLimit);
    let rows = [
        (
            Network::YouTube,
            upload(UploadStatus::Scheduled, Some(tomorrow)),
            "schedule-change",
        ),
        (Network::YouTube, upload(refused, None), "upload-retry"),
        (
            Network::X,
            upload(
                UploadStatus::Failed(UploadFailure::ScheduleMissed),
                Some(SystemTime::now()),
            ),
            "missed-send",
        ),
    ];
    for (network, upload, lead) in rows {
        let mut target = posted(&ready.target);
        target.network = network;
        let post = target.posted.as_mut().unwrap();
        post.publication.network = network;
        post.publication.kind = PublicationKind::Uploaded(upload);
        post.publication.link = None;
        let mut review = ready.review.clone();
        review.network = network;
        review.replaces = Some(post.publication.clone());
        // The network goes on with a scheduled one by itself; Bardo sends
        // the others.
        let away = upload_is_scheduled(&post.publication);
        show(videos, &target, Some(&review), cx);
        for style in STYLES {
            cx.update(|_, cx| layout::show(style, style.scenes(), cx));
            let said = format!("{what}, {style:?}");
            assert_eq!(leads(cx), lead, "{said}");
            in_view(lead, &said, cx);
            assert!(cx.debug_bounds("post-line").is_none(), "{said}");
            // What is rarely needed comes after it.
            let at = cx.debug_bounds(lead).unwrap();
            let change = cx.debug_bounds("post-change").unwrap();
            assert!(at.bottom() <= change.top(), "{said}");
        }
        // Without its account it says so, and connecting it comes first.
        assert!(cx.debug_bounds("post-connect").is_none(), "{what}");
        review.connection = ConnectionState::NotConnected;
        show(videos, &target, Some(&review), cx);
        if away {
            assert_ne!(leads(cx), "post-connect", "{what}");
            in_view("post-connect", what, cx);
            assert!(cx.debug_bounds(lead).is_none(), "{what}");
        } else {
            assert_eq!(leads(cx), "post-connect", "{what}");
            in_view(lead, what, cx);
        }
        assert!(cx.debug_bounds("way-out-accounts").is_none(), "{what}");
    }
    // One whose account was refused says so with its own state, once.
    let mut target = posted(&ready.target);
    let post = target.posted.as_mut().unwrap();
    let signed_out = UploadStatus::Failed(UploadFailure::ReconnectNeeded);
    post.publication.kind = PublicationKind::Uploaded(upload(signed_out, None));
    post.publication.link = None;
    let mut review = ready.review.clone();
    review.replaces = Some(post.publication.clone());
    review.connection = ConnectionState::ReconnectNeeded {
        channel: String::new(),
    };
    show(videos, &target, Some(&review), cx);
    assert_eq!(leads(cx), "post-connect", "{what}");
    assert!(cx.debug_bounds("way-out-accounts").is_none(), "{what}");
    // One the network rejected starts over, and is not called ready.
    let rejected = UploadStatus::Failed(UploadFailure::Rejected("copyright".into()));
    let post = target.posted.as_mut().unwrap();
    post.publication.kind = PublicationKind::Uploaded(Upload {
        // Of a job that cannot run again.
        job: JobId::new(),
        ..upload(rejected, None)
    });
    let mut review = ready.review.clone();
    review.replaces = Some(post.publication.clone());
    show(videos, &target, Some(&review), cx);
    assert_eq!(leads(cx), "upload-review", "{what}");
    assert!(cx.debug_bounds("post-line").is_none(), "{what}");
}

/// Every row of the issue's table that a post made by hand goes through,
/// on the video now open.
fn each_step_leads(videos: &Videos, ready: &Ready, what: &str, cx: &mut VisualTestContext) {
    let Ready { target, review } = ready;
    let mut unconnected = review.clone();
    unconnected.connection = ConnectionState::NotConnected;
    let mut fileless = review.clone();
    fileless.render = None;
    let mut old = review.clone();
    old.render_current = false;
    let never = ExportTarget {
        render: None,
        ..target.clone()
    };
    let gone = ExportTarget {
        file_gone: true,
        ..target.clone()
    };
    let outdated = ExportTarget {
        render_current: false,
        ..target.clone()
    };
    let kick = ExportTarget {
        network: Network::Kick,
        ..target.clone()
    };
    type Row<'a> = (
        &'a str,
        &'a ExportTarget,
        Option<&'a UploadReview>,
        &'static str,
        &'a [&'static str],
        &'a [&'static str],
    );
    let alone = ExportTarget {
        file_only: true,
        ..target.clone()
    };
    let kick_alone = ExportTarget {
        file_only: true,
        ..kick.clone()
    };
    let (exported, posted) = (exported(target), posted(target));
    let older = ExportTarget {
        render_current: false,
        ..exported.clone()
    };
    let kick_older = ExportTarget {
        network: Network::Kick,
        ..older.clone()
    };
    let rows: [Row; 12] = [
        (
            "never rendered",
            &never,
            Some(&fileless),
            "export-render-again",
            &[],
            &["post-export", "upload-review"],
        ),
        (
            "gone",
            &gone,
            Some(review),
            "export-render-again",
            &[],
            &["post-export"],
        ),
        (
            "out of date",
            &outdated,
            Some(&old),
            "export-render-again",
            &[],
            &["post-export"],
        ),
        (
            "connected",
            target,
            Some(review),
            "upload-review",
            &["post-export"],
            &["post-connect"],
        ),
        (
            "not connected",
            target,
            Some(&unconnected),
            "post-export",
            &["post-connect"],
            &["upload-review"],
        ),
        (
            "only exports",
            &kick,
            None,
            "post-export",
            &[],
            &["post-connect", "upload-review"],
        ),
        (
            "no account",
            &alone,
            None,
            "post-export",
            &["post-accounts"],
            &["post-connect", "upload-review"],
        ),
        (
            "only exports, no account",
            &kick_alone,
            None,
            "post-export",
            &[],
            &["post-accounts", "post-connect", "upload-review"],
        ),
        (
            "exported",
            &exported,
            Some(&unconnected),
            "post-mark",
            &[],
            &["post-export"],
        ),
        (
            "exported before the video changed",
            &older,
            Some(&unconnected),
            "post-mark",
            &["export-render-again"],
            &["post-export"],
        ),
        (
            "exported before the video changed, to a network with no upload",
            &kick_older,
            None,
            "post-mark",
            &["export-render-again"],
            &["post-export"],
        ),
        (
            "posted",
            &posted,
            Some(&unconnected),
            "post-open",
            &[],
            &["post-export", "post-mark"],
        ),
    ];
    for style in STYLES {
        cx.update(|_, cx| layout::show(style, style.scenes(), cx));
        for (row, target, review, lead, beside, absent) in &rows {
            show(videos, target, *review, cx);
            let said = format!("{what}, {row}, {style:?}");
            assert_eq!(leads(cx), *lead, "{said}");
            in_view(lead, &said, cx);
            for id in *beside {
                in_view(id, &said, cx);
            }
            for id in *absent {
                assert!(cx.debug_bounds(id).is_none(), "{id}: {said}");
            }
        }
    }
}

#[gpui_kit::test]
fn a_long_videos_post_leads_with_its_next_step(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    open(&shell, GuidePlace::Stage(Stage::Publish), cx);
    let videos = shell.read_with(cx, |shell, _| shell.videos().clone());
    videos.update_in(cx, |screen, window, cx| {
        let id = screen.project.unwrap();
        screen.bardo.update(cx, |bardo, _| {
            (bardo.set_project_format(id, Some(VideoFormat::Long))).unwrap();
        });
        screen.load(window, cx);
    });
    let ready = ready(folder.path(), &videos, cx);
    show(&videos, &ready.target, Some(&ready.review), cx);
    cx.run_until_parked();
    each_step_leads(&videos, &ready, "a long video", cx);
    each_state_leads(&videos, &ready, "a long video", cx);
}

#[gpui_kit::test]
fn a_highlights_and_an_ads_post_lead_with_their_next_step(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    open(&shell, GuidePlace::Stage(Stage::Publish), cx);
    let videos = shell.read_with(cx, |shell, _| shell.videos().clone());
    let ready = ready(folder.path(), &videos, cx);
    type Kind = fn(&VideoProject) -> bool;
    let kinds: [(&str, Kind); 2] = [
        ("a highlight", VideoProject::is_highlight),
        ("an ad", VideoProject::is_ad),
    ];
    for (what, kind) in kinds {
        videos.update_in(cx, |screen, window, cx| {
            screen.show_newest(kind, window, cx);
            assert!(screen.open_project_is(kind), "{what} is open");
            screen.export_summary.as_mut().unwrap().rendered = 1;
            screen.show_stage(Stage::Publish, window, cx);
        });
        each_step_leads(&videos, &ready, what, cx);
        each_state_leads(&videos, &ready, what, cx);
    }
    // An ad's items hold its export: the way to them leads.
    let mut unconnected = ready.review.clone();
    unconnected.connection = ConnectionState::NotConnected;
    show(&videos, &ready.target, Some(&unconnected), cx);
    videos.update(cx, |screen, cx| {
        let view = screen.export_view.as_mut().unwrap();
        let claim = AdReviewItem::Unconfirmed("Two years of battery".into());
        view.ad.as_mut().unwrap().items = vec![claim];
        screen.ad_acknowledged.clear();
        cx.notify();
    });
    assert_eq!(leads(cx), "post-ad-items");
    held_says_why_on_its_own_line(cx);
    let at = cx.debug_bounds("post-ad-items").unwrap();
    cx.simulate_click(at.center(), Modifiers::none());
    cx.run_until_parked();
    // Drawn twice: the page scrolls to it on the first.
    leads(cx);
    in_view("ad-review", "after the button", cx);
    videos.update_in(cx, |screen, window, _| {
        assert!(screen.ad_focus.is_focused(window), "Tab goes on from there");
    });
}

/// Under the buttons, as wide as the block, not as the button it is about.
fn held_says_why_on_its_own_line(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    let why = cx.debug_bounds("post-export-held").unwrap();
    let export = cx.debug_bounds("post-export").unwrap();
    let block = cx.debug_bounds("post-now").unwrap();
    assert!(why.top() >= export.bottom(), "{why:?} {export:?}");
    assert!(why.size.width > block.size.width * 0.9, "{why:?} {block:?}");
}

/// What the network must be told and what the post lacks stand with the
/// decision, and the texts come under them.
#[gpui_kit::test]
fn the_texts_come_after_the_next_step_and_the_file_after_them(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    open(&shell, GuidePlace::Stage(Stage::Publish), cx);
    let videos = shell.read_with(cx, |shell, _| shell.videos().clone());
    videos.update_in(cx, |screen, window, cx| {
        let id = screen.project.unwrap();
        screen.bardo.update(cx, |bardo, _| {
            (bardo.set_project_format(id, Some(VideoFormat::Long))).unwrap();
        });
        screen.load(window, cx);
    });
    let ready = ready(folder.path(), &videos, cx);
    show(&videos, &ready.target, Some(&ready.review), cx);
    for style in STYLES {
        cx.update(|_, cx| {
            layout::show(style, style.scenes(), cx);
            layout::set_inspector_over("Close".into(), "Open".into(), Some(true), cx);
        });
        for width in [640., 1260.] {
            cx.simulate_resize(gpui_kit::size(kit::fixed(width), kit::fixed(5000.)));
            cx.run_until_parked();
            let said = format!("{style:?} at {width}");
            let mut last = gpui_kit::px(0.);
            for part in [
                "upload-review",
                "post-head-title",
                "chapters-card",
                "thumbnail-card",
                "stage-video",
            ] {
                let at = cx.debug_bounds(part);
                let at = at.unwrap_or_else(|| panic!("no {part}: {said}"));
                assert!(at.top() > last, "{part} at {at:?}: {said}");
                assert!(at.right() <= kit::fixed(width), "{part} at {at:?}: {said}");
                last = at.top();
            }
            let block = cx.debug_bounds("post-now").unwrap();
            let head = cx.debug_bounds("post-head-title").unwrap();
            assert!(block.bottom() <= head.top(), "{said}");
        }
    }
}

/// Nothing goes with texts that are typed and not saved, nor while another
/// export runs; and one network's export leaves the ticks of the others.
#[gpui_kit::test]
fn one_networks_export_waits_for_what_is_typed(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    open(&shell, GuidePlace::Stage(Stage::Publish), cx);
    let videos = shell.read_with(cx, |shell, _| shell.videos().clone());
    let ready = ready(folder.path(), &videos, cx);
    let other = Network::TikTok;
    let click = |id: &'static str, cx: &mut VisualTestContext| {
        cx.run_until_parked();
        let at = cx.debug_bounds(id).unwrap_or_else(|| panic!("no {id}"));
        cx.simulate_click(at.center(), Modifiers::none());
        cx.run_until_parked();
    };
    let queued = |cx: &mut VisualTestContext| {
        videos.read_with(cx, |screen, cx| {
            let bardo: &Bardo = screen.bardo.read(cx);
            bardo.export_job(screen.project.unwrap()).is_some()
        })
    };
    videos.update_in(cx, |screen, window, cx| {
        screen.toggle_network(other, false, cx);
        screen.use_title("Typed and not saved".to_owned(), window, cx);
    });
    show(&videos, &ready.target, Some(&ready.review), cx);
    assert_eq!(leads(cx), "save-metadata");
    held_says_why_on_its_own_line(cx);
    click("post-export", cx);
    assert!(!queued(cx), "it would send the texts as they were");

    videos.update_in(cx, |screen, window, cx| {
        let saved = ready.target.metadata.as_ref().unwrap().draft().title;
        screen.use_title(saved, window, cx);
        // The file of a render that is running or an export on its way.
        let owner = screen.bardo.read(cx).profile().id;
        let view = screen.export_view.as_mut().unwrap();
        view.export_job = Some(Job::new(owner, JobKind::Export, "{}"));
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("post-export").is_none());
    show(&videos, &ready.target, Some(&ready.review), cx);
    click("post-export", cx);
    assert!(queued(cx));
    videos.read_with(cx, |screen, _| {
        assert!(screen.post_error.is_none());
        assert_eq!(screen.export_choices, [(other, false)]);
    });
}

/// With no link pasted, *Mark as posted* gives the keyboard to the field and
/// says what is missing right under it (#1019).
#[gpui_kit::test]
fn mark_as_posted_with_no_link_leads_to_its_field(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    open(&shell, GuidePlace::Stage(Stage::Publish), cx);
    let videos = shell.read_with(cx, |shell, _| shell.videos().clone());
    let ready = ready(folder.path(), &videos, cx);
    let database = bardo_storage::Database::open(&folder.path().join("bardo.db")).unwrap();
    let export = exported(&ready.target).last.unwrap();
    database.save_export(&export).unwrap();
    for style in STYLES {
        for (width, height) in [(1260., 780.), (640., 600.)] {
            let said = format!("{style:?} at {width}");
            cx.update(|_, cx| layout::show(style, style.scenes(), cx));
            cx.simulate_resize(gpui_kit::size(kit::fixed(width), kit::fixed(height)));
            videos.update_in(cx, |screen, window, cx| {
                screen.reset_post(window, cx);
                window.blur(cx);
                screen.load(window, cx);
                cx.notify();
            });
            cx.run_until_parked();
            videos.update_in(cx, |screen, window, cx| {
                screen.mark_posted(Network::YouTube, false, window, cx);
            });
            for _ in 0..3 {
                cx.update(|window, cx| window.draw(cx).clear(cx));
                cx.run_until_parked();
            }
            let error = cx.debug_bounds("field-error").expect("the error");
            let button = cx.debug_bounds("post-mark").unwrap();
            assert!(error.bottom() <= kit::fixed(height), "{said}: {error:?}");
            assert!(error.top() >= kit::fixed(0.), "{said}: {error:?}");
            assert!(
                error.top() < button.bottom() + kit::fixed(12.),
                "{said}: away from the field, {error:?} {button:?}"
            );
            // What is typed next goes in it, and takes the error away.
            cx.simulate_input("https");
            videos.read_with(cx, |screen, cx| {
                assert_eq!(screen.post_link.read(cx).value(), "https", "{said}");
                assert!(screen.post_error.is_none(), "{said}");
            });
        }
    }
    // Enter in the field is *Mark as posted* and *Save link*, and each way
    // out of the field goes on to *Open post*.
    const POST: &str = "https://www.youtube.com/watch?v=dQw4w9WgXcQ";
    let type_link = |link: &'static str, cx: &mut VisualTestContext| {
        videos.update_in(cx, |screen, window, cx| {
            (screen.post_link).update(cx, |input, cx| input.set_value(link, window, cx));
            assert!(screen.post_link.focus_handle(cx).is_focused(window));
        });
        cx.update(|_, cx| cx.open_url("nothing"));
        cx.simulate_keystrokes("enter");
        settle(cx);
        // A button is pressed as the key comes up: this one was for the
        // field.
        cx.simulate_event(gpui_kit::KeyUpEvent {
            keystroke: gpui_kit::Keystroke::parse("enter").unwrap(),
        });
        assert_eq!(cx.opened_url().as_deref(), Some("nothing"));
    };
    let opens = |what: &str, cx: &mut VisualTestContext| {
        cx.update(|_, cx| cx.open_url("nothing"));
        cx.simulate_keystrokes("enter");
        cx.simulate_event(gpui_kit::KeyUpEvent {
            keystroke: gpui_kit::Keystroke::parse("enter").unwrap(),
        });
        cx.run_until_parked();
        let opened = cx.opened_url();
        assert!(
            opened.as_ref().is_some_and(|url| url.contains("youtu")),
            "{what}: {opened:?}"
        );
    };
    type_link(POST, cx);
    assert!(videos.read_with(cx, |screen, _| !screen.post_editing));
    opens("marked", cx);
    let press = |button: &'static str, cx: &mut VisualTestContext| {
        let at = cx.debug_bounds(button).unwrap();
        cx.simulate_click(at.center(), Modifiers::none());
        settle(cx);
    };
    press("post-change", cx);
    type_link("https://www.youtube.com/watch?v=aqz-KE-bpKQ", cx);
    assert!(videos.read_with(cx, |screen, _| !screen.post_editing));
    opens("changed", cx);
    press("post-change", cx);
    press("post-cancel", cx);
    opens("cancelled", cx);
    // Kept, the post still opens; unlinked, the next link is typed at once
    // (#1021).
    press("post-remove", cx);
    press("post-remove-keep", cx);
    opens("kept", cx);
    press("post-remove", cx);
    press("post-remove-confirm", cx);
    videos.update_in(cx, |screen, window, cx| {
        assert_eq!(screen.post_link.read(cx).value(), "");
        assert!(screen.post_link.focus_handle(cx).is_focused(window));
    });
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }
}

/// The review opens where it was asked for, and nothing is sent before it
/// is confirmed.
#[gpui_kit::test]
fn the_review_opens_under_the_networks_name(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    open(&shell, GuidePlace::Stage(Stage::Publish), cx);
    let videos = shell.read_with(cx, |shell, _| shell.videos().clone());
    let ready = ready(folder.path(), &videos, cx);
    show(&videos, &ready.target, Some(&ready.review), cx);
    cx.run_until_parked();
    let at = cx.debug_bounds("upload-review").unwrap();
    cx.simulate_click(at.center(), Modifiers::none());
    assert_eq!(leads(cx), "upload-confirm");
    videos.update_in(cx, |screen, window, _| {
        assert!(screen.post_focus.is_focused(window), "Tab goes on in it");
    });
    let block = cx.debug_bounds("post-now").unwrap();
    assert!(block.top() < kit::fixed(780.));
    assert!(cx.debug_bounds("upload-review").is_none());
    videos.read_with(cx, |screen, cx| {
        assert!(screen.upload_draft.is_some());
        let bardo = screen.bardo.read(cx);
        assert!(!bardo.jobs().iter().any(|job| job.kind() == JobKind::Upload));
        assert_eq!(bardo.text(Text::UploadOpenReview), "Review upload");
    });
    // In a small window the fields are out of sight of the button that
    // sends: pressed with a time nobody can read, it shows that field.
    cx.simulate_resize(gpui_kit::size(kit::fixed(960.), kit::fixed(420.)));
    videos.update_in(cx, |screen, window, cx| {
        screen.upload_scheduled = true;
        (screen.schedule_time).update(cx, |input, cx| input.set_value("noon", window, cx));
        cx.notify();
    });
    settle(cx);
    videos.update_in(cx, |screen, window, cx| {
        let end = screen.publish_scroll.max_offset().y;
        screen
            .publish_scroll
            .set_offset(gpui_kit::point(gpui_kit::px(0.), -end));
        screen.confirm_upload(window, cx);
        assert!(screen.schedule_problem.is_some() && screen.upload_draft.is_some());
    });
    settle(cx);
    let page = videos.read_with(cx, |screen, _| screen.publish_scroll.bounds());
    let why = cx.debug_bounds("field-answer").expect("what is wrong");
    assert!(why.top() >= page.top() && why.bottom() <= page.bottom());
    // A review longer than the page was confirmed at its end, and closed:
    // the post shows itself, with how it goes.
    videos.update(cx, |screen, cx| {
        let end = screen.publish_scroll.max_offset().y;
        screen
            .publish_scroll
            .set_offset(gpui_kit::point(gpui_kit::px(0.), -end));
        screen.upload_draft = None;
        screen.led_to.post.set(true);
        cx.notify();
    });
    settle(cx);
    let (page, block) = (
        videos.read_with(cx, |screen, _| screen.publish_scroll.bounds()),
        cx.debug_bounds("post-now").unwrap(),
    );
    assert!(block.top() >= page.top() && block.top() < page.bottom());
}

/// One Bardo posts at its time takes another, before *Stop*, and the change
/// opens where it was asked for (#879).
#[gpui_kit::test]
fn a_post_that_waits_in_bardo_takes_another_time(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let due = SystemTime::now() + Duration::from_secs(48 * 60 * 60);
    let mut job = None;
    let bardo = crate::headless::showcase_changed(folder.path(), |bardo, db| {
        let queued = Job::scheduled(bardo.profile().id, JobKind::Upload, "{}", due);
        job = Some(queued.id());
        db.save(&queued).unwrap();
    });
    let (shell, cx) = crate::attention_tests::shell_over(bardo, cx);
    open(&shell, GuidePlace::Stage(Stage::Publish), cx);
    let videos = shell.read_with(cx, |shell, _| shell.videos().clone());
    let ready = ready(folder.path(), &videos, cx);
    let mut target = posted(&ready.target);
    target.network = Network::X;
    let post = target.posted.as_mut().unwrap();
    post.publication.network = Network::X;
    post.publication.link = None;
    post.publication.kind = PublicationKind::Uploaded(Upload {
        publish_at: Some(due),
        ..Upload::queued(Visibility::Public, job.unwrap())
    });
    // Sent ahead of its time, it says when it goes while X processes it.
    for (state, at) in [
        (UploadState::Processing, Some(due)),
        (UploadState::Stopped, None),
    ] {
        assert_eq!(crate::metrics::goes_at(&post.publication, &state), at);
    }
    let mut review = ready.review.clone();
    review.network = Network::X;
    review.replaces = Some(post.publication.clone());
    show(&videos, &target, Some(&review), cx);
    for style in STYLES {
        cx.update(|_, cx| layout::show(style, style.scenes(), cx));
        let said = format!("{style:?}");
        assert_eq!(leads(cx), "schedule-change", "{said}");
        in_view("schedule-change", &said, cx);
        let change = cx.debug_bounds("schedule-change").unwrap();
        let stop = cx.debug_bounds("upload-stop").expect("Stop beside it");
        assert!(change.right() <= stop.left(), "{said}");
    }
    let at = cx.debug_bounds("schedule-change").unwrap();
    // The second press of a double click lands on the form just opened, and
    // leaves the keyboard on its date.
    for click_count in [1, 2] {
        kit::player::tests::tap(at.center(), click_count, cx);
        cx.run_until_parked();
    }
    assert!(cx.debug_bounds("schedule-change").is_none());
    let stop = cx.debug_bounds("upload-stop");
    assert!(stop.is_none(), "a second click would stop the post");
    videos.update_in(cx, |screen, window, cx| {
        assert!(screen.schedule_edit.is_some());
        let date = screen.schedule_date.read(cx);
        assert!(gpui_kit::Focusable::focus_handle(date, cx).is_focused(window));
        screen.schedule_edit = None;
        cx.notify();
    });
    // Without its account it would fail at its time.
    review.connection = ConnectionState::NotConnected;
    show(&videos, &target, Some(&review), cx);
    assert_eq!(leads(cx), "post-connect");
    assert!(cx.debug_bounds("schedule-change").is_some());
}
