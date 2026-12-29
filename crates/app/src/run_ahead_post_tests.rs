//! Runs ahead that post the video (#510), over in-memory fakes of the
//! networks.

use std::sync::atomic::Ordering;

use bardo_domain::{
    ConnectedIdentity, ConnectionSecrets, ConnectionStatus, NetworkConnection,
    NetworkConnectionRepository, POSTING_STATEMENT, ProjectFiles, PublishingLimit, SecretText,
    TokenGrant, TokenSet, UploadErrorKind, Visibility,
};
use bardo_media::ffmpeg::{AudioStream, MediaInfo, VideoStream};

use super::publish_tests::to_publish;
use super::tests::{check, halt, halted_at, priced, state, to_the_end, wait_until};
use super::*;
use crate::WayOut;
use crate::export::tests::{Setup, for_every_network, rendered_with};
use crate::posting::PostBlock;
use crate::render::tests::render_all;
use crate::uploads::testing::Attempt;

const HOUR: Duration = Duration::from_secs(60 * 60);
const EVERYWHERE: [Network; 3] = [Network::YouTube, Network::InstagramReels, Network::TikTok];

fn connect_as(s: &Setup, network: Network, name: &str) {
    let account = s
        .app
        .network_accounts
        .list(s.project.channel.unwrap())
        .unwrap()
        .into_iter()
        .find(|account| account.network == network)
        .unwrap();
    let owner = s.app.profile().id;
    let tokens = TokenSet::granted(
        &TokenGrant {
            access_token: SecretText::new("access"),
            refresh_token: Some(SecretText::new("refresh")),
            expires_in: 24 * HOUR,
            scopes: Vec::new(),
        },
        SystemTime::now(),
    );
    (s.h.connection_secrets)
        .set_tokens(owner, account.id, &tokens)
        .unwrap();
    NetworkConnectionRepository::save(
        &*s.h.db,
        &NetworkConnection {
            account: account.id,
            owner,
            status: ConnectionStatus::Connected,
            identity: ConnectedIdentity {
                id: format!("id-{name}"),
                name: name.into(),
            },
            scopes: Vec::new(),
            expires_at: tokens.expires_at(),
            connected_at: SystemTime::now(),
            refreshed_at: None,
        },
    )
    .unwrap();
}

/// The files of the video's renders, as each network takes them.
fn write_files(s: &Setup) {
    for render in s.app.renders.renders(s.project.id).unwrap() {
        let boxed = |kind: &[u8; 4], body: &[u8]| {
            let mut bytes = ((body.len() + 8) as u32).to_be_bytes().to_vec();
            bytes.extend_from_slice(kind);
            bytes.extend_from_slice(body);
            bytes
        };
        let file = [
            boxed(b"ftyp", b"isom\0\0\x02\0isomavc1"),
            boxed(b"moov", b"index"),
            boxed(b"mdat", render.file.as_bytes()),
        ]
        .concat();
        s.h.files.write(s.project.id, &render.file, &file).unwrap();
        s.h.media.probes.lock().unwrap().insert(
            String::from_utf8_lossy(&file).into_owned(),
            MediaInfo {
                duration: Duration::from_secs(30),
                video: Some(VideoStream {
                    codec: "h264".into(),
                    width: 1080,
                    height: 1920,
                    frame_rate: (30, 1),
                }),
                audio: Some(AudioStream {
                    codec: "aac".into(),
                    sample_rate: 48_000,
                    channels: 2,
                }),
            },
        );
    }
}

/// A rendered video whose channel is connected on the three networks a run
/// ahead posts to and has an account on `more`.
fn ready_with(more: &[Network]) -> Setup {
    let mut networks = vec![Network::InstagramReels];
    networks.extend_from_slice(more);
    let s = rendered_with(&networks);
    priced(&s.app);
    write_files(&s);
    for network in EVERYWHERE {
        connect_as(&s, network, &format!("@{}", network.code()));
    }
    s.h.answer(for_every_network());
    s
}

fn ready() -> Setup {
    ready_with(&[])
}

fn to_post(networks: &[Network]) -> RunOrder {
    posting(networks, PostSettings::default())
}

fn posting(networks: &[Network], settings: PostSettings) -> RunOrder {
    let order = to_publish();
    RunOrder {
        choices: RunAheadChoices {
            posting: settings,
            ..order.choices
        },
        post_to: networks.to_vec(),
        posting_accepted: Some(POSTING_STATEMENT),
        ..order
    }
}

/// How often each network was sent the file.
fn sent(s: &Setup) -> [usize; 3] {
    [&s.h.uploader, &s.h.reels, &s.h.tiktok].map(|network| network.videos.lock().unwrap().len())
}

fn posts(s: &Setup) -> Vec<Network> {
    s.app
        .publications
        .publications(s.project.id)
        .unwrap()
        .iter()
        .map(|publication| publication.network())
        .collect()
}

fn left_out(s: &Setup) -> Vec<String> {
    let run = s.app.runs_ahead.latest_run(s.project.id).unwrap().unwrap();
    s.app.run_posts_left_out(&run)
}

fn reached(s: &Setup) -> String {
    let run = s.app.runs_ahead.latest_run(s.project.id).unwrap().unwrap();
    s.app.run_reached_hint(&run)
}

/// Takes the run ahead on until its uploads are about to start.
fn until_checked(s: &Setup) -> RunCheck {
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    loop {
        s.app.advance_runs_ahead();
        match s.app.take_run_check() {
            Some(check) if matches!(check.checks, RunChecks::Posts(_)) => return check,
            Some(check) => {
                s.app.run_checked(check.video, check.checks.run());
            }
            None => {}
        }
        assert_eq!(state(&s.app, s.project.id), RunState::Going);
        assert!(std::time::Instant::now() < deadline, "never about to post");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn go_on(s: &Setup, check: RunCheck) -> RunState {
    s.app.run_checked(check.video, check.checks.run());
    to_the_end(&s.app, s.project.id)
}

#[test]
fn nothing_is_posted_without_an_account_ticked_and_the_posting_tick() {
    let s = ready();
    let (app, video) = (&s.app, s.project.id);
    for accepted in [None, Some(POSTING_STATEMENT + 1)] {
        assert!(matches!(
            app.start_run_ahead(
                video,
                &RunOrder {
                    posting_accepted: accepted,
                    ..to_post(&EVERYWHERE)
                }
            ),
            Err(RunAheadError::PostingNotAccepted)
        ));
    }
    assert_eq!(app.run_ahead(video).unwrap(), None);

    // The tick alone posts nowhere, whatever the settings are.
    app.start_run_ahead(video, &to_post(&[])).unwrap();
    assert_eq!(to_the_end(app, video), RunState::Reached);
    assert_eq!(sent(&s), [0; 3]);
    assert!(posts(&s).is_empty());
    assert_eq!(
        reached(&s),
        "The files are exported. Nothing was posted: that is up to you."
    );
}

#[test]
fn a_run_ahead_to_another_stage_posts_nothing() {
    let s = ready();
    let order = RunOrder {
        choices: RunAheadChoices::default(),
        ..to_post(&EVERYWHERE)
    };
    // Rendered already: only Publish is left, and the order is refused.
    assert!(s.app.start_run_ahead(s.project.id, &order).is_err());
    assert_eq!(sent(&s), [0; 3]);
}

#[test]
fn the_ticked_accounts_get_the_video_with_the_settings_of_the_form() {
    let s = ready_with(&[Network::X]);
    let (app, video) = (&s.app, s.project.id);
    let form = app.run_ahead_form(video).unwrap();
    let rows: Vec<_> = form
        .post_rows
        .iter()
        .map(|row| (row.network, row.name(), row.block))
        .collect();
    assert_eq!(
        rows,
        [
            (Network::YouTube, "@youtube", None),
            (Network::InstagramReels, "@instagram_reels", None),
            (Network::TikTok, "@tiktok", None),
        ]
    );
    assert_eq!(form.by_hand, [Network::X]);
    // X asks to be shown each post: it cannot be ticked.
    assert!(matches!(
        app.start_run_ahead(video, &to_post(&[Network::X])),
        Err(RunAheadError::PostingAccount)
    ));

    let mut settings = PostSettings::default();
    settings.youtube.visibility = Some(Visibility::Unlisted);
    settings.youtube.made_for_kids = true;
    settings.reel.feed = false;
    settings.reel.cover = Duration::from_secs(2);
    let synthetic = {
        let order = posting(&EVERYWHERE, settings);
        app.start_run_ahead(video, &order).unwrap();
        assert_eq!(to_the_end(app, video), RunState::Reached);
        app.upload_review(video, Network::YouTube)
            .unwrap()
            .synthetic
    };
    assert_eq!(sent(&s), [1; 3]);
    let youtube = s.h.uploader.videos.lock().unwrap()[0].clone();
    assert_eq!(youtube.visibility, Visibility::Unlisted);
    assert!(youtube.made_for_kids);
    assert_eq!(youtube.synthetic, synthetic);
    assert_eq!(youtube.title, "The probe nobody found");
    let reel = s.h.reels.videos.lock().unwrap()[0].clone();
    assert!(!reel.share_to_feed);
    // The render came out shorter than the frame chosen, or holds it.
    assert!(reel.cover <= Duration::from_secs(2));
    assert_eq!(s.h.x.videos.lock().unwrap().len(), 0);

    // One step for each account, all of them of this run ahead.
    let run = app.run_ahead(video).unwrap().unwrap().run;
    let steps: Vec<_> = app
        .runs_ahead
        .run_steps(run.id)
        .unwrap()
        .into_iter()
        .filter(|step| step.kind == RunStepKind::Post)
        .collect();
    assert_eq!(steps.len(), 3);
    for step in &steps {
        let jobs = app.jobs();
        let job = jobs.iter().find(|job| Some(job.id()) == step.job).unwrap();
        // What a step nobody noted would read as, after Bardo closed.
        assert_eq!(post::things_of(job), step.things);
        assert_eq!(job.run_ahead(), Some(run.id));
    }
    assert_eq!(
        reached(&s),
        "Posted on YouTube (Unlisted), Instagram Reels. The draft is in your TikTok inbox: open the \
         notification in the TikTok app to finish and post it. Yours to post: X."
    );
    assert!(left_out(&s).is_empty());
    assert!(!app.run_fell_short(&app.run_ahead(video).unwrap().unwrap().run));

    // Each post is unseen, with its link, until it is marked seen.
    let list = app.unseen_list(video).unwrap();
    let unseen: Vec<_> = list
        .items
        .iter()
        .filter(|item| item.thing.kind == UnseenKind::Post)
        .collect();
    assert_eq!(unseen.len(), 3);
    assert_eq!(unseen[0].label, "Post on YouTube: Uploaded (Unlisted)");
    assert!(unseen[0].link.as_ref().unwrap().contains("youtube.com"));
    let things: Vec<_> = unseen.iter().map(|item| item.thing).collect();
    app.mark_seen(video, &things).unwrap();
    assert!(
        (app.unseen_list(video).unwrap().items.iter())
            .all(|item| item.thing.kind != UnseenKind::Post)
    );
}

#[test]
fn a_block_leaves_out_only_its_account() {
    let s = ready();
    let (app, video) = (&s.app, s.project.id);
    app.start_run_ahead(video, &to_post(&EVERYWHERE)).unwrap();
    let check = until_checked(&s);
    // The channel the user agreed to is not the one connected now, and
    // Instagram's limit is used up.
    connect_as(&s, Network::YouTube, "@someone-else");
    s.h.reels.limit(Ok(PublishingLimit {
        used: 100,
        total: 100,
        window: 24 * HOUR,
    }));
    assert_eq!(go_on(&s, check), RunState::Reached);
    assert_eq!(sent(&s), [0, 0, 1]);
    assert_eq!(posts(&s), [Network::TikTok]);
    assert_eq!(
        left_out(&s),
        [
            "Not posted to Instagram Reels. The account already has as many posts around that \
             time as Instagram allows in 24 hours.",
            "Not posted to YouTube. Another channel is connected now than the one you agreed to.",
        ]
        .into_iter()
        .rev()
        .collect::<Vec<_>>()
    );
}

#[test]
fn with_every_account_blocked_it_halts_and_goes_on_once_fixed() {
    let s = ready();
    let (app, video) = (&s.app, s.project.id);
    app.jobs.pause(true);
    app.start_run_ahead(video, &to_post(&[Network::YouTube]))
        .unwrap();
    let account = app.run_ahead_form(video).unwrap().post_rows[0].account;
    // Exporting and writing go on; the account is signed out meanwhile.
    NetworkConnectionRepository::delete(&*s.h.db, account).unwrap();
    app.jobs.pause(false);
    let halted = halt(to_the_end(app, video));
    assert_eq!(halted.at, Some(RunStepKind::Post));
    assert!(matches!(halted.reason, HaltReason::PostHeld { .. }));
    assert_eq!(
        app.run_ways_out(&app.run_ahead(video).unwrap().unwrap()),
        [WayOut::Accounts],
        "the account is signed out"
    );
    assert_eq!(
        app.run_halt_reason(&halted),
        "no account you ticked can take the post"
    );
    assert_eq!(
        left_out(&s),
        ["Not posted to YouTube. Connect this account in Accounts to upload from here."]
    );
    assert_eq!(sent(&s), [0; 3]);

    connect_as(&s, Network::YouTube, "@youtube");
    app.continue_run_ahead(video).unwrap();
    assert_eq!(to_the_end(app, video), RunState::Reached);
    assert_eq!(sent(&s), [1, 0, 0]);
    assert!(left_out(&s).is_empty());
}

#[test]
fn a_video_that_failed_there_is_not_sent_again() {
    let s = ready();
    let (app, video) = (&s.app, s.project.id);
    s.h.uploader
        .will(Attempt::FailAfter(1, UploadErrorKind::UploadLimit));
    app.start_run_ahead(video, &to_post(&[Network::YouTube, Network::TikTok]))
        .unwrap();
    assert_eq!(
        to_the_end(app, video),
        halted_at(HaltReason::JobFailed, RunStepKind::Post)
    );
    let view = app.run_ahead(video).unwrap().unwrap();
    let RunState::Halted(halted) = &view.run.state else {
        panic!("not halted");
    };
    assert_eq!(
        app.run_halt_detail(halted, view.job.as_deref()),
        "The channel reached YouTube's upload limit for now. Retry later. Bardo does not send \
         the video there again by itself. See it on the Publish stage; Continue only ends this \
         run ahead."
    );
    assert_eq!(
        app.run_halt_title(halted, view.job.as_deref()),
        "the upload to YouTube failed"
    );
    // The other one's upload goes on.
    wait_until("the draft is in the inbox", || {
        app.jobs().iter().all(|job| !job.state().is_active())
    });
    // Whoever returns to the halt reads that the draft went.
    assert!(
        app.run_posts_at_halt(&view.run, view.job.as_deref())
            .unwrap()
            .starts_with("The draft is in your TikTok inbox")
    );
    app.continue_run_ahead(video).unwrap();
    assert_eq!(to_the_end(app, video), RunState::Reached);
    assert_eq!(sent(&s), [1, 0, 1]);
    assert!(reached(&s).contains("The upload to YouTube failed: see it on the Publish stage."));
    assert!(app.run_fell_short(&app.run_ahead(video).unwrap().unwrap().run));
    // A post of the video that failed keeps its account from the form.
    let row = &app.run_ahead_form(video).unwrap().post_rows[0];
    assert_eq!(row.block, Some(PostBlock::Posted));
}

#[test]
fn a_run_ahead_whose_only_post_failed_leaves_it_to_the_user() {
    let s = ready();
    let (app, video) = (&s.app, s.project.id);
    s.h.uploader
        .will(Attempt::FailAfter(1, UploadErrorKind::UploadLimit));
    app.start_run_ahead(video, &to_post(&[Network::YouTube]))
        .unwrap();
    assert_eq!(
        to_the_end(app, video),
        halted_at(HaltReason::JobFailed, RunStepKind::Post)
    );
    app.continue_run_ahead(video).unwrap();
    assert_eq!(
        to_the_end(app, video),
        halted_at(
            HaltReason::Yours {
                step: StepKind::Post
            },
            RunStepKind::Post
        )
    );
    assert_eq!(sent(&s), [1, 0, 0]);
}

#[test]
fn scheduled_posts_end_the_run_ahead_and_wait_for_their_time() {
    let s = ready();
    let (app, video) = (&s.app, s.project.id);
    let at = whole_millis(SystemTime::now() + 48 * HOUR);
    let mut settings = PostSettings::default();
    settings.youtube.at = Some(at);
    settings.reel.at = Some(at);
    app.start_run_ahead(
        video,
        &posting(&[Network::YouTube, Network::InstagramReels], settings),
    )
    .unwrap();
    assert_eq!(to_the_end(app, video), RunState::Reached);
    assert_eq!(sent(&s), [1, 0, 0]);
    assert_eq!(s.h.uploader.videos.lock().unwrap()[0].publish_at, Some(at));
    for publication in app.publications.publications(video).unwrap() {
        assert!(matches!(
            app.upload_state(&publication),
            Some(UploadState::Scheduled(when) | UploadState::Due(when)) if when == at
        ));
    }
    let when = app.short_time_text(at);
    assert_eq!(
        reached(&s),
        format!(
            "Scheduled: YouTube ({when}), Instagram Reels ({when}). Keep Bardo open then: it \
             posts to Instagram Reels itself. Yours to post: TikTok."
        )
    );
    let list = app.unseen_list(video).unwrap();
    assert!(
        (list.items.iter())
            .any(|item| item.label == format!("Post on YouTube: Scheduled ({when})"))
    );

    // The next form keeps that they wait for a time, never an old one.
    let next = app.run_ahead_form(video).unwrap();
    assert_eq!(next.choices.posting.youtube.visibility, None);
    let again = next.choices.posting.youtube.at.unwrap();
    assert!(again > SystemTime::now() && again != at);
}

#[test]
fn a_time_that_passed_is_refused_at_the_start_and_left_out_at_the_end() {
    let s = ready();
    let (app, video) = (&s.app, s.project.id);
    let mut settings = PostSettings::default();
    settings.youtube.at = Some(SystemTime::now() - HOUR);
    assert!(matches!(
        app.start_run_ahead(video, &posting(&[Network::YouTube], settings)),
        Err(RunAheadError::PostingTime(ScheduleProblem::Past))
    ));
    // A time of an account nobody ticked keeps nothing from starting.
    app.start_run_ahead(
        video,
        &posting(&[Network::TikTok, Network::InstagramReels], settings),
    )
    .unwrap();
    until_checked(&s);
    app.stop_run_ahead(video).unwrap();
    let mut run = app.runs_ahead.latest_run(video).unwrap().unwrap();
    // The video took longer than the user thought.
    run.choices.posting.reel.at = Some(SystemTime::now() - HOUR);
    let accounts = [bardo_domain::AccountToPost {
        network: Network::InstagramReels,
        account: run.posting.as_ref().unwrap().accounts[0].account,
    }];
    let mut take = |found| {
        app.take_posts(&mut run, &s.project, &accounts, found)
            .unwrap()
    };
    // The files are still to be read: it asks for the check first.
    assert!(matches!(take(None), Taken::Later));
    app.run_checked(video, RunFound::Posts(Default::default()));
    assert!(matches!(take(None), Taken::Later));
    let check = app.take_run_check().expect("a check");
    take(Some(check.checks.run()));
    assert_eq!(run.posting.unwrap().left_out[0].why, "past");
    assert_eq!(sent(&s), [0; 3]);
}

#[test]
fn stopping_takes_back_a_post_that_waits_and_continuing_makes_it_once() {
    let s = ready();
    let (app, video) = (&s.app, s.project.id);
    let mut settings = PostSettings::default();
    settings.reel.at = Some(SystemTime::now() + 48 * HOUR);
    s.h.uploader.will(Attempt::HoldAfter(0));
    app.start_run_ahead(
        video,
        &posting(&[Network::YouTube, Network::InstagramReels], settings),
    )
    .unwrap();
    let check = until_checked(&s);
    app.run_checked(check.video, check.checks.run());
    wait_until("the upload is on its way", || {
        s.h.uploader.holding.load(Ordering::SeqCst)
    });
    assert_eq!(posts(&s), [Network::YouTube, Network::InstagramReels]);
    app.stop_run_ahead(video).unwrap();
    assert_eq!(posts(&s), [Network::YouTube], "the Reel never started");
    let going = app
        .jobs()
        .into_iter()
        .find(|job| job.kind() == JobKind::Upload && job.state().is_active())
        .unwrap();
    app.cancel_job(going.id()).unwrap();
    wait_until("it stopped", || {
        !s.h.uploader.holding.load(Ordering::SeqCst)
    });

    app.continue_run_ahead(video).unwrap();
    assert_eq!(to_the_end(app, video), RunState::Reached);
    assert_eq!(posts(&s), [Network::YouTube, Network::InstagramReels]);
    // The one stopped halfway is the user's to take on.
    assert_eq!(sent(&s), [1, 0, 0]);
}

#[test]
fn an_exported_video_is_run_ahead_only_to_post_it() {
    let s = ready();
    let (app, video) = (&s.app, s.project.id);
    app.start_run_ahead(video, &to_post(&[])).unwrap();
    assert_eq!(to_the_end(app, video), RunState::Reached);
    assert!(app.run_ahead_offered(video));
    let form = app.run_ahead_form(video).unwrap();
    assert_eq!(form.refusal, None);
    assert!(form.only_posting);
    assert_eq!(form.last_stages, [Stage::Publish]);
    assert!(matches!(
        app.start_run_ahead(video, &to_post(&[])),
        Err(RunAheadError::NoAccountTicked)
    ));
    let said = app.run_ahead_estimate(video, &form.choices, "").unwrap();
    assert!(said.free);
    assert_eq!(said.halt, None);
    app.start_run_ahead(video, &to_post(&[Network::TikTok]))
        .unwrap();
    assert_eq!(to_the_end(app, video), RunState::Reached);
    assert_eq!(sent(&s), [0, 0, 1]);
    // A draft is no post yet: the other accounts can still have theirs.
    assert!(app.run_ahead_offered(video));
    let blocks: Vec<_> = (app.run_ahead_form(video).unwrap().post_rows.iter())
        .map(|row| row.block)
        .collect();
    assert_eq!(blocks, [None, None, Some(PostBlock::Posted)]);
}

#[test]
fn a_file_the_network_refuses_is_named_before_anything_is_sent() {
    let s = ready();
    let (app, video) = (&s.app, s.project.id);
    app.start_run_ahead(video, &to_post(&[Network::InstagramReels]))
        .unwrap();
    for info in s.h.media.probes.lock().unwrap().values_mut() {
        info.video.as_mut().unwrap().codec = "vp9".into();
    }
    let halted = halt(to_the_end(app, video));
    assert!(matches!(halted.reason, HaltReason::PostHeld { .. }));
    assert!(left_out(&s)[0].contains("the Publish stage lists them"));
    assert_eq!(sent(&s), [0; 3]);
}

#[test]
fn the_statement_names_every_account_its_visibility_and_its_time() {
    let s = ready();
    let app = &s.app;
    let form = app.run_ahead_form(s.project.id).unwrap();
    let mut settings = PostSettings::default();
    let says = app.posting_statement(&form, &EVERYWHERE, &settings);
    assert_eq!(says.len(), 7);
    assert_eq!(
        says[1],
        "YouTube, @youtube: visibility Public, once YouTube has processed it. You answer \
         that it is not made for kids."
    );
    assert!(says[2].starts_with("Instagram Reels, @instagram_reels: published for everyone"));
    assert!(says[3].starts_with("TikTok, @tiktok: a draft in the inbox."));
    assert!(says[4].starts_with("What a network already has can only be removed there"));
    assert_eq!(
        app.posting_summary(&form, &EVERYWHERE, &settings),
        "Posts to YouTube (Public), Instagram Reels. Sends a draft to TikTok."
    );
    assert_eq!(app.posting_accept(&EVERYWHERE), Text::RunPostingAccept);
    let at = SystemTime::now() + 48 * HOUR;
    settings.youtube.at = Some(at);
    settings.youtube.made_for_kids = true;
    let says = app.posting_statement(&form, &[Network::YouTube], &settings);
    assert!(says[1].contains(&app.short_time_text(at)));
    assert!(says[1].ends_with("You answer that it is made for kids."));
    assert_eq!(says.len(), 5);
    // A draft goes without its texts, so nothing is said of them.
    let says = app.posting_statement(&form, &[Network::TikTok], &settings);
    assert_eq!(says.len(), 4);
    assert_eq!(
        app.posting_accept(&[Network::TikTok]),
        Text::RunPostingAcceptDraft
    );
}

#[test]
fn a_halt_that_going_on_cannot_mend_offers_no_continue() {
    let left = |why: &str| bardo_domain::PostLeftOut {
        network: Network::YouTube,
        why: why.into(),
    };
    let held = |left_out| RunHalt::at(HaltReason::PostHeld { left_out }, RunStepKind::Post);
    // The time stays the one chosen at the start.
    let over = held(vec![left("past"), left("posted")]);
    assert!(!over.can_continue());
    assert!(held(vec![left("past"), left("not_connected")]).can_continue());
    let s = ready();
    assert!(
        s.app
            .run_halt_advice(&over)
            .contains("run ahead again with a new time")
    );
}

#[test]
fn a_video_rendered_again_halfway_is_posted_as_it_is_now() {
    let s = ready();
    let (app, video) = (&s.app, s.project.id);
    app.start_run_ahead(video, &to_post(&[Network::TikTok]))
        .unwrap();
    let old = until_checked(&s);
    render_all(app, video);
    write_files(&s);
    // The check was of the file before: the new one is read first.
    app.run_checked(old.video, old.checks.run());
    check(app);
    assert_eq!(to_the_end(app, video), RunState::Reached);
    assert_eq!(sent(&s), [0, 0, 1]);
}
