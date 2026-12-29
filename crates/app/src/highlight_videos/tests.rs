//! A highlight as a video, from the file to the post: made in a channel and
//! outside any project, heard where nobody had read it, cut, rendered and
//! posted, crediting its source where the user left the credit on.

use std::path::PathBuf;

use bardo_domain::{
    BatchOptions, CostRepository, CreditField, HighlightMakingRepository, Network,
    NetworkAccountDraft, OnScreenCredit, Placement, ReadWord, ReadingPart, ReadingRepository,
    TokenUsage, TranscriptionExtras, VideoMetadataDraft,
};
use bardo_media::ffmpeg::{CreditPlace, RenderPlan};

use super::*;
use crate::ad_angles::testing::channel;
use crate::readings::tests::Listener;
use crate::render::tests::{account, checked, render_all};
use crate::scenes::tests::{Harness, done};
use crate::source_videos::tests::{Videos, add, project, secs};
use crate::stage_videos::tests::{own_plan, plays_what_was_rendered};
use crate::testing::arriving;
use crate::{ExportTarget, NextStep, Removable, Stage, StageState, StepKind};

pub(crate) struct Setup {
    pub(crate) h: Harness,
    pub(crate) app: Bardo,
    pub(crate) listener: Arc<Listener>,
    files: Videos,
    pub(crate) path: PathBuf,
    pub(crate) source: SourceVideoId,
}

/// Bardo with the ten-minute talk *Money, honestly* by Ana as a source,
/// after `open` opened where it goes.
fn setup(open: impl FnOnce(&Bardo)) -> Setup {
    let listener = Arc::new(Listener::default());
    let mut h = Harness::new();
    h.transcribers = Some(vec![Arc::clone(&listener) as _]);
    *h.text.usage.lock().unwrap() = TokenUsage {
        input_tokens: 2_000,
        output_tokens: 600,
        cached_input_tokens: 0,
    };
    let mut app = h.start();
    open(&app);
    let files = Videos::new();
    let path = files.file(&h, "raw-export-17.mp4", "a talk", 600);
    let source = add(&mut app, &path);
    let mut s = Setup {
        h,
        app,
        listener,
        files,
        path,
        source,
    };
    s.credit(
        "@ana",
        "Money, honestly",
        "https://www.youtube.com/watch?v=abcdefghijk",
    );
    s
}

pub(crate) fn in_a_channel() -> Setup {
    setup(|app| {
        project(app, "Space");
        channel(app);
    })
}

pub(crate) fn loose() -> Setup {
    setup(|app| app.open_loose_videos().unwrap())
}

impl Setup {
    /// Types the source's credit.
    fn credit(&mut self, author: &str, title: &str, address: &str) {
        let mut form = self.app.source_video_form(self.source).unwrap();
        form.type_credit(CreditField::Author, author);
        form.type_credit(CreditField::Title, title);
        form.type_credit(CreditField::Address, address);
        self.app.save_source_video(&form).unwrap();
    }

    /// Everything said in the source, a word a second.
    pub(crate) fn read(&self) {
        let source = self.app.own_source(self.source).unwrap();
        let range = SourceRange {
            start: Duration::ZERO,
            end: secs(600),
        };
        let words = (0..600)
            .map(|at| ReadWord {
                text: format!("word{at}"),
                start: secs(at),
                end: secs(at + 1),
                speaker: Some(1),
            })
            .collect();
        let part = ReadingPart {
            range,
            provider: bardo_domain::Provider::ElevenLabs,
            model: "scribe_v2".into(),
            told: TranscriptionExtras::default(),
            words,
            sounds: Vec::new(),
        };
        self.h
            .db
            .save_reading_part(source.owner, &source.file.fingerprint, &part)
            .unwrap();
    }

    /// Half a minute of it, marked by hand and named.
    pub(crate) fn marked(&self) -> HighlightId {
        let id = self
            .app
            .mark_highlight(self.source, secs(60), secs(90))
            .unwrap();
        self.app
            .reword_highlight(id, "Nobody saves first", "Nobody saves first?")
            .unwrap();
        id
    }

    /// A video of a highlight, plain: its channel remembers a batch with no
    /// extras, so that a test sees only those it switches on.
    pub(crate) fn make(&self) -> VideoProjectId {
        let source = self.app.own_source(self.source).unwrap();
        let channel = self.app.highlight_channel(&source).unwrap();
        self.h
            .db
            .save_last_options(
                self.app.profile.id,
                channel.map(|channel| channel.id),
                &BatchOptions::default(),
            )
            .unwrap();
        let video = self
            .app
            .make_highlight(self.marked(), false, BudgetConsent::Ask)
            .unwrap();
        self.wait(video);
        assert_eq!(self.stage(video).making, MakingState::Ready);
        video
    }

    pub(crate) fn wait(&self, video: VideoProjectId) -> Job {
        arriving::ended(&self.app, self.app.making_job(video).unwrap().id())
    }

    pub(crate) fn stage(&self, video: VideoProjectId) -> HighlightStage {
        self.app.highlight_stage(video).unwrap().unwrap()
    }

    pub(crate) fn project(&self, video: VideoProjectId) -> VideoProject {
        self.app.themes.project(video).unwrap().unwrap()
    }

    fn places(&self, video: VideoProjectId, change: impl FnOnce(&mut CreditPlaces)) {
        let mut places = self.stage(video).video.places;
        change(&mut places);
        self.app.set_highlight_credit(video, None, places).unwrap();
    }

    /// The stages, each with where it stands.
    pub(crate) fn stages(&self, video: VideoProjectId) -> Vec<(Stage, StageState)> {
        self.app
            .stages_of(video)
            .unwrap()
            .0
            .iter()
            .map(|status| (status.stage, status.state))
            .collect()
    }

    fn next(&self, video: VideoProjectId) -> StepKind {
        match self.app.video_progress(video).unwrap().next {
            NextStep::Do(action) => action.step,
            other => panic!("{other:?}"),
        }
    }

    /// Writes the posts of every network the video exports for.
    pub(crate) fn write_posts(&self, video: VideoProjectId) {
        self.answer_posts();
        done(
            &self.app,
            self.app
                .generate_metadata(video, BudgetConsent::Ask)
                .unwrap(),
        );
    }

    /// Queues an answer with the posts of every network.
    pub(crate) fn answer_posts(&self) {
        let posts: Vec<_> = Network::ALL
            .iter()
            .map(|network| {
                serde_json::json!({
                    "network": network.code(),
                    "title": if network.metadata_rules().title.is_some() { "Nobody saves first" } else { "" },
                    "description": "She says it plainly.",
                    "tags": ["money"],
                })
            })
            .collect();
        let answer = serde_json::json!({ "posts": posts }).to_string();
        self.h.text.answers.lock().unwrap().push(answer);
    }

    pub(crate) fn target(&self, video: VideoProjectId, network: Network) -> ExportTarget {
        self.app
            .export_view(video)
            .unwrap()
            .targets
            .into_iter()
            .find(|target| target.network == network)
            .unwrap()
    }

    pub(crate) fn post(&self, video: VideoProjectId, network: Network) -> String {
        self.target(video, network).post().unwrap().text.unwrap()
    }

    /// What the last render for `network` was made of.
    pub(crate) fn rendered(&self, network: Network) -> RenderPlan {
        self.h
            .media
            .renders
            .lock()
            .unwrap()
            .iter()
            .rev()
            .find(|call| call.destination.to_string_lossy().contains(network.code()))
            .unwrap()
            .plan
            .clone()
    }
}

/// What a render says over its picture of the source, and for how long.
fn over(plan: &RenderPlan) -> Vec<(String, Duration)> {
    plan.credits
        .iter()
        .filter(|credit| credit.place == CreditPlace::Source)
        .map(|credit| (credit.lines.join("\n"), credit.duration))
        .collect()
}

fn ends_on_a_card(plan: &RenderPlan) -> bool {
    plan.credits
        .iter()
        .any(|credit| credit.place == CreditPlace::Page)
}

const CREDIT: &str = "“Money, honestly” by ana · https://www.youtube.com/watch?v=abcdefghijk";

#[test]
fn a_file_becomes_a_vertical_video_with_captions_a_credit_and_posts_outside_any_project() {
    let mut s = loose();
    let highlight = s.marked();
    let plan = s.app.making_plan(highlight).unwrap();
    // Nobody read it: hearing its half minute is what it would cost.
    assert_eq!(plan.unread, secs(30));
    assert!(!plan.estimate.total().is_zero());
    assert!(!plan.missing_key);
    assert!(s.listener.asked().is_empty());

    let video = s
        .app
        .make_highlight(highlight, true, BudgetConsent::Ask)
        .unwrap();
    s.wait(video);
    // The stretch alone was sent, once, and is counted for the video.
    assert_eq!(s.listener.asked(), [(60, 90)]);
    let costs = s.h.db.project_costs(video).unwrap();
    assert_eq!(costs.len(), 1);

    let stage = s.stage(video);
    assert_eq!(stage.making, MakingState::Ready);
    assert_eq!(stage.title, "Nobody saves first");
    assert_eq!(stage.source, Some(s.source));
    assert!(!stage.words.is_empty());
    assert_eq!(stage.video.credit.author, "@ana");
    let project = s.project(video);
    assert!(project.is_highlight() && project.is_loose());
    assert_eq!(
        s.stages(video),
        [
            (Stage::Highlight, StageState::Done),
            (Stage::Edit, StageState::Open),
            (Stage::Render, StageState::Open),
            (Stage::Publish, StageState::Locked),
        ]
    );
    assert_eq!(s.next(video), StepKind::Render);
    let listed = &s.app.video_list(false).unwrap()[0];
    assert!(listed.is_highlight && !listed.is_ad);
    assert_eq!(listed.picture.as_ref().unwrap().1, Some(secs(24) - secs(4)));

    // From here on neither the source nor its file is needed.
    std::fs::remove_file(&s.path).unwrap();
    s.app.remove_source_video(s.source).unwrap();
    let stage = s.stage(video);
    assert_eq!((stage.source, stage.making), (None, MakingState::Ready));
    assert!(!stage.source_there && !stage.file_away);
    assert_eq!(stage.video.credit.title, "Money, honestly");
    assert!(!stage.words.is_empty());

    render_all(&s.app, video);
    let plan = s.rendered(Network::YouTube);
    // Nobody made a batch here: it has a first one's opening line, and its
    // pauses are shortened.
    assert_eq!(stage.touches, HighlightOptions::first(false).touches);
    assert!(plan.duration() < secs(29), "{:?}", plan.duration());
    assert!(plan.captions.is_some(), "captions are on by default");
    let opening: Vec<_> = (plan.credits.iter())
        .filter(|credit| credit.place == CreditPlace::Opening)
        .map(|credit| (credit.lines.join(" "), credit.duration))
        .collect();
    assert_eq!(opening, [("Nobody saves first?".to_owned(), secs(3))]);
    // What is left is shorter than the credit's 5 seconds.
    assert_eq!(over(&plan), [("Video: @ana".to_owned(), plan.duration())]);
    // The editor shows it where the file will have it.
    let editor = s.app.open_editor(video).unwrap();
    assert_eq!(over(&editor.preview_plan().unwrap()), over(&plan));
    // On screen it is a place already: TikTok and Kick need no card.
    for network in Network::ALL {
        assert!(!ends_on_a_card(&s.rendered(network)), "{network}");
    }

    assert_eq!(s.next(video), StepKind::Export);
    s.write_posts(video);
    let sent = s.h.text.requests().pop().unwrap();
    for part in [
        "Money, honestly, by @ana",
        "Nobody saves first?",
        "<transcript>",
    ] {
        assert!(sent.prompt.contains(part), "{part}: {}", sent.prompt);
    }
    assert!(!sent.prompt.contains("raw-export"), "{}", sent.prompt);
    assert!(sent.instructions.ends_with(POST_RULES));
    for network in Network::ALL {
        let target = s.target(video, network);
        assert_eq!(target.block(), None, "{network}");
        assert_ne!(target.placement(), Placement::Missing);
    }
    assert!(s.post(video, Network::YouTube).contains(CREDIT));
    let view = s.app.export_view(video).unwrap();
    assert!(!view.disclosure);
    assert_eq!(view.reuse, None);

    // Bardo closed and opened again.
    s.app = s.h.start();
    s.app.open_loose_videos().unwrap();
    assert_eq!(s.stage(video).making, MakingState::Ready);
}

#[test]
fn a_highlight_of_a_channel_is_its_video_and_one_is_made_of_each() {
    let mut s = in_a_channel();
    s.read();
    let highlight = s.marked();
    assert_eq!(s.app.making_plan(highlight).unwrap().unread, Duration::ZERO);
    let video = s
        .app
        .make_highlight(highlight, true, BudgetConsent::Ask)
        .unwrap();
    s.wait(video);
    // All of it was read: nothing is heard again.
    assert!(s.listener.asked().is_empty());
    let channel = s.app.channels().unwrap().remove(0);
    let project = s.project(video);
    assert_eq!(project.channel, Some(channel.id));
    assert!(s.stage(video).words.starts_with("word60 word61"));

    let view = s.app.source_highlights(s.source).unwrap();
    assert_eq!(view.video_of(highlight), Some(video));
    // It is the video's to change now.
    for refused in [
        s.app
            .make_highlight(highlight, false, BudgetConsent::Ask)
            .map(drop),
        s.app.decide_highlight(highlight, HighlightState::Discarded),
        s.app.reword_highlight(highlight, "Other", "").map(drop),
    ] {
        assert!(matches!(refused, Err(HighlightError::Made)), "{refused:?}");
    }
    // No idea of the channel's: the themes do not list it.
    let themes = s.app.themes(channel.id, None, None).unwrap();
    assert!(themes.projects.iter().all(|listed| listed.id != video));
    // Nothing is left to write, voice or draw.
    let production = s.app.production(video).unwrap();
    assert!(production.total(production.mode).unwrap().is_zero());

    // Without the video the highlight is one to make again.
    let deletion = s
        .app
        .deletion(Removable::Video(video), "Nobody saves first", true)
        .unwrap();
    deletion.run().unwrap();
    let view = s.app.source_highlights(s.source).unwrap();
    assert_eq!(view.video_of(highlight), None);
    assert!(s.app.making_plan(highlight).is_ok());
}

#[test]
fn what_stands_in_the_way_is_said_before_a_video_is_there() {
    let mut s = setup(|app| {
        project(app, "Space");
    });
    let highlight = s.marked();
    let refused = |s: &Setup, hear: bool| {
        s.app
            .make_highlight(highlight, hear, BudgetConsent::Ask)
            .unwrap_err()
            .message()
    };
    // The source of a project says whose video it will be.
    assert_eq!(refused(&s, false), Text::HighlightNoChannel);
    channel(&s.app);
    let mut form = s.app.source_video_form(s.source).unwrap();
    form.channel = Some(s.app.channels().unwrap()[0].id);
    s.app.save_source_video(&form).unwrap();

    s.app
        .decide_highlight(highlight, HighlightState::Discarded)
        .unwrap();
    assert_eq!(refused(&s, false), Text::HighlightNotKept);
    s.app
        .decide_highlight(highlight, HighlightState::Kept)
        .unwrap();

    s.app
        .remove_provider_key(bardo_domain::Provider::ElevenLabs)
        .unwrap();
    assert!(s.app.making_plan(highlight).unwrap().missing_key);
    assert_eq!(refused(&s, true), Text::ReadingMissingElevenLabs);
    std::fs::remove_file(&s.path).unwrap();
    assert_eq!(refused(&s, false), Text::ReadingFileMissing);
    assert!(s.app.video_list(false).unwrap().is_empty());

    // Without hearing it the video is made all the same, with no captions.
    s.files.file(&s.h, "raw-export-17.mp4", "a talk", 600);
    let video = s
        .app
        .make_highlight(highlight, false, BudgetConsent::Ask)
        .unwrap();
    s.wait(video);
    assert_eq!(s.stage(video).making, MakingState::Ready);
    assert!(s.stage(video).words.is_empty());
    assert!(s.listener.asked().is_empty());
}

#[test]
fn a_highlight_not_cut_says_why_and_is_cut_later_without_paying_again() {
    let s = loose();
    let highlight = s.marked();
    s.listener.hold(true);
    let video = s
        .app
        .make_highlight(highlight, true, BudgetConsent::Ask)
        .unwrap();
    arriving::wait_until("it is hearing", || !s.listener.asked().is_empty());
    s.h.media
        .failing
        .lock()
        .unwrap()
        .push("raw-export-17.mp4".into());
    s.listener.hold(false);
    s.wait(video);
    let failed = match s.stage(video).making {
        MakingState::Unfinished(Some(job)) => job,
        other => panic!("{other:?}"),
    };
    assert_eq!(failed.failure().unwrap().kind, JobFailureKind::Media);
    let stages = s.stages(video);
    assert_eq!(stages[0], (Stage::Highlight, StageState::Attention));
    assert_eq!(stages[1], (Stage::Edit, StageState::Locked));
    assert_eq!(s.next(video), StepKind::CutHighlight);
    let heard = s.listener.asked();
    s.h.media.failing.lock().unwrap().clear();

    // Another file where the source's was.
    std::fs::write(&s.path, "another talk").unwrap();
    s.app.continue_making(video, BudgetConsent::Ask).unwrap();
    let failed = s.wait(video);
    assert_eq!(
        making_failure(failed.failure().unwrap()),
        Text::HighlightOtherFile
    );
    std::fs::remove_file(&s.path).unwrap();
    s.app.continue_making(video, BudgetConsent::Ask).unwrap();
    let failed = s.wait(video);
    let failure = failed.failure().unwrap();
    assert_eq!(making_failure(failure), Text::HighlightFileAway);
    assert!(!failure.detail.contains("raw-export"));
    // The source is there without its file: that is what to put right.
    let stage = s.stage(video);
    assert!(stage.source_there && stage.file_away);

    std::fs::write(&s.path, "a talk").unwrap();
    s.app.continue_making(video, BudgetConsent::Ask).unwrap();
    s.wait(video);
    assert_eq!(s.stage(video).making, MakingState::Ready);
    assert!(!s.stage(video).words.is_empty());
    assert_eq!(s.listener.asked(), heard, "what was heard is kept");
}

#[test]
fn a_corrected_author_reaches_the_videos_that_follow_the_source() {
    let mut s = loose();
    s.read();
    let follows = s.make();
    let own = s.make();
    let mine = VideoCredit {
        author: "Ana Lima".into(),
        ..s.stage(own).video.credit
    };
    s.app
        .set_highlight_credit(own, Some(mine.clone()), CreditPlaces::default())
        .unwrap();
    for video in [follows, own] {
        render_all(&s.app, video);
        s.write_posts(video);
        let outdated = s.app.render_summary(video).unwrap().outdated;
        assert_eq!(outdated, 0);
    }

    s.credit("@anasmoney", "Money, honestly", "");
    assert_eq!(s.stage(follows).video.credit.author, "@anasmoney");
    assert_eq!(s.stage(own).video.credit, mine);
    // It is over the picture, so the files are out of date; the posts are
    // composed with it at once.
    assert!(s.app.render_summary(follows).unwrap().outdated > 0);
    assert_eq!(s.app.render_summary(own).unwrap().outdated, 0);
    assert!(s.post(follows, Network::YouTube).contains("by anasmoney"));
    assert!(s.post(own, Network::YouTube).contains("by Ana Lima"));

    // Back to the source's.
    s.app
        .set_highlight_credit(own, None, CreditPlaces::default())
        .unwrap();
    assert_eq!(s.stage(own).video.credit.author, "@anasmoney");
}

#[test]
fn every_place_of_the_credit_is_the_users_to_switch() {
    let s = loose();
    s.read();
    let video = s.make();
    // In the text alone, where TikTok and Kick have none to hold it: the
    // card stands in, as for everything else that is credited.
    s.places(video, |places| places.on_screen = OnScreenCredit::Off);
    render_all(&s.app, video);
    s.write_posts(video);
    plays_what_was_rendered(&s.app, video, |network| s.rendered(network));
    assert!(!ends_on_a_card(&own_plan(&s.app, video)));
    assert!(over(&s.rendered(Network::YouTube)).is_empty());
    assert!(!ends_on_a_card(&s.rendered(Network::YouTube)));
    assert!(ends_on_a_card(&s.rendered(Network::TikTok)));
    assert_eq!(
        s.target(video, Network::TikTok).placement(),
        Placement::Card
    );

    // The card where the user asked for one, and in the text all the same.
    s.places(video, |places| {
        places.on_screen = OnScreenCredit::Throughout;
        places.card = true;
    });
    render_all(&s.app, video);
    let plan = s.rendered(Network::YouTube);
    let card = checked(&s.app, video).targets[0].card.unwrap();
    assert_eq!(over(&plan)[0].1 + card.length, plan.duration());
    assert!(ends_on_a_card(&plan));
    // Its own stage plays it so (#905).
    plays_what_was_rendered(&s.app, video, |network| s.rendered(network));
    assert_eq!(own_plan(&s.app, video).credits, plan.credits);
    assert!(s.post(video, Network::YouTube).contains(CREDIT));

    // Nowhere: nothing asks for it and nothing is refused.
    s.places(video, |places| {
        *places = CreditPlaces {
            in_text: false,
            on_screen: OnScreenCredit::Off,
            card: false,
        };
    });
    assert!(s.app.render_summary(video).unwrap().current == 0);
    render_all(&s.app, video);
    for network in Network::ALL {
        let plan = s.rendered(network);
        assert!(over(&plan).is_empty() && !ends_on_a_card(&plan));
        let target = s.target(video, network);
        assert_eq!(target.placement(), Placement::None, "{network}");
        assert_eq!(target.block(), None);
        assert!(
            !target
                .post()
                .unwrap()
                .text
                .unwrap_or_default()
                .contains("Money")
        );
    }
}

#[test]
fn a_long_post_on_x_leaves_the_credit_to_the_screen() {
    let s = in_a_channel();
    s.read();
    let video = s.make();
    account(
        &s.app,
        &s.project(video),
        Network::X,
        NetworkAccountDraft::default(),
    );
    render_all(&s.app, video);
    s.write_posts(video);
    assert_eq!(s.target(video, Network::X).placement(), Placement::Text);
    s.app
        .edit_metadata(
            video,
            Network::X,
            VideoMetadataDraft {
                title: String::new(),
                description: "a".repeat(250),
                tags: Vec::new(),
            },
        )
        .unwrap();
    let target = s.target(video, Network::X);
    assert_eq!(target.placement(), Placement::OnScreen);
    assert_eq!(target.block(), None);
    assert!(!s.post(video, Network::X).contains("Money"));
}

#[test]
fn a_making_stopped_while_it_hears_is_continued_from_where_it_was() {
    let s = loose();
    let highlight = s.marked();
    s.listener.hold(true);
    let video = s
        .app
        .make_highlight(highlight, true, BudgetConsent::Ask)
        .unwrap();
    let job = s.app.making_job(video).unwrap().id();
    arriving::wait_until("it is hearing", || !s.listener.asked().is_empty());
    assert_eq!(s.stages(video)[0], (Stage::Highlight, StageState::Working));
    // The source says it is being read, and is not read twice at once.
    assert!(s.app.read_source(s.source, BudgetConsent::Ask).is_err());
    s.app.cancel_job(job).unwrap();
    assert_eq!(s.stage(video).making, MakingState::Stopping);
    assert!(s.app.continue_making(video, BudgetConsent::Ask).is_err());
    s.listener.hold(false);
    arriving::ended(&s.app, job);
    assert!(matches!(
        s.stage(video).making,
        MakingState::Unfinished(Some(_))
    ));
    s.app.continue_making(video, BudgetConsent::Ask).unwrap();
    s.wait(video);
    assert_eq!(s.stage(video).making, MakingState::Ready);
    // The answer already on its way was kept.
    assert_eq!(s.listener.asked().len(), 1);
}

#[test]
fn a_long_highlights_youtube_post_asks_for_no_stage_it_does_not_have() {
    let s = in_a_channel();
    s.read();
    let video = s.make();
    s.wait(video);
    s.app
        .set_project_format(video, Some(VideoFormat::Long))
        .unwrap();

    let chapters = s.app.chapters(video).unwrap();
    assert!(chapters.long);
    assert_eq!(
        chapters.why_not_written(),
        Some(Text::ChaptersHighlightNote)
    );
    // What the card offers instead works: times typed in the description
    // reach the post, each on its line.
    account(
        &s.app,
        &s.project(video),
        Network::YouTube,
        NetworkAccountDraft::default(),
    );
    s.write_posts(video);
    let times = "0:00 Opening\n0:10 The jar\n0:20 What is left";
    let mut draft = s.target(video, Network::YouTube).metadata.unwrap().draft();
    draft.description = format!("She says it plainly.\n\n{times}");
    s.app.edit_metadata(video, Network::YouTube, draft).unwrap();
    assert!(s.post(video, Network::YouTube).contains(times));

    let thumbnail = s.app.thumbnail(video).unwrap();
    assert!(thumbnail.long && thumbnail.backgrounds.is_empty());
    assert_eq!(
        [
            Some(thumbnail.no_backgrounds()),
            thumbnail.background_hint()
        ],
        [Some(Text::ThumbnailBackgroundsEmptyHighlight), None,]
    );
    // What the thumbnail offers instead works: a prompt typed by hand draws
    // a background, and the thumbnail takes it.
    let mut edit = crate::ThumbnailEdit::of(&thumbnail.thumbnail);
    edit.prompt = "A glass jar of coins on a kitchen table".into();
    s.app.edit_thumbnail(video, edit).unwrap();
    done(
        &s.app,
        s.app
            .draw_thumbnail_background(video, BudgetConsent::Ask)
            .unwrap(),
    );
    let thumbnail = s.app.thumbnail(video).unwrap();
    assert_eq!(thumbnail.backgrounds.len(), 1);
    assert_eq!(
        thumbnail.background_hint(),
        Some(Text::ThumbnailBackgroundHintHighlight)
    );
    assert!(thumbnail.background().is_some());

    // Another long video has both stages, and is sent to them.
    let scripted = crate::scenes::tests::project(&s.app).id;
    assert_eq!(
        s.app.chapters(scripted).unwrap().why_not_written(),
        Some(Text::ChaptersNoNarration)
    );
    let thumbnail = s.app.thumbnail(scripted).unwrap();
    assert_eq!(
        [
            Some(thumbnail.no_backgrounds()),
            thumbnail.background_hint()
        ],
        [
            Some(Text::ThumbnailBackgroundsEmpty),
            Some(Text::ThumbnailBackgroundHint),
        ]
    );
}
