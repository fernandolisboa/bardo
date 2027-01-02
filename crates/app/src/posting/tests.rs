//! A batch from its calendar to the networks: what each does with its
//! limit, that a blocked post leaves the others alone, and that nothing goes
//! before the user confirms.

use bardo_domain::{
    ConnectedIdentity, ConnectionSecrets, ConnectionStatus, Job, JobKind, JobState, MakingGoal,
    NetworkConnection, NetworkConnectionRepository, ProjectFiles, Provider, PublicationRepository,
    SecretText, TIKTOK_DRAFT_WINDOW, TokenGrant, TokenSet, UploadErrorKind, VideoState,
    parse_rfc3339, prepare_at,
};
use bardo_media::ffmpeg::{AudioStream, MediaInfo, VideoStream};

use super::*;
use crate::UploadState;
use crate::highlight_batches::tests::channel_with;
use crate::highlight_videos::tests::{Setup, in_a_channel, loose};
use crate::source_videos::tests::secs;
use crate::testing::arriving::wait_until;
use crate::uploads::testing::{Attempt, FakeUploader};

const DAY: Duration = Duration::from_secs(24 * 60 * 60);
const HOUR: Duration = Duration::from_secs(60 * 60);

fn mp4(tail: &str) -> Vec<u8> {
    let boxed = |kind: &[u8; 4], body: &[u8]| {
        let mut bytes = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        bytes.extend_from_slice(kind);
        bytes.extend_from_slice(body);
        bytes
    };
    [
        boxed(b"ftyp", b"isom\0\0\x02\0isomavc1"),
        boxed(b"moov", b"index"),
        boxed(b"mdat", tail.as_bytes()),
    ]
    .concat()
}

impl Setup {
    fn account(&self, network: Network) -> NetworkAccount {
        let channel = self.app.channels().unwrap()[0].id;
        self.app
            .network_accounts
            .list(channel)
            .unwrap()
            .into_iter()
            .find(|account| account.network == network)
            .unwrap()
    }

    fn connect(&self, network: Network) {
        let account = self.account(network);
        let owner = self.app.profile().id;
        let tokens = TokenSet::granted(
            &TokenGrant {
                access_token: SecretText::new("access"),
                refresh_token: Some(SecretText::new("refresh")),
                expires_in: 60 * DAY,
                scopes: Vec::new(),
            },
            SystemTime::now(),
        );
        self.h
            .connection_secrets
            .set_tokens(owner, account.id, &tokens)
            .unwrap();
        NetworkConnectionRepository::save(
            &*self.h.db,
            &NetworkConnection {
                account: account.id,
                owner,
                status: ConnectionStatus::Connected,
                identity: ConnectedIdentity {
                    id: format!("id-{}", network.code()),
                    name: "@archives".into(),
                },
                scopes: Vec::new(),
                expires_at: tokens.expires_at(),
                connected_at: SystemTime::now(),
                refreshed_at: None,
            },
        )
        .unwrap();
    }

    /// `count` highlights made into finished videos with their posts, and
    /// files the networks take.
    fn finished(&self, count: u64) {
        self.keep(count);
        for _ in 0..count {
            self.answer_posts();
        }
        self.start(MakingGoal::Posts);
        self.run();
        for made in self.made() {
            for target in self.app.export_view(made.project).unwrap().targets {
                let Some(render) = target.render else {
                    continue;
                };
                let file = mp4(&render.file);
                self.h
                    .files
                    .write(made.project, &render.file, &file)
                    .unwrap();
                self.h.media.probes.lock().unwrap().insert(
                    String::from_utf8_lossy(&file).into_owned(),
                    MediaInfo {
                        duration: secs(30),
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
    }

    fn offer(&self) -> PostingOffer {
        self.app.posting_offer(self.source).unwrap().unwrap()
    }

    fn draft(&self) -> PostingDraft {
        self.app.posting_draft(self.offer())
    }

    /// The review of `draft`, as the window reads it.
    fn reviewed(&self, draft: &PostingDraft) -> PostingReview {
        let posts = planned_posts(&self.app.planned_highlights(draft).unwrap());
        let found = self.app.posting_checks(&posts).run();
        self.app.posting_checked(&found);
        let posts = self.app.review_posts(posts);
        self.app.posting_review(posts, &found).unwrap()
    }

    fn confirm(&self, review: &PostingReview) -> Vec<Result<JobId, UploadReviewError>> {
        review
            .posts
            .iter()
            .map(|post| self.app.start_post(post, PostingChoices::default()))
            .collect()
    }

    fn uploads(&self) -> Vec<Job> {
        self.app
            .jobs()
            .into_iter()
            .filter(|job| job.kind() == JobKind::Upload)
            .collect()
    }

    fn state_of(&self, project: VideoProjectId, network: Network) -> Option<UploadState> {
        let posts = self.app.publications.publications(project).unwrap();
        let post = posts.iter().find(|post| post.network() == network)?;
        self.app.upload_state(post)
    }

    /// The render of `project` for `network` has a file nobody can read.
    fn spoil(&self, project: VideoProjectId, network: Network) {
        let view = self.app.export_view(project).unwrap();
        let target = view.targets.into_iter().find(|t| t.network == network);
        let file = target.unwrap().render.unwrap().file;
        self.h.files.write(project, &file, b"not a video").unwrap();
    }
}

/// A channel with `networks`, all connected, and `count` finished videos.
fn ready(networks: &[Network], count: u64) -> Setup {
    let mut s = channel_with(networks);
    s.app.accept_privacy_policy().unwrap();
    for network in networks {
        s.connect(*network);
    }
    s.finished(count);
    s
}

fn limit(used: u32, total: u32) -> PublishingLimit {
    PublishingLimit {
        used,
        total,
        window: DAY,
    }
}

// The draft, without a network.

fn video(start: u64, score: Option<u8>, open: &[Network]) -> PostingVideo {
    PostingVideo {
        project: VideoProjectId::new(),
        title: format!("at {start}"),
        score,
        start: secs(start),
        to_watch: false,
        open: open.to_vec(),
    }
}

fn draft_of(networks: &[Network], videos: Vec<PostingVideo>) -> PostingDraft {
    PostingDraft::new(
        PostingOffer {
            accounts: networks
                .iter()
                .map(|network| PostingAccount {
                    network: *network,
                    handle: "archives".into(),
                    block: None,
                })
                .collect(),
            videos,
            ..PostingOffer::default()
        },
        "05/10/2026".into(),
        vec!["9:00".into(), "13:00".into(), "18:00".into()],
    )
}

fn laid(draft: &PostingDraft) -> Vec<(String, SystemTime)> {
    draft
        .highlights(
            DateOrder::DayFirst,
            &Zone::utc(),
            parse_rfc3339("2026-10-04T12:00:00Z").unwrap(),
        )
        .unwrap()
        .into_iter()
        .map(|highlight| (highlight.title, highlight.at))
        .collect()
}

fn at(text: &str) -> SystemTime {
    parse_rfc3339(text).unwrap()
}

#[test]
fn the_best_go_first_or_as_they_come_in_the_source() {
    let youtube = [Network::YouTube];
    let mut draft = draft_of(
        &youtube,
        vec![
            video(10, None, &youtube),
            video(300, Some(70), &youtube),
            video(200, Some(90), &youtube),
            video(100, Some(70), &youtube),
        ],
    );
    let titles = |draft: &PostingDraft| {
        laid(draft)
            .into_iter()
            .map(|(title, _)| title)
            .collect::<Vec<_>>()
    };
    assert_eq!(titles(&draft), ["at 200", "at 100", "at 300", "at 10"]);
    draft.order = PostingOrder::Source;
    assert_eq!(titles(&draft), ["at 10", "at 100", "at 200", "at 300"]);
}

#[test]
fn a_change_by_hand_stays_and_what_is_taken_out_closes_the_gap() {
    let youtube = [Network::YouTube];
    let videos: Vec<_> = (0..4).map(|n| video(n, None, &youtube)).collect();
    let ids: Vec<_> = videos.iter().map(|video| video.project).collect();
    let mut draft = draft_of(&youtube, videos);
    draft.set_time(ids[1], at("2026-10-09T08:00:00Z"));
    assert_eq!(
        laid(&draft),
        [
            ("at 0".into(), at("2026-10-05T09:00:00Z")),
            ("at 2".into(), at("2026-10-05T18:00:00Z")),
            ("at 3".into(), at("2026-10-06T09:00:00Z")),
            ("at 1".into(), at("2026-10-09T08:00:00Z")),
        ],
        "the others keep their times"
    );
    draft.remove(ids[0]);
    assert_eq!(
        laid(&draft),
        [
            ("at 2".into(), at("2026-10-05T13:00:00Z")),
            ("at 3".into(), at("2026-10-05T18:00:00Z")),
            ("at 1".into(), at("2026-10-09T08:00:00Z")),
        ]
    );
    draft.clear_time(ids[1]);
    assert_eq!(laid(&draft)[0], ("at 1".into(), at("2026-10-05T09:00:00Z")));
    draft.restore();
    assert_eq!(laid(&draft).len(), 4);
}

#[test]
fn accounts_change_for_all_of_them_or_for_one() {
    let both = [Network::YouTube, Network::TikTok];
    let videos = vec![video(0, None, &both), video(1, None, &[Network::TikTok])];
    let first = videos[0].project;
    let mut draft = draft_of(&both, videos);
    let now = at("2026-10-04T12:00:00Z");
    let networks = |draft: &PostingDraft| {
        draft
            .highlights(DateOrder::DayFirst, &Zone::utc(), now)
            .unwrap()
            .into_iter()
            .map(|highlight| highlight.networks)
            .collect::<Vec<_>>()
    };
    assert_eq!(networks(&draft), [both.to_vec(), vec![Network::TikTok]]);
    draft.tick(first, Network::TikTok, false);
    assert_eq!(
        networks(&draft),
        [vec![Network::YouTube], vec![Network::TikTok]]
    );
    draft.set_account(Network::YouTube, false);
    draft.set_account(Network::TikTok, true);
    assert_eq!(
        networks(&draft),
        [vec![Network::TikTok], vec![Network::TikTok]],
        "ticking for all forgets what was changed on one"
    );
    assert!(!draft.is_timed(), "only drafts: there is no time to set");
    draft.first_day = "nonsense".into();
    assert_eq!(networks(&draft).len(), 2, "nor one to get wrong");
    draft.tick(first, Network::YouTube, true);
    assert!(draft.is_timed(), "one of them has a time");
    let planned = draft.highlights(DateOrder::DayFirst, &Zone::utc(), now);
    assert_eq!(
        planned,
        Err(CalendarProblem::FirstDay(ScheduleProblem::Date))
    );
}

// On the networks.

#[test]
fn ten_highlights_on_two_accounts_are_scheduled_three_a_day_from_one_review() {
    let s = ready(&[Network::YouTube, Network::InstagramReels], 10);
    let draft = s.draft();
    let review = s.reviewed(&draft);
    assert_eq!((review.posts.len(), review.left_out.len()), (20, 0));
    assert_eq!(review.unwatched.len(), 10, "named, not stopped");
    assert!(s.uploads().is_empty(), "nothing goes without the word");
    assert!(s.h.uploader.videos.lock().unwrap().is_empty());

    assert!(s.confirm(&review).iter().all(Result::is_ok));
    let publications = s
        .app
        .publications
        .all_publications(s.app.profile().id)
        .unwrap();
    for network in [Network::YouTube, Network::InstagramReels] {
        let mut times: Vec<SystemTime> = publications
            .iter()
            .filter(|publication| publication.network() == network)
            .map(|publication| publication.upload().unwrap().publish_at.unwrap())
            .collect();
        times.sort();
        // By time, not by the day as written: "01/01" sorts before "31/12".
        let days: Vec<String> = times
            .into_iter()
            .map(|at| s.app.publish_time_fields(at).0)
            .collect();
        let a_day: Vec<usize> = days.chunk_by(|a, b| a == b).map(<[_]>::len).collect();
        assert_eq!(a_day, [3, 3, 3, 1]);
    }
    // YouTube holds them: they go up now, each with its time.
    wait_until("YouTube has them all", || {
        s.h.uploader.videos.lock().unwrap().len() == 10
    });
    let sent = s.h.uploader.videos.lock().unwrap().clone();
    assert!(sent.iter().all(|video| video.publish_at.is_some()));
    // Bardo makes the Reels, none before its time.
    assert!(s.h.reels.published.lock().unwrap().is_empty());
    let last = review.posts.last().unwrap();
    assert_eq!(last.post.network, Network::InstagramReels);
    let due = last.post.at.unwrap();
    let job = s.uploads().pop().unwrap();
    assert_eq!(job.run_at(), Some(prepare_at(due)));
    // There is nothing left to offer.
    let offer = s.offer();
    assert_eq!((offer.videos.len(), offer.posted), (0, 10));
}

#[test]
fn a_blocked_post_is_named_and_the_others_go() {
    let s = ready(&[Network::YouTube, Network::InstagramReels], 3);
    let made = s.made();
    s.spoil(made[1].project, Network::InstagramReels);
    let review = s.reviewed(&s.draft());
    let left: Vec<_> = review
        .left_out
        .iter()
        .map(|post| (post.post.title.as_str(), post.post.network, post.block))
        .collect();
    assert_eq!(
        left,
        [(
            "Part 1",
            Network::InstagramReels,
            Some(PostBlock::Upload(UploadBlock::Specs))
        )]
    );
    assert_eq!(review.posts.len(), 5);
    assert!(matches!(
        s.app
            .start_post(&review.left_out[0], PostingChoices::default()),
        Err(UploadReviewError::Changed)
    ));
    assert!(s.confirm(&review).iter().all(Result::is_ok));
    assert_eq!(s.uploads().len(), 5);
}

#[test]
fn a_post_that_changed_since_the_review_is_refused_alone() {
    let s = ready(&[Network::YouTube], 3);
    let review = s.reviewed(&s.draft());
    let changed = review.posts[1].post.project;
    // Rendered again since: another file than the one reviewed.
    s.spoil(changed, Network::YouTube);
    let started = s.confirm(&review);
    assert!(started[0].is_ok() && started[2].is_ok());
    assert!(matches!(started[1], Err(UploadReviewError::Changed)));
    // Confirmed twice, nothing goes twice.
    let again = s.confirm(&review);
    assert!(again.iter().all(Result::is_err));
    assert_eq!(s.uploads().len(), 2);
}

/// The upload of one video stopped the way `how` sets up, and
/// whether a batch offers it to `network` again.
fn stopped(network: Network, at_once: bool, how: impl Fn(&FakeUploader)) -> (Setup, bool) {
    let s = ready(&[network], 1);
    let mut review = s.reviewed(&s.draft());
    how(match network {
        Network::YouTube => &s.h.uploader,
        Network::InstagramReels => &s.h.reels,
        Network::TikTok => &s.h.tiktok,
        _ => &s.h.x,
    });
    if at_once {
        review.posts[0].post.at = None;
    }
    let started = s.confirm(&review);
    assert!(started[0].is_ok(), "{started:?}");
    let project = review.posts[0].post.project;
    wait_until("it stopped", || {
        matches!(
            s.state_of(project, network),
            Some(UploadState::Failed { .. })
        )
    });
    let offered = !s.offer().videos.is_empty();
    if !offered {
        let again = s
            .app
            .start_post(&review.posts[0], PostingChoices::default());
        assert!(matches!(again, Err(UploadReviewError::Changed)));
        assert_eq!(s.uploads().len(), 1, "never a second one");
    }
    (s, offered)
}

#[test]
fn what_may_be_on_the_network_is_never_sent_again_by_a_batch() {
    // The file went, and what became of it could not be read.
    for network in [Network::YouTube, Network::TikTok] {
        let (_, offered) = stopped(network, true, |fake| {
            let signed_out = Err(UploadErrorKind::SignedOut);
            fake.states.lock().unwrap().push_back(signed_out);
        });
        assert!(!offered, "{network:?} has the file");
        // Its last bytes may have arrived.
        let (_, offered) = stopped(network, true, |fake| {
            fake.will(Attempt::FailAfter(1, UploadErrorKind::Refused));
        });
        assert!(!offered, "{network:?} may have the file");
        // A refused read or piece says nothing of what arrived before it.
        let (_, offered) = stopped(network, true, |fake| {
            let refused = Err(UploadErrorKind::Invalid);
            fake.states.lock().unwrap().push_back(refused);
        });
        assert!(!offered, "{network:?} has the file all the same");
        let (_, offered) = stopped(network, true, |fake| {
            fake.will(Attempt::FailAfter(1, UploadErrorKind::Invalid));
        });
        assert!(!offered, "{network:?} has a part of it");
    }
    // The post was asked for, and no answer came.
    for network in [Network::InstagramReels, Network::X] {
        let (_, offered) = stopped(network, true, |fake| {
            let lost = Err(UploadErrorKind::AnswerLost);
            fake.publishes.lock().unwrap().push_back(lost);
        });
        assert!(!offered, "{network:?} may have the post");
    }
}

#[test]
fn what_never_became_a_post_can_go_again() {
    // Stopped before the first byte.
    let (s, offered) = stopped(Network::YouTube, false, |fake| {
        let refused = Err(UploadErrorKind::QuotaExceeded);
        fake.limits.lock().unwrap().push_back(refused);
    });
    assert!(offered);
    let project = s.offer().videos[0].project;
    let review = s.reviewed(&s.draft());
    assert!(review.posts[0].review.as_ref().unwrap().replaces.is_some());
    assert!(s.confirm(&review)[0].is_ok());
    wait_until("the second try went", || {
        s.state_of(project, Network::YouTube)
            .is_some_and(|state| !matches!(state, UploadState::Failed { .. }))
    });
    // The network has it and said no.
    let (_, offered) = stopped(Network::YouTube, false, |fake| {
        let failed = Ok(VideoState::Failed("no sound".into()));
        fake.states.lock().unwrap().push_back(failed);
    });
    assert!(offered);
    // Bardo asks for the post apart from the file, and never did.
    for network in [Network::InstagramReels, Network::X] {
        let (_, offered) = stopped(network, true, |fake| {
            let signed_out = Err(UploadErrorKind::SignedOut);
            fake.states.lock().unwrap().push_back(signed_out);
        });
        assert!(offered, "{network:?} has no post");
    }
}

#[test]
fn a_draft_cancelled_while_it_waited_is_offered_again_and_the_next_looks_for_its_place() {
    let s = ready(&[Network::TikTok], 7);
    let review = s.reviewed(&s.draft());
    assert!(s.confirm(&review).iter().all(Result::is_ok));
    let waits = |job: &Job| job.state() == JobState::Queued && job.run_at().is_some();
    wait_until("two wait", || {
        s.uploads().iter().filter(|job| waits(job)).count() == 2
    });
    let soon = SystemTime::now() + HOUR + Duration::from_secs(60);
    let held: Vec<_> = s.uploads().into_iter().filter(waits).collect();
    assert!(
        held.iter().all(|job| job.run_at().unwrap() < soon),
        "each looks again within the hour, whatever is ahead of it"
    );
    s.app.cancel_job(held[0].id()).unwrap();
    let offer = s.offer();
    assert_eq!((offer.videos.len(), offer.posted), (1, 6));
    assert_eq!(offer.videos[0].project, review.posts[5].post.project);
}

#[test]
fn the_agent_leaves_held_drafts_and_later_uploads_to_the_window() {
    // They have no due time of Bardo's: what the review says of keeping it
    // open depends on this.
    let s = ready(&[Network::TikTok], 6);
    let review = s.reviewed(&s.draft());
    s.confirm(&review);
    for post in &review.posts {
        let made = s.app.publications.publications(post.post.project).unwrap();
        assert_eq!(made[0].due(), None);
    }
    let s = ready(&[Network::YouTube], 1);
    let mut review = s.reviewed(&s.draft());
    review.posts[0].goes = Some(SystemTime::now() + HOUR);
    s.confirm(&review);
    let made = (s.app.publications)
        .publications(review.posts[0].post.project)
        .unwrap();
    assert_eq!(made[0].due(), None);
    assert!(s.uploads()[0].run_at().is_some());
}

#[test]
fn a_second_batch_counts_what_the_first_scheduled() {
    let s = ready(&[Network::InstagramReels, Network::X], 3);
    s.app.set_budget(Provider::X, "0.5").unwrap();
    let mut draft = s.draft();
    let ids: Vec<_> = (draft.offer.videos.iter())
        .map(|video| video.project)
        .collect();
    let day = SystemTime::now() + 3 * DAY;
    for (ix, id) in ids.iter().enumerate() {
        draft.set_time(*id, day + ix as u32 * HOUR);
    }
    let (mut first, mut second) = (draft.clone(), draft);
    first.remove(ids[2]);
    second.remove(ids[0]);
    second.remove(ids[1]);
    let read = |draft: &PostingDraft| {
        s.h.reels.limits.lock().unwrap().push_back(Ok(limit(0, 2)));
        s.reviewed(draft)
    };
    let review = read(&first);
    assert_eq!((review.posts.len(), review.cost_scheduled), (4, 0));
    assert!(!review.asks(), "two posts fit the budget");
    assert!(s.confirm(&review).iter().all(Result::is_ok));
    let review = read(&second);
    assert_eq!(review.left_out.len(), 1);
    assert_eq!(review.left_out[0].block, Some(PostBlock::PublishingLimit));
    assert_eq!(review.cost_scheduled, 2);
    assert_eq!(
        review.cost.as_ref().unwrap().total(),
        bardo_domain::Money::from_micros(600_000)
    );
    assert!(review.asks(), "the three together do not");
}

#[test]
fn a_reel_over_instagrams_window_is_left_out_and_said() {
    let s = ready(&[Network::InstagramReels], 4);
    let mut draft = s.draft();
    draft.times = s.app.posting_times(4);
    let read = |answer| {
        s.h.reels.limits.lock().unwrap().push_back(answer);
        s.reviewed(&draft)
    };
    let review = read(Ok(limit(0, 3)));
    assert_eq!((review.posts.len(), review.left_out.len()), (3, 1));
    assert_eq!(review.left_out[0].block, Some(PostBlock::PublishingLimit));
    assert_eq!(
        review.limits,
        [NetworkLimit::Instagram {
            used: 0,
            new: 3,
            total: 3,
            left_out: 1
        }]
    );
    assert_eq!(read(Ok(limit(0, 25))).posts.len(), 4);
    let unread = read(Err(UploadErrorKind::NotAllowed));
    assert_eq!(unread.posts.len(), 4, "each finds out at its time");
    assert_eq!(unread.limits, [NetworkLimit::InstagramUnread { new: 4 }]);
}

#[test]
fn drafts_past_tiktoks_cap_wait_for_a_place_and_have_no_time() {
    let s = ready(&[Network::TikTok], 7);
    let draft = s.draft();
    assert!(!draft.is_timed());
    let before = SystemTime::now();
    let review = s.reviewed(&draft);
    assert_eq!(review.posts.len(), 7);
    assert!(review.posts.iter().all(|post| post.post.at.is_none()));
    let waits: Vec<_> = review
        .posts
        .iter()
        .map(|post| post.goes.is_some())
        .collect();
    assert_eq!(waits, [false, false, false, false, false, true, true]);
    assert!(matches!(
        review.limits[..],
        [NetworkLimit::TikTok {
            now: 5,
            later: 2,
            total: 5,
            last
        }] if last >= before + TIKTOK_DRAFT_WINDOW
    ));
    assert!(s.confirm(&review).iter().all(Result::is_ok));
    let state = |n: usize| s.state_of(review.posts[n].post.project, Network::TikTok);
    wait_until("five went and two wait", || {
        (0..5).all(|n| state(n) == Some(UploadState::DraftSent))
            && (5..7).all(|n| matches!(state(n), Some(UploadState::OverLimit { frees: true, .. })))
    });
    assert_eq!(s.h.tiktok.files.lock().unwrap().len(), 5);
    let held = s.uploads();
    assert!(
        held[5..]
            .iter()
            .all(|job| job.state() == JobState::Queued && job.attempts() == 0)
    );
    // Jobs tells when a place frees, not when Bardo looks for one again.
    let Some(UploadState::OverLimit { until, .. }) = state(5) else {
        unreachable!()
    };
    assert!(held[5].run_at().unwrap() < until);
    assert_eq!(
        s.app.job_wait_text(&held[5]),
        Some(
            s.app
                .upload_over_limit_text(Network::TikTok, until, true, None, None)
        )
    );
}

#[test]
fn uploads_past_youtubes_day_go_up_the_next_or_are_left_out() {
    let s = ready(&[Network::YouTube], 3);
    let now = SystemTime::now();
    // 99 of today's went already.
    let payload = serde_json::json!({
        "project": "p", "publication": "q", "account": "a", "network": "youtube",
        "render": "r", "file": "f", "size": 1, "title": "", "description": "",
        "tags": [], "visibility": "private", "made_for_kids": false,
        "synthetic": false, "destination": "id-youtube",
    });
    for _ in 0..99 {
        let mut job = Job::new(s.app.profile().id, JobKind::Upload, payload.to_string());
        job.start(now).unwrap();
        let sessions = now.duration_since(SystemTime::UNIX_EPOCH).unwrap();
        let checkpoint = serde_json::json!({
            "confirmed": 1, "video": "v", "sessions": [sessions.as_millis() as u64],
        });
        job.record_progress(
            bardo_domain::Progress::of(1, 1),
            Some(checkpoint.to_string()),
        )
        .unwrap();
        job.complete().unwrap();
        bardo_domain::JobRepository::save(&*s.h.db, &job).unwrap();
    }
    // The queue reads what others wrote on its own clock.
    wait_until("the queue has them all", || {
        s.app.youtube_uploads(now).len() == 99
    });
    let mut draft = s.draft();
    let ids: Vec<_> = draft
        .offer
        .videos
        .iter()
        .map(|video| video.project)
        .collect();
    draft.set_time(ids[0], now + HOUR);
    draft.set_time(ids[1], now + 2 * HOUR);
    draft.set_time(ids[2], now + 5 * DAY);
    let review = s.reviewed(&draft);
    // Within two hours of Pacific midnight the second still makes it.
    let next = youtube_starts(&vec![now; 100], now, 1)[0];
    let late = next + POSTING_LEAD > now + 2 * HOUR;
    assert_eq!(review.left_out.len(), usize::from(late));
    assert!(
        review
            .left_out
            .iter()
            .all(|post| post.block == Some(PostBlock::UploadsADay))
    );
    let last = review.posts.last().unwrap();
    assert_eq!(last.goes, Some(next));
    assert!(matches!(
        review.limits[..],
        [NetworkLimit::YouTube { used: 99, total: 100, new, later }] if new == later + 1
    ));
    let started = s.confirm(&review);
    assert!(started.iter().all(Result::is_ok));
    let id = *started.last().unwrap().as_ref().unwrap();
    let job = s.uploads().into_iter().find(|job| job.id() == id).unwrap();
    let whole = |at: SystemTime| at.duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs();
    assert_eq!(whole(job.run_at().unwrap()), whole(next));
}

#[test]
fn what_x_bills_is_asked_about_once_for_all_of_them() {
    let s = ready(&[Network::X], 3);
    s.app.set_budget(Provider::X, "0.15").unwrap();
    let review = s.reviewed(&s.draft());
    let cost = review.cost.as_ref().unwrap();
    // The credit's address is in each text: a post with a link.
    assert_eq!(cost.total(), bardo_domain::Money::from_micros(600_000));
    assert!(review.asks());
    // Asked again by each until the user said yes: never past the budget
    // unseen.
    let asked = s.confirm(&review);
    assert!(
        asked
            .iter()
            .all(|started| matches!(started, Err(UploadReviewError::OverBudget(_))))
    );
    let choices = PostingChoices {
        budget: BudgetConsent::Confirmed,
        ..PostingChoices::default()
    };
    for (post, asked) in review.posts.iter().zip(asked) {
        if asked.is_err() {
            s.app.start_post(post, choices).unwrap();
        }
    }
    assert_eq!(s.uploads().len(), 3);
}

#[test]
fn a_time_that_passed_is_left_out() {
    let s = ready(&[Network::X], 2);
    let mut draft = s.draft();
    let first = draft.offer.videos[0].project;
    draft.set_time(first, SystemTime::now() - HOUR);
    let review = s.reviewed(&draft);
    assert_eq!(review.left_out[0].block, Some(PostBlock::Past));
    // It can pass while the review stands open too.
    let mut stale = review.posts[0].clone();
    stale.post.at = Some(SystemTime::now() - HOUR);
    assert!(matches!(
        s.app.start_post(&stale, PostingChoices::default()),
        Err(UploadReviewError::Schedule(ScheduleProblem::Past))
    ));
    assert!(s.uploads().is_empty());
}

#[test]
fn only_what_is_finished_and_accounts_bardo_posts_to_are_offered() {
    let s = loose();
    assert_eq!(s.app.posting_offer(s.source).unwrap(), None);

    let mut s = channel_with(&[Network::YouTube, Network::X, Network::Kick]);
    s.app.profile.privacy = None;
    s.connect(Network::YouTube);
    s.keep(2);
    s.start(MakingGoal::Edit);
    s.run();
    let offer = s.offer();
    assert_eq!((offer.videos.len(), offer.not_ready), (0, 2));
    let blocks: Vec<_> = offer
        .accounts
        .iter()
        .map(|account| (account.network, account.block))
        .collect();
    assert_eq!(
        blocks,
        [
            (Network::YouTube, Some(PostBlock::Privacy)),
            (
                Network::X,
                Some(PostBlock::Upload(UploadBlock::NotConnected))
            ),
        ],
        "Kick takes no uploads"
    );
    let draft = s.app.posting_draft(offer);
    assert!(!draft.posts_to(Network::YouTube) && !draft.posts_to(Network::X));
    s.app.accept_privacy_policy().unwrap();
    assert_eq!(s.offer().accounts[0].block, None);

    let s = in_a_channel();
    assert_eq!(s.offer(), PostingOffer::default());
}

#[test]
fn each_limit_and_problem_is_said_with_its_numbers() {
    let s = loose();
    let now = SystemTime::now();
    let limits = [
        NetworkLimit::YouTube {
            used: 98,
            new: 7,
            total: 100,
            later: 5,
        },
        NetworkLimit::Instagram {
            used: 98,
            new: 7,
            total: 100,
            left_out: 5,
        },
        NetworkLimit::InstagramUnread { new: 7 },
        NetworkLimit::TikTok {
            now: 7,
            later: 0,
            total: 100,
            last: now,
        },
        NetworkLimit::TikTok {
            now: 7,
            later: 5,
            total: 100,
            last: now,
        },
    ];
    for limit in limits {
        let text = s.app.network_limit_text(&limit);
        assert!(text.contains('7') && !text.contains('{'), "{text}");
    }
    for problem in [
        CalendarProblem::FirstDay(ScheduleProblem::Past),
        CalendarProblem::FirstDay(ScheduleProblem::Date),
        CalendarProblem::Time(1),
        CalendarProblem::Repeated(2),
    ] {
        assert!(!s.app.calendar_problem_text(problem).is_empty());
    }
}

#[test]
fn a_confirmed_batch_says_what_became_of_it_and_never_that_all_is_well_over_a_failure() {
    let s = loose();
    let failed = UploadState::Failed {
        failure: UploadFailure::QuotaExceeded,
        retryable: false,
    };
    let at = SystemTime::now();
    let states = [
        failed,
        UploadState::Missed(at),
        UploadState::Scheduled(at),
        UploadState::Published,
        UploadState::Stopped,
    ];
    let tally = PostingTally::of(&states);
    assert_eq!((tally.needs_you, tally.coming, tally.sent), (2, 1, 1));
    assert!(
        UploadState::Stopped.may_move(),
        "Jobs offers to try it again"
    );
    assert!(!UploadState::Published.may_move());
    let says = s.app.posting_tally_text(tally, 3);
    assert_eq!(
        says,
        "Need you: 2. The reason is on each video below. Scheduled or on their way: 1. \
         Posted, or in your TikTok inbox: 1. Left out by the review: 3."
    );
    assert_eq!(s.app.posting_tally_text(PostingTally::default(), 0), "");
}
