//! A batch from one confirmation to finished videos: what each step does
//! when it fails, is stopped, or Bardo closes on it, and that nothing paid
//! is sent twice.

use std::collections::HashSet;
use std::sync::atomic::Ordering;

use bardo_domain::{
    AspectRatio, Gate, HighlightFrame, HighlightMakingRepository, HighlightOptions, JobKind,
    Network, NetworkAccountDraft, OpeningLine, ProviderFailure, ProviderFailureKind, TouchChoice,
    VideoFormat,
};
use bardo_storage::MemoryProjectFolders;

use super::*;
use crate::highlight_videos::tests::{Setup, in_a_channel, loose};
use crate::source_videos::tests::secs;
use crate::testing::arriving;
use crate::{EditAction, WayOut};

const GB: u64 = 1024 * 1024 * 1024;

/// Every step of a batch, as the window runs them: one move at a time, each
/// job to its end, until nothing goes on.
impl Setup {
    /// Keeps `count` highlights of half a minute, one after the other.
    pub(crate) fn keep(&self, count: u64) -> Vec<HighlightId> {
        (0..count)
            .map(|n| {
                let start = 5 + n * 50;
                let id = self
                    .app
                    .mark_highlight(self.source, secs(start), secs(start + 30))
                    .unwrap();
                self.app
                    .reword_highlight(id, &format!("Part {n}"), "")
                    .unwrap();
                id
            })
            .collect()
    }

    fn batch(&self, goal: MakingGoal) -> BatchOptions {
        BatchOptions {
            options: HighlightOptions::default(),
            goal,
        }
    }

    fn plan(&self, batch: &BatchOptions, hear: bool) -> BatchPlan {
        self.app.batch_plan(self.source, batch, hear).unwrap()
    }

    pub(crate) fn start(&self, goal: MakingGoal) -> usize {
        self.app
            .start_batch(self.source, &self.batch(goal), true, BudgetConsent::Ask)
            .unwrap()
    }

    /// One turn of what the window does whenever a job changes.
    fn step(&self) {
        if let Some(review) = self.app.advance_batches(false) {
            let found = review.checks().run();
            self.app.batch_reviewed(review, found);
        }
    }

    fn quiet(&self) -> bool {
        self.app.jobs().iter().all(|job| !self.app.at_work(job))
    }

    fn quiet_but(&self, id: bardo_domain::JobId) -> bool {
        let jobs = self.app.jobs();
        jobs.iter()
            .all(|job| job.id() == id || !self.app.at_work(job))
    }

    fn going(&self) -> usize {
        self.h.db.makings_going(self.app.profile.id).unwrap().len()
    }

    pub(crate) fn run(&self) {
        arriving::wait_until("the batch ends", || {
            self.step();
            self.going() == 0 && self.quiet()
        });
    }

    pub(crate) fn made(&self) -> Vec<MadeVideo> {
        self.app.made_videos(self.source).unwrap()
    }

    fn halts(&self) -> Vec<Option<MakingHalt>> {
        self.made()
            .iter()
            .map(|made| match made.state {
                MadeState::Halted(halt) => Some(halt),
                _ => None,
            })
            .collect()
    }

    fn free(&self, bytes: u64) {
        MemoryProjectFolders::for_database(&self.h.db).set_free_space(Some(bytes));
    }

    fn renders(&self) -> usize {
        self.h.media.renders.lock().unwrap().len()
    }
}

pub(crate) fn channel_with(networks: &[Network]) -> Setup {
    let s = in_a_channel();
    s.read();
    let id = s.app.channels().unwrap()[0].id;
    for network in networks {
        s.app
            .add_network_account(
                id,
                *network,
                NetworkAccountDraft {
                    handle: "archives".into(),
                    ..NetworkAccountDraft::default()
                },
            )
            .unwrap();
    }
    s
}

#[test]
fn ten_kept_highlights_become_ten_videos_with_posts_and_one_that_fails_leaves_nine() {
    let s = channel_with(&[Network::YouTube]);
    s.keep(10);
    // Suggested or discarded ones are no part of it.
    let left = s.keep(1).remove(0);
    s.app
        .decide_highlight(left, HighlightState::Discarded)
        .unwrap();
    let batch = s.batch(MakingGoal::Posts);
    let plan = s.plan(&batch, false);
    assert_eq!((plan.highlights.len(), plan.files), (10, 1));
    assert_eq!(plan.unread, Duration::ZERO);
    assert!(plan.missing_keys.is_empty());
    assert!(plan.estimate.total() > Default::default());
    assert!(s.h.text.requests().is_empty(), "planning sends nothing");

    for _ in 0..10 {
        s.answer_posts();
    }
    *s.h.text.failures.lock().unwrap() = vec![
        None,
        None,
        Some(ProviderFailure::new(
            ProviderFailureKind::AnswerLost,
            "the connection dropped",
        )),
    ];
    assert_eq!(s.start(MakingGoal::Posts), 10);
    assert!(s.made().iter().all(|made| made.to_watch && !made.plays));
    s.run();

    let made = s.made();
    let titles: Vec<_> = made.iter().map(|made| made.title.clone()).collect();
    assert_eq!(
        titles,
        (0..10).map(|n| format!("Part {n}")).collect::<Vec<_>>()
    );
    let done = |made: &&MadeVideo| made.state == MadeState::Made(MakingGoal::Posts);
    assert_eq!(made.iter().filter(done).count(), 9);
    let failed: Vec<_> = made.iter().filter(|made| !done(made)).collect();
    assert_eq!(
        failed[0].state,
        MadeState::Halted(MakingHalt::Failed {
            step: MakingStep::Posts
        })
    );
    let said = s.app.batch_halt(failed[0].project).unwrap().unwrap();
    assert!(said.starts_with("Its posts were not written. "), "{said}");
    assert_eq!(s.renders(), 10);
    assert_eq!(s.h.text.requests().len(), 10, "each asked once");
    // Nothing goes out by itself.
    let steps = [JobKind::HighlightMaking, JobKind::Render, JobKind::Metadata];
    assert!(s.app.jobs().iter().all(|job| steps.contains(&job.kind())));

    // The one that failed is taken on again, and only what it lacked.
    s.answer_posts();
    s.app
        .continue_batches(s.source, BudgetConsent::Ask)
        .unwrap();
    s.run();
    assert!(s.made().iter().all(|made| done(&made)));
    assert_eq!((s.renders(), s.h.text.requests().len()), (10, 11));
    // And nothing is left to make.
    assert!(matches!(
        s.app
            .start_batch(s.source, &batch, false, BudgetConsent::Ask),
        Err(HighlightError::NothingKept)
    ));
}

#[test]
fn bardo_closed_at_every_step_goes_on_without_paying_twice() {
    let mut s = channel_with(&[Network::YouTube]);
    s.keep(3);
    for _ in 0..3 {
        s.answer_posts();
    }
    s.start(MakingGoal::Posts);
    let mut turns = 0;
    while s.going() > 0 {
        s.step();
        arriving::wait_until("what started ends", || s.quiet());
        s.app = s.h.start();
        turns += 1;
        assert!(turns < 40, "{:?}", s.halts());
    }
    assert!(turns > 3, "each step had its restart");
    assert_eq!(s.halts(), [None; 3]);
    assert_eq!((s.renders(), s.h.text.requests().len()), (3, 3));
}

#[test]
fn an_answer_lost_as_bardo_closed_is_not_asked_for_again_by_itself() {
    let mut s = channel_with(&[Network::YouTube]);
    s.keep(1);
    s.h.text.hang.store(true, Ordering::SeqCst);
    s.start(MakingGoal::Posts);
    arriving::wait_until("the posts are being written", || {
        s.step();
        s.h.text.hanging.load(Ordering::SeqCst)
    });
    s.h.text.release.store(true, Ordering::SeqCst);
    arriving::wait_until("it ends", || s.quiet());
    s.app = s.h.start();
    s.run();
    let step = MakingStep::Posts;
    assert_eq!(s.halts(), [Some(MakingHalt::Failed { step })]);
    assert_eq!(s.h.text.requests().len(), 1);
}

#[test]
fn what_was_not_read_is_heard_once_for_each_and_never_twice_at_once() {
    let s = loose();
    s.keep(3);
    let batch = s.batch(MakingGoal::Edit);
    let plan = s.plan(&batch, true);
    assert_eq!((plan.unread, plan.unread_in), (secs(90), 3));
    assert!(plan.estimate.total() > Default::default());
    // Without hearing it there is nothing to pay.
    assert_eq!(s.plan(&batch, false).estimate.total(), Default::default());
    s.start(MakingGoal::Edit);
    s.run();
    assert_eq!(s.halts(), [None; 3]);
    let mut asked = s.listener.asked();
    asked.sort();
    assert_eq!(asked, [(5, 35), (55, 85), (105, 135)]);
    for made in s.made() {
        assert_eq!(made.state, MadeState::Made(MakingGoal::Edit));
        assert!(!s.stage(made.project).words.is_empty());
    }
    assert_eq!(s.renders(), 0);
}

#[test]
fn a_missing_key_is_said_before_anything_is_made() {
    let mut s = loose();
    s.keep(1);
    s.app.remove_provider_key(Provider::ElevenLabs).unwrap();
    s.app.remove_provider_key(Provider::Claude).unwrap();
    let batch = s.batch(MakingGoal::Posts);
    let plan = s.plan(&batch, true);
    assert_eq!(
        plan.missing_keys,
        [
            (MakingStep::Cut, Provider::ElevenLabs),
            (MakingStep::Posts, Provider::Claude)
        ]
    );
    assert!(matches!(
        s.app
            .start_batch(s.source, &batch, true, BudgetConsent::Ask),
        Err(HighlightError::MissingVoiceKey(_))
    ));
    assert!(matches!(
        s.app
            .start_batch(s.source, &batch, false, BudgetConsent::Ask),
        Err(HighlightError::MissingKey(Provider::Claude))
    ));
    assert!(s.made().is_empty());
    // Going less far needs neither.
    let batch = s.batch(MakingGoal::Render);
    assert!(s.plan(&batch, false).missing_keys.is_empty());

    // One taken away while the batch goes on stops the step that needs it.
    let batch = s.batch(MakingGoal::Posts);
    s.app
        .save_provider_key(
            Provider::Claude,
            "sk-ant-api03-another-key-for-the-tests-0001",
        )
        .unwrap();
    s.app
        .start_batch(s.source, &batch, false, BudgetConsent::Ask)
        .unwrap();
    s.app.remove_provider_key(Provider::Claude).unwrap();
    s.run();
    let halt = MakingHalt::MissingKey {
        step: MakingStep::Posts,
        provider: KeyOf(Provider::Claude),
    };
    assert_eq!(s.halts(), [Some(halt)]);
    let said = s.app.batch_halt(s.made()[0].project).unwrap().unwrap();
    assert!(said.contains("Claude"), "{said}");
    // The button to its row stands until the key is saved (#965).
    assert_eq!(
        s.app.halt_way_out(&halt),
        Some(WayOut::Key(Provider::Claude))
    );
    s.app
        .save_provider_key(
            Provider::Claude,
            "sk-ant-api03-another-key-for-the-tests-0001",
        )
        .unwrap();
    assert_eq!(s.app.halt_way_out(&halt), None);
}

#[test]
fn a_budget_is_asked_about_once_and_one_reached_later_stops_the_step() {
    let s = channel_with(&[Network::YouTube]);
    s.keep(2);
    let batch = s.batch(MakingGoal::Posts);
    s.app.set_budget(Provider::Claude, "0.0001").unwrap();
    let asked = s
        .app
        .start_batch(s.source, &batch, false, BudgetConsent::Ask);
    assert!(matches!(asked, Err(HighlightError::OverBudget(_))));
    assert!(s.made().is_empty());

    // Confirmed there, no step asks again.
    s.answer_posts();
    s.answer_posts();
    s.app
        .start_batch(s.source, &batch, false, BudgetConsent::Confirmed)
        .unwrap();
    s.run();
    assert_eq!(s.halts(), [None; 2]);

    // One set, or reached, after the batch was confirmed under it.
    let s = channel_with(&[Network::YouTube]);
    s.keep(2);
    s.start(MakingGoal::Posts);
    s.app.set_budget(Provider::Claude, "0.0001").unwrap();
    s.run();
    let halt = MakingHalt::OverBudget {
        step: MakingStep::Posts,
    };
    assert_eq!(s.halts(), [Some(halt); 2]);
    assert!(s.h.text.requests().is_empty());
    assert_eq!(s.renders(), 2, "what is free was done");
    let again = s.app.continue_batches(s.source, BudgetConsent::Ask);
    assert!(matches!(again, Err(HighlightError::OverBudget(_))));
    // Each video's posts count against the provider that writes them.
    s.app.set_budget(Provider::Claude, "100").unwrap();
    s.app.set_budget(Provider::OpenAi, "0.0001").unwrap();
    let writer = bardo_domain::VideoModels {
        text: Some(
            bardo_domain::TextModelRef::new(
                bardo_domain::TextProvider::OpenAi,
                bardo_ai::openai::MODEL,
            )
            .unwrap(),
        ),
        ..Default::default()
    };
    let own = |models: &bardo_domain::VideoModels| {
        for made in s.made() {
            s.app.themes.set_own_models(made.project, models).unwrap();
        }
    };
    own(&writer);
    let again = s.app.continue_batches(s.source, BudgetConsent::Ask);
    let Err(HighlightError::OverBudget(estimate)) = again else {
        panic!("{again:?}");
    };
    assert_eq!(estimate.providers[0].provider, Provider::OpenAi);
    own(&Default::default());
    s.app.set_budget(Provider::Claude, "0.0001").unwrap();
    s.answer_posts();
    s.answer_posts();
    s.app
        .continue_batches(s.source, BudgetConsent::Confirmed)
        .unwrap();
    s.run();
    assert_eq!(s.halts(), [None; 2]);
    assert_eq!(s.renders(), 2);
}

#[test]
fn a_full_disk_stops_a_step_before_it_starts_and_room_takes_it_on() {
    let s = channel_with(&[Network::YouTube]);
    s.keep(2);
    let batch = s.batch(MakingGoal::Render);
    s.free(100 * GB);
    let plan = s.plan(&batch, false);
    assert!(plan.disk > 0 && !plan.short_of_disk());
    s.free(DISK_SPARE / 2);
    assert!(s.plan(&batch, false).short_of_disk());
    // It warns; the user may be about to make room.
    s.start(MakingGoal::Render);
    s.run();
    for (made, halt) in s.made().iter().zip(s.halts()) {
        let Some(MakingHalt::DiskFull { step, needed }) = halt else {
            panic!("{halt:?}");
        };
        assert_eq!(step, MakingStep::Cut);
        assert!(needed > 0 && !made.plays);
        let said = s.app.batch_halt(made.project).unwrap().unwrap();
        assert!(said.contains("room on disk"), "{said}");
    }
    assert!(s.app.jobs().is_empty(), "nothing started");

    // Room for the cuts and not for a file.
    let cut = s
        .halts()
        .iter()
        .map(|halt| match halt {
            Some(MakingHalt::DiskFull { needed, .. }) => *needed,
            _ => 0,
        })
        .sum::<u64>();
    s.free(DISK_SPARE + cut);
    s.app
        .continue_batches(s.source, BudgetConsent::Ask)
        .unwrap();
    s.run();
    for halt in s.halts() {
        assert!(
            matches!(
                halt,
                Some(MakingHalt::DiskFull {
                    step: MakingStep::Render,
                    ..
                })
            ),
            "{halt:?}"
        );
    }
    s.free(100 * GB);
    s.app
        .continue_batches(s.source, BudgetConsent::Ask)
        .unwrap();
    s.run();
    assert_eq!(s.halts(), [None; 2]);
    assert_eq!(s.renders(), 2);
}

#[test]
fn a_render_that_fails_is_made_anew_when_asked() {
    let s = channel_with(&[Network::YouTube]);
    s.keep(1);
    let encoders = [
        bardo_media::ffmpeg::VideoEncoder::OpenH264,
        bardo_media::ffmpeg::VideoEncoder::Kvazaar,
    ];
    *s.h.media.broken_encoders.lock().unwrap() = encoders.into();
    s.start(MakingGoal::Render);
    s.run();
    let step = MakingStep::Render;
    assert_eq!(s.halts(), [Some(MakingHalt::Failed { step })]);
    assert!(s.made()[0].plays, "its piece plays");
    s.h.media.broken_encoders.lock().unwrap().clear();
    let video = s.made()[0].project;
    s.app.continue_batch(video, BudgetConsent::Ask).unwrap();
    s.run();
    assert_eq!(s.made()[0].state, MadeState::Made(MakingGoal::Render));
}

#[test]
fn a_gate_that_blocks_every_file_leaves_it_ready_to_edit_with_the_reason() {
    let s = channel_with(&[Network::YouTube, Network::X]);
    // X takes two minutes and twenty seconds.
    let id = s.app.mark_highlight(s.source, secs(60), secs(240)).unwrap();
    s.app.reword_highlight(id, "A long one", "").unwrap();
    s.start(MakingGoal::Render);
    s.run();
    let made = s.made().remove(0);
    assert_eq!(made.state, MadeState::Made(MakingGoal::Render));
    assert_eq!(made.blocked.len(), 1);
    assert_eq!(made.blocked[0].network, Network::X);
    assert!(matches!(made.blocked[0].gate, Gate::TooLong { .. }));

    let s = channel_with(&[Network::X]);
    s.app.mark_highlight(s.source, secs(60), secs(240)).unwrap();
    s.start(MakingGoal::Posts);
    s.run();
    let made = s.made().remove(0);
    assert_eq!(made.state, MadeState::Halted(MakingHalt::Gates));
    assert_eq!(made.blocked[0].network, Network::X);
    assert_eq!(s.renders(), 0);
    assert!(s.h.text.requests().is_empty());
}

#[test]
fn with_no_account_one_file_is_made_in_the_videos_own_shape() {
    for format in VideoFormat::ALL {
        let s = loose();
        s.read();
        s.keep(1);
        let batch = BatchOptions {
            options: HighlightOptions {
                format,
                frame: HighlightFrame::Blur,
                captions: false,
                ..HighlightOptions::default()
            },
            goal: MakingGoal::Render,
        };
        s.app
            .start_batch(s.source, &batch, false, BudgetConsent::Ask)
            .unwrap();
        s.run();
        assert_eq!(s.halts(), [None], "{format:?}");
        let calls = s.h.media.renders.lock().unwrap();
        assert_eq!(calls.len(), 1);
        assert!(calls[0].plan.captions.is_none());
        let (width, height) = s.app.renders.renders(s.made()[0].project).unwrap()[0]
            .preset
            .dimensions();
        assert_eq!(height > width, format.aspect() == AspectRatio::Vertical);
    }
}

#[test]
fn stopping_keeps_what_is_made_and_goes_on_from_there() {
    let s = channel_with(&[Network::YouTube]);
    s.keep(3);
    s.h.media.render_hold.store(true, Ordering::SeqCst);
    s.start(MakingGoal::Render);
    arriving::wait_until("one renders and all are cut", || {
        s.step();
        let made = s.made();
        let renders = |made: &MadeVideo| matches!(&made.state, MadeState::Working(MakingStep::Render, Some(job)) if job.state() == JobState::Running);
        // A cut plays a moment before its job ends, and one stopped in that
        // moment is made, not stopped.
        let cuts = |made: &MadeVideo| matches!(made.state, MadeState::Working(MakingStep::Cut, _));
        made.iter().any(renders) && made.iter().all(|made| made.plays && !cuts(made))
    });
    s.app.stop_batches(s.source).unwrap();
    assert_eq!(s.going(), 0);
    arriving::wait_until("it stops", || s.quiet());
    s.h.media.render_hold.store(false, Ordering::SeqCst);
    s.step();
    assert!(s.quiet(), "nothing starts by itself");
    for halt in s.halts() {
        assert!(matches!(halt, Some(MakingHalt::Stopped { .. })), "{halt:?}");
    }
    s.app
        .continue_batches(s.source, BudgetConsent::Ask)
        .unwrap();
    s.run();
    assert_eq!(s.halts(), [None; 3]);
    let cut: HashSet<_> = s
        .app
        .jobs()
        .into_iter()
        .filter(|job| job.kind() == JobKind::HighlightMaking)
        .map(|job| job.id())
        .collect();
    assert_eq!(cut.len(), 3, "none was cut twice");
}

#[test]
fn a_source_file_that_went_away_stops_those_not_cut_yet() {
    let s = channel_with(&[Network::YouTube]);
    s.keep(2);
    s.start(MakingGoal::Edit);
    std::fs::remove_file(&s.path).unwrap();
    s.run();
    assert_eq!(s.halts(), [Some(MakingHalt::SourceAway); 2]);
    std::fs::write(&s.path, "a talk").unwrap();
    s.app
        .continue_batches(s.source, BudgetConsent::Ask)
        .unwrap();
    s.run();
    assert_eq!(s.halts(), [None; 2]);
}

#[test]
fn a_first_batch_has_the_opening_line_and_short_pauses_and_a_second_what_was_chosen() {
    for s in [channel_with(&[Network::YouTube]), loose()] {
        s.keep(1);
        let mut first = s.app.batch_options(s.source).unwrap();
        let touches = TouchChoice {
            opening: OpeningLine::Start,
            pauses: true,
            ..TouchChoice::default()
        };
        assert_eq!(first.options.touches, touches);
        let plain = BatchOptions::default();
        assert_eq!(
            HighlightOptions {
                touches: plain.options.touches,
                ..first.options
            },
            plain.options,
            "the rest is as it always was"
        );
        assert_eq!(first.goal, plain.goal);

        // Switched off once, they stay off.
        first.options.touches = TouchChoice::default();
        first.goal = MakingGoal::Edit;
        s.app
            .start_batch(s.source, &first, false, BudgetConsent::Ask)
            .unwrap();
        s.run();
        assert_eq!(s.app.batch_options(s.source).unwrap(), first);
    }
}

#[test]
fn a_first_making_leaves_the_pauses_of_what_was_found_in_the_picture() {
    let s = channel_with(&[Network::YouTube]);
    let said = s.keep(1)[0];
    let mut seen = s.app.highlights.highlight(said).unwrap().unwrap();
    seen.id = HighlightId::new();
    seen.found_in = FoundIn::Picture;
    seen.state = HighlightState::Discarded;
    s.app.highlights.save_highlight(&seen).unwrap();
    let touches = |s: &Setup| s.app.batch_options(s.source).unwrap().options.touches;
    assert!(touches(&s).pauses, "that one is not made");

    seen.state = HighlightState::Kept;
    s.app.highlights.save_highlight(&seen).unwrap();
    assert!(!touches(&s).pauses);
    assert_eq!(touches(&s).opening, OpeningLine::Start);

    let made = |id| {
        let video = s.app.make_highlight(id, false, BudgetConsent::Ask).unwrap();
        s.wait(video);
        s.stage(video).touches
    };
    assert_eq!(made(seen.id), HighlightOptions::first(true).touches);
    assert_eq!(made(said), HighlightOptions::first(false).touches);
}

#[test]
fn the_last_options_come_back_and_named_ones_are_saved_once_per_name() {
    let mut s = channel_with(&[Network::YouTube]);
    s.keep(1);
    let mut batch = s.batch(MakingGoal::Edit);
    batch.options.frame = HighlightFrame::Middle;
    batch.options.captions = false;
    s.app
        .start_batch(s.source, &batch, false, BudgetConsent::Ask)
        .unwrap();
    s.run();
    s.app = s.h.start();
    assert_eq!(s.app.batch_options(s.source).unwrap(), batch);

    let refused = s.app.save_option_set("  ", &batch).unwrap_err();
    assert_eq!(refused.message(), Text::BatchOptionsName);
    let first = s.app.save_option_set(" Quick ", &batch).unwrap();
    batch.goal = MakingGoal::Posts;
    s.app.save_option_set("quick", &batch).unwrap();
    // Accented letters fold too.
    s.app.save_option_set("Edição", &batch).unwrap();
    let accented = s.app.save_option_set("EDIÇÃO", &batch).unwrap();
    s.app.delete_option_set(accented).unwrap();
    let sets = s.app.option_sets().unwrap();
    assert_eq!(sets.len(), 1);
    assert_eq!((sets[0].id, sets[0].batch), (first, batch));
    s.app.delete_option_set(first).unwrap();
    assert!(s.app.option_sets().unwrap().is_empty());
}

#[test]
fn a_video_is_to_watch_until_it_is_cleared_and_plays_the_best_there_is() {
    let s = channel_with(&[Network::YouTube]);
    s.keep(1);
    s.start(MakingGoal::Edit);
    let video = s.made()[0].project;
    assert!(s.app.result_player(video).is_err(), "nothing to play yet");
    s.run();
    let player = s.app.result_player(video).unwrap();
    assert_eq!(player.played, Played::Piece);
    assert_eq!(player.range.length(), secs(30));
    assert_eq!(player.player.position(), player.range.start);

    s.app.set_to_watch(video, false).unwrap();
    assert!(!s.made()[0].to_watch);

    // One made by itself is listed too, with nothing asked of it.
    let single = s.make();
    let made = s.made();
    let by_itself = made.iter().find(|made| made.project == single).unwrap();
    assert_eq!(by_itself.state, MadeState::Made(MakingGoal::Edit));
    assert!(!by_itself.to_watch);
}

#[test]
fn a_video_deleted_while_its_batch_goes_on_leaves_the_rest() {
    let mut s = channel_with(&[Network::YouTube]);
    s.keep(2);
    s.start(MakingGoal::Render);
    let gone = s.made()[0].project;
    let deletion = s
        .app
        .deletion(crate::Removable::Video(gone), "Part 0", true)
        .unwrap();
    deletion.run().unwrap();
    s.run();
    let made = s.made();
    assert_eq!(made.len(), 1);
    assert_eq!(made[0].state, MadeState::Made(MakingGoal::Render));
}

#[test]
fn hearings_that_failed_all_go_on_from_one_press() {
    let s = loose();
    s.keep(3);
    for request in 0..3 {
        s.listener.lose(request);
    }
    s.start(MakingGoal::Edit);
    s.run();
    let step = MakingStep::Cut;
    assert_eq!(s.halts(), [Some(MakingHalt::Failed { step }); 3]);
    assert_eq!(s.listener.asked().len(), 3);
    s.app
        .continue_batches(s.source, BudgetConsent::Ask)
        .unwrap();
    let first = s.made()[0].project;
    assert_eq!(s.stage(first).making, MakingState::Waiting);
    s.run();
    assert_eq!(s.halts(), [None; 3]);
    assert_eq!(s.listener.asked().len(), 6, "each once more, and no more");
}

#[test]
fn an_archived_video_waits_and_leaves_the_others_to_go_on() {
    let s = loose();
    s.keep(3);
    s.start(MakingGoal::Edit);
    let first = s.made()[0].project;
    s.app.archive_video(first).unwrap();
    arriving::wait_until("the others end", || {
        s.step();
        s.going() == 1 && s.quiet()
    });
    assert_eq!(s.made().len(), 2);
    assert_eq!(s.halts(), [None; 2]);
    assert!(s.app.making_job(first).is_none(), "nothing holds the file");
}

#[test]
fn who_hears_is_who_the_user_agreed_to() {
    let mut s = loose();
    s.keep(2);
    s.start(MakingGoal::Edit);
    s.app
        .set_transcription_provider(TranscriptionProvider::Google)
        .unwrap();
    s.run();
    assert_eq!(s.halts(), [None; 2]);
    assert_eq!(s.listener.asked().len(), 2, "ElevenLabs, as the form said");
}

#[test]
fn a_cut_edited_while_it_is_checked_is_checked_again() {
    let s = channel_with(&[Network::YouTube]);
    s.keep(1);
    s.start(MakingGoal::Render);
    let review = std::cell::RefCell::new(None);
    arriving::wait_until("a render is due", || {
        *review.borrow_mut() = s.app.advance_batches(false);
        review.borrow().is_some()
    });
    let review = review.into_inner().unwrap();
    let found = review.checks().run();
    let video = s.made()[0].project;
    let mut editor = s.app.open_editor(video).unwrap();
    editor.seek(secs(5));
    s.app
        .edit(
            &mut editor,
            EditAction::SplitAtPlayhead {
                reach: Duration::ZERO,
            },
        )
        .unwrap();
    s.app.batch_reviewed(review, found);
    assert_eq!(s.going(), 1, "{:?}", s.halts());
    assert_eq!(s.renders(), 0);
    s.run();
    assert_eq!(s.halts(), [None]);
    assert_eq!(s.renders(), 1);
}

#[test]
fn a_step_done_by_hand_lets_the_video_go_on_to_its_goal() {
    let s = channel_with(&[Network::YouTube]);
    s.keep(1);
    s.h.media.broken_encoders.lock().unwrap().extend([
        bardo_media::ffmpeg::VideoEncoder::OpenH264,
        bardo_media::ffmpeg::VideoEncoder::Kvazaar,
    ]);
    s.start(MakingGoal::Posts);
    s.run();
    assert!(s.made()[0].can_go_on);
    // Tried again from Jobs, not from the batch.
    s.h.media.broken_encoders.lock().unwrap().clear();
    let video = s.made()[0].project;
    let job = s.app.latest_render_job(video).unwrap();
    s.app.retry_job(job.id()).unwrap();
    arriving::ended(&s.app, job.id());
    s.step();
    let made = s.made().remove(0);
    assert_eq!(made.state, MadeState::Made(MakingGoal::Render));
    assert!(made.can_go_on, "its posts are still to write");
    assert_eq!(s.app.batch_halt(video).unwrap(), None);
    assert!(s.h.text.requests().is_empty(), "nothing by itself");
    let renders = s.renders();
    s.answer_posts();
    s.app.continue_batch(video, BudgetConsent::Ask).unwrap();
    s.run();
    let made = s.made().remove(0);
    assert_eq!(made.state, MadeState::Made(MakingGoal::Posts));
    assert!(!made.can_go_on);
    assert_eq!(s.renders(), renders, "the render that is there is kept");
}

#[test]
fn stopped_and_taken_on_at_once_nothing_is_lost() {
    let s = channel_with(&[Network::YouTube]);
    s.keep(1);
    s.h.media.render_hold.store(true, Ordering::SeqCst);
    s.start(MakingGoal::Render);
    let running = |s: &Setup| matches!(&s.made()[0].state, MadeState::Working(MakingStep::Render, Some(job)) if job.state() == JobState::Running);
    arriving::wait_until("it renders", || {
        s.step();
        running(&s)
    });
    s.app.stop_batches(s.source).unwrap();
    s.app
        .continue_batches(s.source, BudgetConsent::Ask)
        .unwrap();
    s.h.media.render_hold.store(false, Ordering::SeqCst);
    s.run();
    assert_eq!(s.halts(), [None]);
    assert_eq!(s.made()[0].state, MadeState::Made(MakingGoal::Render));
}

#[test]
fn a_network_left_out_is_still_said_after_the_posts_are_tried_again() {
    let s = channel_with(&[Network::YouTube, Network::X]);
    s.app.mark_highlight(s.source, secs(60), secs(240)).unwrap();
    s.start(MakingGoal::Posts);
    // No answer is ready: the posts fail.
    s.run();
    assert!(s.made()[0].can_go_on);
    s.answer_posts();
    s.app
        .continue_batches(s.source, BudgetConsent::Ask)
        .unwrap();
    s.run();
    let made = s.made().remove(0);
    assert_eq!(made.state, MadeState::Made(MakingGoal::Posts));
    assert_eq!(made.blocked[0].network, Network::X);
}

#[test]
fn a_wide_video_looks_for_nobody() {
    let s = channel_with(&[Network::YouTube]);
    s.keep(1);
    let mut batch = s.batch(MakingGoal::Edit);
    batch.options.format = VideoFormat::Long;
    s.app
        .start_batch(s.source, &batch, false, BudgetConsent::Ask)
        .unwrap();
    let video = s.made()[0].project;
    let video = s.app.highlight_videos.highlight_video(video).unwrap();
    assert_eq!(video.unwrap().frame, HighlightFrame::Middle);
}

#[test]
fn a_video_on_its_way_out_waits_and_the_others_render() {
    let s = channel_with(&[Network::YouTube]);
    s.keep(2);
    s.start(MakingGoal::Render);
    let first = s.made()[0].project;
    let mut export = Job::new(
        s.app.profile.id,
        JobKind::Export,
        format!(r#"{{"project":"{first}"}}"#),
    );
    let jobs: &dyn bardo_domain::JobRepository = &*s.h.db;
    jobs.save(&export).unwrap();
    // Another copy of Bardo is at it.
    let now = SystemTime::now();
    assert!(jobs.lease(export.id(), now, now + secs(600)).unwrap());
    // This copy sees it once it looks again, however soon the cuts are done.
    arriving::wait_until("the export is seen", || s.app.export_job(first).is_some());
    arriving::wait_until("the other ends", || {
        s.step();
        s.going() == 1 && s.quiet_but(export.id())
    });
    assert_eq!(s.renders(), 1);
    assert_eq!(s.halts(), [None; 2]);
    assert!(s.app.latest_render_job(first).is_none());
    export.cancel().unwrap();
    jobs.save(&export).unwrap();
    s.run();
    assert_eq!(s.renders(), 2);
}
