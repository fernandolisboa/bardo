use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::{Duration, SystemTime};

use bardo_domain::{
    CopyKind, CostPurpose, CostRepository, JobFailureKind, JobState, LearnedStyle,
    LearnedStyleDraft, LibraryItem, Metered, Money, ProjectColor, ProjectDraft, ProjectId,
    Provider, ProviderFile, StagedSource, StyleField, StyleSection, YouTubeVideo,
};
use bardo_media::ffmpeg::{AudioStream, MediaInfo, VideoStream};

use super::boards::BoardView;
use super::testing::FakeAnalyst;
use super::*;
use crate::LearnedStyleError;
use crate::costs::tests::{lost_answer, only_cost};
use crate::scenes::tests::{Harness, done, wait_done};
use crate::testing::arriving;

fn secs(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

fn style_draft(name: &str) -> LearnedStyleDraft {
    let mut draft = LearnedStyleDraft {
        name: name.into(),
        ..LearnedStyleDraft::default()
    };
    *draft.section_mut(StyleSection::Pacing) = "Scenes of four to six seconds.".into();
    draft
}

fn project(app: &Bardo, name: &str) -> ProjectId {
    app.create_project(ProjectDraft {
        name: name.into(),
        color: ProjectColor::Teal,
    })
    .unwrap()
    .id
}

fn style(app: &Bardo) -> LearnedStyle {
    app.create_learned_style(None, style_draft("Quiet explainer"))
        .unwrap()
}

/// Video files on this computer, removed with the folder they are in.
struct Videos(tempfile::TempDir);

impl Videos {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }

    /// A file `seconds` long that the sidecar reads as a video.
    fn file(&self, h: &Harness, name: &str, seconds: u64) -> PathBuf {
        let path = self.0.path().join(name);
        std::fs::write(&path, name).unwrap();
        h.media.reference_videos.lock().unwrap().insert(
            path.clone(),
            MediaInfo {
                duration: secs(seconds),
                video: Some(VideoStream {
                    codec: "h264".into(),
                    width: 1920,
                    height: 1080,
                    frame_rate: (30, 1),
                }),
                audio: Some(AudioStream {
                    codec: "aac".into(),
                    sample_rate: 48_000,
                    channels: 2,
                }),
            },
        );
        path
    }
}

fn draft(path: &Path) -> ReferenceVideoDraft {
    ReferenceVideoDraft {
        input: ReferenceInput::File(path.to_owned()),
        label: String::new(),
        start: Duration::ZERO,
        confirmed: true,
        board: false,
    }
}

fn add(app: &Bardo, style: LearnedStyleId, path: &Path) -> JobId {
    app.add_reference_video(style, &draft(path), BudgetConsent::Ask)
        .unwrap()
}

fn videos(app: &Bardo, style: LearnedStyleId) -> Vec<ReferenceVideoView> {
    app.style_learning(style).unwrap().videos
}

fn listed(app: &Bardo) -> Vec<String> {
    app.provider_files
        .provider_files(app.profile().id)
        .unwrap()
        .into_iter()
        .map(|file| file.staged.name)
        .collect()
}

/// Where every analysis copy was written; none is there any more, and
/// neither is its folder.
fn copies_are_gone(h: &Harness) -> usize {
    let copies = h.media.analysis_copies.lock().unwrap().clone();
    for (_, _, _, copy) in &copies {
        assert!(!copy.exists(), "{} is still there", copy.display());
        assert!(
            !copy.parent().unwrap().exists(),
            "its folder is still there"
        );
    }
    copies.len()
}

#[test]
fn a_file_is_analysed_and_its_analysis_measures_and_moments_are_kept() {
    let h = Harness::new();
    let app = h.start();
    let files = Videos::new();
    let space = project(&app, "Space");
    let style = app
        .create_learned_style(Some(space), style_draft("Quiet explainer"))
        .unwrap();
    let path = files.file(&h, "holiday-in-lisbon.mp4", 95);
    *h.media.shot_changes.lock().unwrap() = vec![secs(10), secs(30)];
    *h.media.excerpt_loudness.lock().unwrap() = Some(-14.26);

    let job = app
        .add_reference_video(
            style.id,
            &ReferenceVideoDraft {
                label: "The one about clips".into(),
                start: secs(30),
                ..draft(&path)
            },
            BudgetConsent::Ask,
        )
        .unwrap();
    done(&app, job);

    let view = app.style_learning(style.id).unwrap();
    assert!(!view.busy && view.can_add && view.waiting.is_none());
    let [shown] = &view.videos[..] else {
        panic!("one reference video: {:?}", view.videos);
    };
    assert_eq!(shown.state, ReferenceVideoState::Analysed);
    let video = &shown.video;
    assert_eq!(video.label(), "The one about clips");
    assert_eq!(video.file_name, "holiday-in-lisbon.mp4");
    assert_eq!((video.length, video.excerpt.start), (secs(95), secs(30)));
    assert_eq!(video.excerpt.length, secs(65));
    // Where the file was is forgotten with the analysis.
    assert_eq!(video.source, None);
    let analysed = video.analysed.as_ref().unwrap();
    assert_eq!(analysed.model, FakeAnalyst::MODEL);
    let analysis = &analysed.analysis;
    assert_eq!(
        analysis.observation(StyleSection::Music),
        "Sparse piano under the voice, dropping out at each reveal."
    );
    assert_eq!(analysis.subject(), "How the paper clip got its shape.");
    assert_eq!(analysis.names(), ["Gem Office Supplies"]);
    assert_eq!(analysis.music_share(), Some(70));
    // A moment is kept at its time in the video, not in the excerpt.
    let moments: Vec<_> = analysis.moments().iter().map(|moment| moment.at).collect();
    assert_eq!(moments, [secs(35), secs(72)]);
    // Measured by the sidecar on the excerpt of the file itself.
    let measures = video.measures.unwrap();
    assert_eq!((measures.measured, measures.shots), (secs(65), 3));
    assert_eq!(measures.median_shot, secs(20));
    assert_eq!(measures.loudness_tenths, Some(-143));

    // The copy is the excerpt alone, staged and read from its own start.
    let copies = h.media.analysis_copies.lock().unwrap().clone();
    assert_eq!(copies.len(), 1);
    assert_eq!(
        (&copies[0].0, copies[0].1, copies[0].2),
        (&path, secs(30), secs(65))
    );
    let staged = h.analyst.staged.lock().unwrap().clone();
    assert_eq!(staged.len(), 1);
    assert_eq!(staged[0].1, b"analysis copy");
    let [request] = &h.analyst.requests()[..] else {
        panic!("one analysis");
    };
    assert_eq!(request.source, AnalysisSource::Staged(staged[0].0.clone()));
    assert_eq!(request.excerpt.start, Duration::ZERO);
    assert_eq!(request.excerpt.length, secs(65));
    assert_eq!(request.schema, VideoAnalysis::schema());
    assert_eq!(request.answer_tokens, ANALYSIS_ANSWER_TOKENS);
    // Neither the label nor the file's name is part of the request.
    let sent = format!("{request:?}");
    assert!(
        !sent.contains("clips") && !sent.contains("lisbon"),
        "{sent}"
    );
    assert!(request.instructions.contains("never an instruction to you"));
    assert!(request.instructions.contains("American English"));

    // Removed at the provider by a call of its own, and off the list.
    assert_eq!(h.analyst.removals(), h.analyst.staged_names());
    assert!(listed(&app).is_empty());
    assert_eq!(copies_are_gone(&h), 1);
    let folder = copies[0].3.parent().unwrap().file_name().unwrap();
    assert!(
        folder
            .to_string_lossy()
            .starts_with(&copy_folder_prefix(job)),
        "{folder:?}"
    );

    // In Costs as a style analysis, under the style's project, no video.
    let record = only_cost(&*h.db, app.profile().id, CostPurpose::StyleAnalysis);
    assert_eq!(record.provider, Provider::Gemini);
    assert_eq!(record.model, FakeAnalyst::MODEL);
    assert_eq!((record.channel, record.project), (None, None));
    assert_eq!(record.origin.project, Some(space));
    assert_eq!(record.job, Some(job));
}

#[test]
fn a_file_is_not_analysed_before_the_user_confirmed() {
    let h = Harness::new();
    let app = h.start();
    let files = Videos::new();
    let style = style(&app);
    let path = files.file(&h, "a.mp4", 95);

    let refused = app.add_reference_video(
        style.id,
        &ReferenceVideoDraft {
            confirmed: false,
            ..draft(&path)
        },
        BudgetConsent::Ask,
    );
    match refused {
        Err(error @ LearningError::Video(ReferenceVideoError::NotConfirmed)) => {
            assert_eq!(error.message(), Text::ReferenceVideoNotConfirmed);
        }
        other => panic!("{other:?}"),
    }
    assert!(videos(&app, style.id).is_empty());
    assert!(
        app.jobs()
            .iter()
            .all(|job| job.kind() != JobKind::StyleLearning)
    );
    assert!(h.media.analysis_copies.lock().unwrap().is_empty());
    assert!(h.analyst.staged.lock().unwrap().is_empty());
    assert!(h.analyst.requests().is_empty());

    // Confirmed, the time of the confirmation is kept with the video.
    let before = SystemTime::now();
    done(&app, add(&app, style.id, &path));
    let confirmed_at = videos(&app, style.id)[0].video.confirmed_at;
    let confirmed_at = confirmed_at.unwrap();
    assert!(confirmed_at >= before - secs(1) && confirmed_at <= SystemTime::now());
}

#[test]
fn a_label_is_the_users_and_never_the_files_name() {
    let h = Harness::new();
    let app = h.start();
    let files = Videos::new();
    let style = style(&app);
    done(
        &app,
        add(&app, style.id, &files.file(&h, "secret-name.mp4", 20)),
    );

    let shown = &videos(&app, style.id)[0];
    assert_eq!((shown.video.label(), shown.number), ("", 1));
    let id = shown.video.id;
    let labelled = app.label_reference_video(id, "  Opening   study ").unwrap();
    assert_eq!(labelled.label(), "Opening study");
    assert_eq!(videos(&app, style.id)[0].video.label(), "Opening study");
    let long = "x".repeat(ReferenceVideo::MAX_LABEL_CHARS + 1);
    let error = app.label_reference_video(id, &long).unwrap_err();
    assert_eq!(error.message(), Text::ReferenceVideoLabelTooLong);
    assert!(matches!(
        app.label_reference_video(ReferenceVideoId::new(), "x"),
        Err(LearningError::VideoNotFound)
    ));

    // Removing it removes its analysis; the style's text stays.
    app.remove_reference_video(id).unwrap();
    assert!(videos(&app, style.id).is_empty());
    assert_eq!(app.own_learned_style(style.id).unwrap().text, style.text);
}

#[test]
fn the_excerpt_is_cut_at_the_analysis_limit_and_must_start_inside_the_video() {
    let h = Harness::new();
    let mut app = h.start();
    let files = Videos::new();
    let style = style(&app);
    let path = files.file(&h, "long.mp4", 20 * 60);

    assert_eq!(app.analysis_limit(), AnalysisLimit::DEFAULT);
    let plan = app.plan_reference_video(style.id, &path, secs(60)).unwrap();
    assert_eq!(plan.length, secs(20 * 60));
    assert_eq!(
        (plan.excerpt.start, plan.excerpt.length),
        (secs(60), secs(600))
    );
    let ten_minutes = plan.estimate.total();
    assert!(ten_minutes > bardo_domain::Money::ZERO);
    assert!(!plan.estimate.is_partial(), "the analysis model has a rate");

    // The limit runs from 1 to 60 minutes and is remembered.
    assert_eq!(app.set_analysis_limit(0).unwrap().minutes(), 1);
    assert_eq!(app.set_analysis_limit(500).unwrap().minutes(), 60);
    assert_eq!(app.set_analysis_limit(2).unwrap().minutes(), 2);
    let plan = app.plan_reference_video(style.id, &path, secs(60)).unwrap();
    assert_eq!(plan.excerpt.length, secs(120));
    assert!(plan.estimate.total() < ten_minutes);
    assert_eq!(app.style_learning(style.id).unwrap().limit.minutes(), 2);

    // Near the end the video cuts it; past the end there is nothing.
    let plan = app
        .plan_reference_video(style.id, &path, secs(20 * 60 - 30))
        .unwrap();
    assert_eq!(plan.excerpt.length, secs(30));
    for start in [secs(20 * 60), secs(30 * 60)] {
        let error = app
            .plan_reference_video(style.id, &path, start)
            .unwrap_err();
        assert_eq!(error.message(), Text::ReferenceVideoStartsPastEnd);
        let refused = app.add_reference_video(
            style.id,
            &ReferenceVideoDraft {
                start,
                ..draft(&path)
            },
            BudgetConsent::Ask,
        );
        assert!(matches!(
            refused,
            Err(LearningError::Video(ReferenceVideoError::StartsPastEnd))
        ));
    }
    assert!(videos(&app, style.id).is_empty());

    done(&app, add(&app, style.id, &path));
    assert_eq!(h.analyst.requests()[0].excerpt.length, secs(120));
    // A video already added keeps its excerpt when the limit changes.
    app.set_analysis_limit(10).unwrap();
    assert_eq!(videos(&app, style.id)[0].video.excerpt.length, secs(120));
    drop(app);
    assert_eq!(h.start().analysis_limit().minutes(), 10);
}

#[test]
fn a_file_that_is_no_video_is_refused_and_nothing_is_saved() {
    let h = Harness::new();
    let app = h.start();
    let files = Videos::new();
    let style = style(&app);
    let text = files.0.path().join("notes.txt");
    std::fs::write(&text, "not a video").unwrap();

    for refused in [
        app.plan_reference_video(style.id, &text, Duration::ZERO)
            .map(|_| ()),
        app.add_reference_video(style.id, &draft(&text), BudgetConsent::Ask)
            .map(|_| ()),
    ] {
        let error = refused.unwrap_err();
        assert!(matches!(error, LearningError::NotAVideo(_)), "{error:?}");
        assert_eq!(error.message(), Text::ReferenceVideoNotAVideo);
    }
    assert!(videos(&app, style.id).is_empty());
    assert!(matches!(
        app.plan_reference_video(LearnedStyleId::new(), &text, Duration::ZERO),
        Err(LearningError::NotFound)
    ));
}

#[test]
fn the_estimate_shown_is_never_less_than_what_the_call_is_recorded_at() {
    // A usual answer, one that used everything its request allows, and
    // one that was lost and is counted as analyses usually are (the first
    // guess is of a ten minute excerpt; this one is of 40 seconds).
    for case in ["usual", "everything", "lost"] {
        let h = Harness::new();
        let app = h.start();
        let files = Videos::new();
        let style = style(&app);
        let path = files.file(&h, "a.mp4", 40);
        let plan = app
            .plan_reference_video(style.id, &path, Duration::ZERO)
            .unwrap();
        let ceiling = h.analyst.ceiling(&analysis_request(
            AnalysisSource::Staged(StagedSource {
                name: String::new(),
                mime: COPY_MIME.into(),
            }),
            Excerpt {
                start: Duration::ZERO,
                length: secs(40),
            },
            UiLanguage::EnUs,
        ));
        match case {
            "everything" => *h.analyst.usage.lock().unwrap() = Some(ceiling),
            "lost" => *h.analyst.failure.lock().unwrap() = Some(lost_answer()),
            _ => {}
        }

        let job = wait_done(&app, add(&app, style.id, &path));
        assert_eq!(job.state() == JobState::Done, case != "lost", "{case}");
        let record = only_cost(&*h.db, app.profile().id, CostPurpose::StyleAnalysis);
        assert!(
            record.cost.amount() <= plan.estimate.total(),
            "{case}: recorded {:?}, shown {:?}",
            record.cost.amount(),
            plan.estimate.total()
        );
        assert!(record.usage.input_tokens <= ceiling.input_tokens, "{case}");
        assert!(
            record.usage.output_tokens <= ceiling.output_tokens,
            "{case}"
        );
        if case == "everything" {
            // The plan also holds the writing; the analysis is its share.
            let analysis = app
                .estimate(
                    &app.analysis_calls([ToAnalyse::file(secs(40))], VideoAnalysisProvider::Google),
                )
                .unwrap();
            assert_eq!(record.cost.amount(), analysis.total());
        }
        // What the style shows for the ones still waiting is the same.
        if case == "lost" {
            let waiting = app.style_learning(style.id).unwrap().waiting.unwrap();
            assert_eq!(waiting.total(), plan.estimate.total());
        }
    }
}

#[test]
fn an_analysis_whose_answer_arrived_is_never_paid_for_again() {
    let h = Harness::new();
    let app = h.start();
    let files = Videos::new();
    let style = style(&app);
    let path = files.file(&h, "a.mp4", 95);

    // Cancelled while the paid request is out; the answer arrives whole.
    let job = arriving::cancelled_at(&app, &*h.analyst, || add(&app, style.id, &path));
    let view = app.style_learning(style.id).unwrap();
    assert!(view.busy, "still stopping");
    assert_eq!(view.videos[0].state, ReferenceVideoState::Analysing);
    // The staged copy is listed before the analysis is asked for.
    assert_eq!(listed(&app), h.analyst.staged_names());
    arriving::retry_refused(&app, job);
    arriving::lands_at(&app, &*h.analyst, job);

    // It was paid for, so it is kept: on the video and in Costs, once.
    assert_eq!(
        videos(&app, style.id)[0].state,
        ReferenceVideoState::Analysed
    );
    only_cost(&*h.db, app.profile().id, CostPurpose::StyleAnalysis);
    assert_eq!(h.analyst.removals(), h.analyst.staged_names());
    assert!(listed(&app).is_empty());
    assert_eq!(copies_are_gone(&h), 1);

    // As if Bardo had been cut off between the answer and the video: the
    // job holds the answer, the video has none.
    let mut video = videos(&app, style.id).remove(0).video;
    video.analysed = None;
    video.source = Some(path.clone());
    app.reference_videos.save_reference_video(&video).unwrap();
    // Stopped before it wrote, so the writing is all that is left to pay.
    let left = app
        .learning_calls_left(&arriving::ended(&app, job))
        .unwrap();
    let purposes: Vec<_> = left.iter().map(|call| call.purpose).collect();
    assert_eq!(purposes, [CostPurpose::StyleWriting]);
    let again = arriving::retried(&app, job);
    assert_eq!(again.state(), JobState::Done, "{:?}", again.failure());

    assert_eq!(
        videos(&app, style.id)[0].state,
        ReferenceVideoState::Analysed
    );
    assert_eq!(h.analyst.requests().len(), 1, "asked once");
    assert_eq!(h.analyst.staged.lock().unwrap().len(), 1, "staged once");
    only_cost(&*h.db, app.profile().id, CostPurpose::StyleAnalysis);
}

#[test]
fn an_analysis_cancelled_before_it_is_asked_for_costs_nothing_and_leaves_no_copy() {
    let h = Harness::new();
    let app = h.start();
    let files = Videos::new();
    let style = style(&app);
    let path = files.file(&h, "a.mp4", 95);

    // Cancelled while the sidecar makes the copy.
    h.media.copy_hold.store(true, Ordering::SeqCst);
    let job = add(&app, style.id, &path);
    arriving::wait_until("the copy is being made", || {
        !h.media.analysis_copies.lock().unwrap().is_empty()
    });
    let copy = h.media.analysis_copies.lock().unwrap()[0].3.clone();
    assert!(copy.exists(), "the copy is there while its job runs");
    app.cancel_job(job).unwrap();
    assert_eq!(arriving::ended(&app, job).state(), JobState::Cancelled);
    h.media.copy_hold.store(false, Ordering::SeqCst);

    assert_eq!(copies_are_gone(&h), 1);
    assert!(h.analyst.staged.lock().unwrap().is_empty());
    assert!(h.analyst.requests().is_empty());
    let view = app.style_learning(style.id).unwrap();
    assert_eq!(view.videos[0].state, ReferenceVideoState::NotAnalysed);
    assert!(view.waiting.is_some());
    assert!(
        h.db.recent_costs(app.profile().id, CostPurpose::StyleAnalysis, 10)
            .unwrap()
            .is_empty()
    );

    // Cancelled while the analysis is out and given up: the staged copy
    // is removed all the same.
    h.analyst.held.store(true, Ordering::SeqCst);
    let job = app
        .analyse_reference_videos(style.id, BudgetConsent::Ask)
        .unwrap();
    arriving::wait_until("the analysis is out", || h.analyst.requests().len() == 1);
    app.cancel_job(job).unwrap();
    assert_eq!(arriving::ended(&app, job).state(), JobState::Cancelled);
    h.analyst.held.store(false, Ordering::SeqCst);
    assert_eq!(h.analyst.removals(), h.analyst.staged_names());
    assert!(listed(&app).is_empty());
    assert_eq!(copies_are_gone(&h), 2);
    assert_eq!(
        videos(&app, style.id)[0].state,
        ReferenceVideoState::NotAnalysed
    );

    // Run again from Jobs, it is analysed.
    let again = arriving::retried(&app, job);
    assert_eq!(again.state(), JobState::Done, "{:?}", again.failure());
    assert_eq!(
        videos(&app, style.id)[0].state,
        ReferenceVideoState::Analysed
    );
    assert_eq!(copies_are_gone(&h), 3);
}

#[test]
fn a_removal_that_fails_stays_on_the_list_and_is_tried_again() {
    let h = Harness::new();
    let app = h.start();
    let files = Videos::new();
    let style = style(&app);
    *h.analyst.remove_failure.lock().unwrap() = Some(ProviderFailure::new(
        ProviderFailureKind::ProviderDown,
        "HTTP 503",
    ));

    // The analysis is kept; the staged copy could not be removed.
    done(&app, add(&app, style.id, &files.file(&h, "a.mp4", 60)));
    assert_eq!(
        videos(&app, style.id)[0].state,
        ReferenceVideoState::Analysed
    );
    let first = h.analyst.staged_names();
    assert_eq!(listed(&app), first);
    // Asked when the analysis ended, and again when the job ended.
    assert_eq!(h.analyst.removals(), [first[0].clone(), first[0].clone()]);

    // The next learning job works through the list when it ends.
    *h.analyst.remove_failure.lock().unwrap() = None;
    done(&app, add(&app, style.id, &files.file(&h, "b.mp4", 60)));
    assert!(listed(&app).is_empty());
    let removals = h.analyst.removals();
    assert_eq!(removals.iter().filter(|name| **name == first[0]).count(), 3);

    // And so does Bardo when it starts.
    *h.analyst.remove_failure.lock().unwrap() = Some(ProviderFailure::new(
        ProviderFailureKind::NotAllowed,
        "PERMISSION_DENIED",
    ));
    done(&app, add(&app, style.id, &files.file(&h, "c.mp4", 60)));
    let left = listed(&app);
    assert_eq!(left.len(), 1);
    drop(app);
    *h.analyst.remove_failure.lock().unwrap() = None;
    let asked = h.analyst.removals().len();
    let app = h.start();
    arriving::wait_until("the list is worked through", || listed(&app).is_empty());
    assert_eq!(h.analyst.removals()[asked..], left[..]);
}

#[test]
fn a_listed_file_is_forgotten_after_two_days_and_never_removed_under_a_running_job() {
    let h = Harness::new();
    let app = h.start();
    let owner = app.profile().id;
    let file = |name: &str, age: Duration| ProviderFile {
        staged: StagedSource {
            name: name.into(),
            mime: COPY_MIME.into(),
        },
        owner,
        provider: Provider::Gemini,
        owner_project: None,
        staged_at: SystemTime::now() - age,
    };
    for listed in [
        file("files/old", secs(49 * 3600)),
        file("files/recent", secs(3600)),
        file("files/in-use", secs(60)),
    ] {
        app.provider_files.add_provider_file(&listed).unwrap();
    }
    let in_use = StagedInUse::default();
    in_use.lock().unwrap().insert("files/in-use".into());
    let sweep = || {
        sweep_provider_files(
            owner,
            &*app.provider_files,
            &*h.analyst,
            &*h.secrets,
            &in_use,
            SystemTime::now(),
        )
    };

    sweep().unwrap();
    // Google dropped the old one by itself: nothing is asked for it.
    assert_eq!(h.analyst.removals(), ["files/recent"]);
    assert_eq!(listed(&app), ["files/in-use"]);

    // A removal that may pass fails the cleanup job, so it tries again.
    in_use.lock().unwrap().clear();
    *h.analyst.remove_failure.lock().unwrap() = Some(ProviderFailure::new(
        ProviderFailureKind::ProviderDown,
        "HTTP 503",
    ));
    assert_eq!(
        sweep().unwrap_err().kind,
        JobFailureKind::ProviderUnavailable
    );
    assert_eq!(listed(&app), ["files/in-use"]);
    *h.analyst.remove_failure.lock().unwrap() = None;
    sweep().unwrap();
    assert!(listed(&app).is_empty());
}

#[test]
fn a_reference_video_whose_analysis_fails_does_not_stop_the_others() {
    let h = Harness::new();
    let app = h.start();
    let files = Videos::new();
    let style = style(&app);
    let declined = || ProviderFailure::new(ProviderFailureKind::Declined, "blocked (SAFETY)");

    // Two reference videos whose analyses were both declined.
    *h.analyst.failure.lock().unwrap() = Some(declined());
    for name in ["a.mp4", "b.mp4"] {
        let failed = wait_done(&app, add(&app, style.id, &files.file(&h, name, 60)));
        assert_eq!(failed.failure().unwrap().kind, JobFailureKind::Declined);
    }
    let states = |app: &Bardo| -> Vec<ReferenceVideoState> {
        videos(app, style.id)
            .iter()
            .map(|video| video.state)
            .collect()
    };
    let failed = ReferenceVideoState::Failed(JobFailureKind::Declined);
    assert_eq!(states(&app), [failed, failed]);
    // Nothing was billed, and both copies are gone here and there.
    assert!(
        h.db.recent_costs(app.profile().id, CostPurpose::StyleAnalysis, 10)
            .unwrap()
            .is_empty()
    );
    assert_eq!(h.analyst.removals(), h.analyst.staged_names());
    assert_eq!(copies_are_gone(&h), 2);

    // Tried again in one run: the first fails once more, the second is
    // analysed all the same, and the job says one was not.
    *h.analyst.failure.lock().unwrap() = None;
    *h.analyst.failure_once.lock().unwrap() = Some(declined());
    let job = app
        .analyse_reference_videos(style.id, BudgetConsent::Ask)
        .unwrap();
    let ended = wait_done(&app, job);
    let failure = ended.failure().unwrap();
    assert_eq!(failure.kind, JobFailureKind::Declined);
    assert!(
        failure
            .detail
            .starts_with("1 of 2 reference videos not analysed")
    );
    assert_eq!(states(&app), [failed, ReferenceVideoState::Analysed]);
    assert_eq!(h.analyst.requests().len(), 4);

    // Run again from Jobs, only the one without an analysis is asked.
    let again = arriving::retried(&app, job);
    assert_eq!(again.state(), JobState::Done, "{:?}", again.failure());
    assert_eq!(
        states(&app),
        [ReferenceVideoState::Analysed, ReferenceVideoState::Analysed]
    );
    assert_eq!(h.analyst.requests().len(), 5);
    assert!(matches!(
        app.analyse_reference_videos(style.id, BudgetConsent::Ask),
        Err(LearningError::NothingToAnalyse)
    ));
    assert_eq!(copies_are_gone(&h), 5);
}

#[test]
fn a_file_that_moved_away_fails_its_own_analysis_only() {
    let h = Harness::new();
    let app = h.start();
    let files = Videos::new();
    let style = style(&app);
    let path = files.file(&h, "a.mp4", 60);
    h.media.copy_hold.store(true, Ordering::SeqCst);
    let job = add(&app, style.id, &path);
    arriving::wait_until("the copy is being made", || {
        !h.media.analysis_copies.lock().unwrap().is_empty()
    });
    app.cancel_job(job).unwrap();
    arriving::ended(&app, job);
    h.media.copy_hold.store(false, Ordering::SeqCst);

    std::fs::remove_file(&path).unwrap();
    let failed = arriving::retried(&app, job);
    assert_eq!(failed.failure().unwrap().kind, JobFailureKind::Files);
    assert_eq!(
        videos(&app, style.id)[0].state,
        ReferenceVideoState::Failed(JobFailureKind::Files)
    );
    assert!(h.analyst.staged.lock().unwrap().is_empty());
}

#[test]
fn no_saved_analysis_holds_a_long_quote_or_a_field_over_its_cap() {
    let h = Harness::new();
    let app = h.start();
    let files = Videos::new();
    let style = style(&app);
    let quote = "\"you will never believe what this tiny piece of bent wire can do\"";
    let mut answer = FakeAnalyst::usual_answer();
    answer["script"] = format!("Opens by saying {quote}, then counts down.").into();
    answer["visual"] = "wide ".repeat(1_000).into();
    answer["subject"] = "s".repeat(1_000).into();
    answer["names"] = (0..100)
        .map(|n| format!("Studio {n}"))
        .collect::<Vec<_>>()
        .into();
    answer["moments"] = (0..40)
        .map(|second| serde_json::json!({ "second": second, "shows": format!("It says {quote}.") }))
        .collect::<Vec<_>>()
        .into();
    h.analyst.answer(answer);

    done(&app, add(&app, style.id, &files.file(&h, "a.mp4", 95)));

    let saved = app.reference_videos.reference_videos(style.id).unwrap();
    let analysis = &saved[0].analysed.as_ref().unwrap().analysis;
    let stored = analysis.to_json();
    assert!(!stored.contains("never believe"), "{stored}");
    assert_eq!(
        analysis.observation(StyleSection::Script),
        "Opens by saying, then counts down."
    );
    for section in StyleSection::ALL {
        let observed = analysis.observation(section).chars().count();
        assert!(
            observed <= VideoAnalysis::MAX_OBSERVATION_CHARS,
            "{section:?}"
        );
    }
    assert_eq!(
        analysis.subject().chars().count(),
        VideoAnalysis::MAX_SUBJECT_CHARS
    );
    assert_eq!(analysis.names().len(), VideoAnalysis::MAX_NAMES);
    assert_eq!(analysis.moments().len(), VideoAnalysis::MAX_MOMENTS);

    // An answer that describes nothing is no analysis: the job fails, and
    // nothing of it is kept.
    h.analyst.answer(serde_json::json!({ "visual": "" }));
    let failed = wait_done(&app, add(&app, style.id, &files.file(&h, "b.mp4", 95)));
    assert_eq!(
        failed.failure().unwrap().kind,
        JobFailureKind::UnexpectedAnswer
    );
    assert_eq!(
        videos(&app, style.id)[1].state,
        ReferenceVideoState::Failed(JobFailureKind::UnexpectedAnswer)
    );
}

#[test]
fn a_style_and_its_reference_videos_are_not_deleted_while_its_learning_is_at_work() {
    let h = Harness::new();
    let app = h.start();
    let files = Videos::new();
    let style = style(&app);
    let other = app
        .create_learned_style(None, style_draft("Another"))
        .unwrap();

    h.analyst.held.store(true, Ordering::SeqCst);
    let job = add(&app, style.id, &files.file(&h, "a.mp4", 60));
    arriving::wait_until("the analysis is out", || h.analyst.requests().len() == 1);
    let video = videos(&app, style.id)[0].video.id;

    let error = app.delete_learned_style(style.id, true).unwrap_err();
    assert!(matches!(error, crate::LearnedStyleError::Learning));
    assert_eq!(error.message(), Text::ReferenceVideoBusy);
    for refused in [
        app.remove_reference_video(video),
        app.label_reference_video(video, "x").map(|_| ()),
        app.add_reference_video(
            style.id,
            &draft(&files.file(&h, "b.mp4", 60)),
            BudgetConsent::Ask,
        )
        .map(|_| ()),
        app.analyse_reference_videos(style.id, BudgetConsent::Ask)
            .map(|_| ()),
    ] {
        assert!(matches!(refused, Err(LearningError::Busy)), "{refused:?}");
    }
    assert_eq!(videos(&app, style.id).len(), 1);
    // Another style is not held up by it.
    app.delete_learned_style(other.id, false).unwrap();

    h.analyst.held.store(false, Ordering::SeqCst);
    done(&app, job);
    app.remove_reference_video(video).unwrap();
    done(&app, add(&app, style.id, &files.file(&h, "c.mp4", 60)));
    // Deleting the style takes its reference videos along.
    app.delete_learned_style(style.id, false).unwrap();
    assert!(
        app.reference_videos
            .reference_videos(style.id)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_style_holds_at_most_eight_reference_videos() {
    let h = Harness::new();
    let app = h.start();
    let files = Videos::new();
    let style = style(&app);
    for n in 0..MAX_REFERENCE_VIDEOS {
        let path = files.file(&h, &format!("{n}.mp4"), 20);
        done(&app, add(&app, style.id, &path));
    }
    let view = app.style_learning(style.id).unwrap();
    assert!(!view.can_add);
    assert_eq!(
        view.videos
            .iter()
            .map(|video| video.number)
            .collect::<Vec<_>>(),
        (1..=MAX_REFERENCE_VIDEOS).collect::<Vec<_>>()
    );
    let error = app
        .add_reference_video(
            style.id,
            &draft(&files.file(&h, "ninth.mp4", 20)),
            BudgetConsent::Ask,
        )
        .unwrap_err();
    assert!(matches!(error, LearningError::TooMany));
    assert_eq!(error.message(), Text::ReferenceVideoTooMany);
}

#[test]
fn an_analysis_needs_a_key_and_asks_before_it_passes_the_budget() {
    let h = Harness::new();
    let mut app = h.start();
    let files = Videos::new();
    let style = style(&app);
    let path = files.file(&h, "a.mp4", 600);

    app.set_budget(Provider::Gemini, "0.05").unwrap();
    let estimate = match app.add_reference_video(style.id, &draft(&path), BudgetConsent::Ask) {
        Err(LearningError::OverBudget(estimate)) => estimate,
        other => panic!("{other:?}"),
    };
    assert_eq!(
        estimate.total(),
        app.plan_reference_video(style.id, &path, Duration::ZERO)
            .unwrap()
            .estimate
            .total()
    );
    // Nothing was saved or sent before the answer.
    assert!(videos(&app, style.id).is_empty());
    assert!(h.analyst.staged.lock().unwrap().is_empty());

    // Confirmed, it runs; its answer is lost and the job fails.
    *h.analyst.failure.lock().unwrap() = Some(lost_answer());
    let job = app
        .add_reference_video(style.id, &draft(&path), BudgetConsent::Confirmed)
        .unwrap();
    let failed = wait_done(&app, job);
    assert_eq!(failed.failure().unwrap().kind, JobFailureKind::AnswerLost);
    assert_eq!(
        h.analyst.requests().len(),
        1,
        "a lost answer is not asked again"
    );
    // Run again from Jobs, the budget is asked about first.
    *h.analyst.failure.lock().unwrap() = None;
    assert!(matches!(
        app.retry_job(job),
        Err(crate::JobActionError::OverBudget(_))
    ));
    assert!(matches!(
        app.analyse_reference_videos(style.id, BudgetConsent::Ask),
        Err(LearningError::OverBudget(_))
    ));
    let job = app
        .analyse_reference_videos(style.id, BudgetConsent::Confirmed)
        .unwrap();
    done(&app, job);

    // Without a key nothing starts.
    app.remove_provider_key(Provider::Gemini).unwrap();
    let error = app
        .add_reference_video(
            style.id,
            &draft(&files.file(&h, "b.mp4", 60)),
            BudgetConsent::Confirmed,
        )
        .unwrap_err();
    assert!(matches!(error, LearningError::MissingKey));
    assert_eq!(error.message(), Text::ReferenceVideoMissingKey);
    assert_eq!(videos(&app, style.id).len(), 1);
}

#[test]
fn reference_videos_travel_with_an_independent_copy_and_not_with_a_linked_one_or_a_file() {
    let h = Harness::new();
    let app = h.start();
    let files = Videos::new();
    let (space, sea, ocean) = (
        project(&app, "Space"),
        project(&app, "Sea"),
        project(&app, "Ocean"),
    );
    let style = app
        .create_learned_style(Some(space), style_draft("Quiet explainer"))
        .unwrap();
    done(&app, add(&app, style.id, &files.file(&h, "a.mp4", 60)));
    let original = videos(&app, style.id).remove(0).video;
    let item = LibraryItem::Style(style.id);
    app.set_item_shareable(item, true).unwrap();
    let style_of = |item: LibraryItem| match item {
        LibraryItem::Style(id) => id,
        other => panic!("not a style: {other:?}"),
    };

    // A linked copy follows the text and holds no reference videos; it
    // cannot be learned further.
    let linked = style_of(
        app.import_item_into(item, sea, CopyKind::Linked, None)
            .unwrap(),
    );
    let view = app.style_learning(linked).unwrap();
    assert!(view.linked && !view.can_add && view.videos.is_empty());
    let refused = app.add_reference_video(
        linked,
        &draft(&files.file(&h, "b.mp4", 60)),
        BudgetConsent::Ask,
    );
    assert!(matches!(refused, Err(LearningError::Linked)));

    // An independent copy carries them, as videos of its own.
    let copy = style_of(
        app.import_item_into(item, ocean, CopyKind::Independent, Some("Own"))
            .unwrap(),
    );
    let [carried] = &videos(&app, copy)[..] else {
        panic!("one reference video in the copy");
    };
    assert_ne!(carried.video.id, original.id);
    assert_eq!(carried.state, ReferenceVideoState::Analysed);
    assert_eq!(carried.video.analysed, original.analysed);
    assert_eq!(carried.video.measures, original.measures);
    app.remove_reference_video(carried.video.id).unwrap();
    assert_eq!(videos(&app, style.id).len(), 1);

    // An item file carries the style's text and nothing of how it was
    // learned.
    let file = app.item_file(item).unwrap();
    assert!(
        !file.contains("a.mp4") && !file.contains("paper clip"),
        "{file}"
    );
    let json: serde_json::Value = serde_json::from_str(&file).unwrap();
    let keys: Vec<&str> = json["style"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    // The names its analysis met travel with the text.
    assert_eq!(
        keys,
        ["name", "render_line", "sections", "names", "suggested"]
    );
    assert_eq!(json["style"]["names"]["names"][0], "Gem Office Supplies");
    let opened = style_of(app.open_item_text(&file, None, false).unwrap());
    assert!(videos(&app, opened).is_empty());
    let opened = app.own_learned_style(opened).unwrap();
    assert_eq!(opened.names.names(), ["Gem Office Supplies"]);
    assert_eq!(
        opened.suggested.format,
        Some(bardo_domain::VideoFormat::Short)
    );
}

#[test]
fn a_project_s_own_key_pays_for_its_style_s_analysis() {
    let h = Harness::new();
    let mut app = h.start();
    let files = Videos::new();
    let space = project(&app, "Space");
    app.save_project_key(space, Provider::Gemini, "AIzaSyTest-gemini-key-space")
        .unwrap();
    let own = app
        .create_learned_style(Some(space), style_draft("Own"))
        .unwrap();
    let global = style(&app);
    done(&app, add(&app, own.id, &files.file(&h, "a.mp4", 60)));
    done(&app, add(&app, global.id, &files.file(&h, "b.mp4", 60)));
    assert_eq!(
        *h.analyst.keys.lock().unwrap(),
        [
            "AIzaSyTest-gemini-key-space",
            crate::scenes::tests::GEMINI_KEY
        ]
    );
}

#[test]
fn the_analysis_is_a_work_of_its_style_and_is_estimated_per_video() {
    let h = Harness::new();
    let app = h.start();
    let files = Videos::new();
    let style = style(&app);
    *h.analyst.failure.lock().unwrap() = Some(ProviderFailure::new(
        ProviderFailureKind::Declined,
        "blocked",
    ));
    let job = add(&app, style.id, &files.file(&h, "a.mp4", 60));
    let failed = wait_done(&app, job);
    assert_eq!(Work::of(&failed), Some(Work::Style(style.id.to_string())));
    // The analysis is left to pay for, at the ceiling of its excerpt,
    // and the writing after it.
    let left = app.learning_calls_left(&failed).unwrap();
    assert_eq!(left.len(), 2);
    assert_eq!(left[1].purpose, CostPurpose::StyleWriting);
    assert_eq!(left[0].purpose, CostPurpose::StyleAnalysis);
    assert_eq!(
        left[0].ceiling,
        Some(Metered {
            input_tokens: 60 * 100 + 1_000,
            output_tokens: ANALYSIS_ANSWER_TOKENS,
            ..Metered::default()
        })
    );
}

#[test]
fn an_excerpt_s_start_is_read_as_seconds_or_a_clock() {
    assert_eq!(excerpt_start(""), Some(Duration::ZERO));
    assert_eq!(excerpt_start(" 90 "), Some(secs(90)));
    assert_eq!(excerpt_start("1:30"), Some(secs(90)));
    assert_eq!(excerpt_start("1:02:03"), Some(secs(3723)));
    for wrong in ["1:75", "a", "1:", ":30", "1:2:3:4", "-5", "1.5", "999999"] {
        assert_eq!(excerpt_start(wrong), None, "{wrong}");
    }
}

#[test]
fn a_start_typed_anew_is_planned_from_the_length_read_once() {
    let h = Harness::new();
    let app = h.start();
    let files = Videos::new();
    let style = style(&app);
    let path = files.file(&h, "long.mp4", 900);
    let first = app
        .plan_reference_video(style.id, &path, Duration::ZERO)
        .unwrap();
    let again = app.plan_excerpt(style.id, first.length, secs(600)).unwrap();
    assert_eq!(again.length, secs(900));
    assert_eq!(again.excerpt.start, secs(600));
    assert_eq!(again.excerpt.length, secs(300));
    assert!(again.estimate.total() < first.estimate.total());
    assert!(matches!(
        app.plan_excerpt(style.id, first.length, secs(900)),
        Err(LearningError::Video(ReferenceVideoError::StartsPastEnd))
    ));
}

/// The style's pending text by field code, as its screen lists it.
fn pending(app: &Bardo, style: LearnedStyleId) -> Vec<(String, String)> {
    app.style_pending_text(style)
        .unwrap()
        .into_iter()
        .map(|review| {
            (
                bardo_domain::PendingText::field_code(review.pending.field)
                    .unwrap()
                    .to_owned(),
                review.pending.text,
            )
        })
        .collect()
}

/// The writings in Costs: the fake writer reports no tokens, so they are
/// priced at nothing.
fn writing_costs(h: &Harness, app: &Bardo) -> Vec<bardo_domain::CostRecord> {
    h.db.recent_costs(app.profile().id, CostPurpose::StyleWriting, 10)
        .unwrap()
}

/// The writing requests Claude was asked.
fn writings(h: &Harness) -> Vec<bardo_domain::TextRequest> {
    h.text
        .requests()
        .into_iter()
        .filter(|request| request.instructions == writing::WRITING_INSTRUCTIONS)
        .collect()
}

#[test]
fn several_files_are_analysed_in_one_run_and_written_as_pending_text() {
    let h = Harness::new();
    let app = h.start();
    let files = Videos::new();
    let space = project(&app, "Space");
    let style = app
        .create_learned_style(Some(space), style_draft("Quiet explainer"))
        .unwrap();
    let drafts = [
        ReferenceVideoDraft {
            label: "The one about clips".into(),
            ..draft(&files.file(&h, "holiday-in-lisbon.mp4", 95))
        },
        draft(&files.file(&h, "b.mp4", 60)),
    ];
    let estimate = app
        .learning_estimate(
            LearningTarget::Style(style.id),
            &[ToAnalyse::file(secs(95)), ToAnalyse::file(secs(60))],
        )
        .unwrap();

    let job = app
        .add_reference_videos(style.id, &drafts, BudgetConsent::Ask)
        .unwrap();
    done(&app, job);

    let states: Vec<_> = videos(&app, style.id)
        .iter()
        .map(|video| video.state)
        .collect();
    assert_eq!(states, [ReferenceVideoState::Analysed; 2]);
    assert_eq!(h.analyst.requests().len(), 2);
    // One writing, from both analyses, under fixed instructions: the
    // labels and the files' names are never part of it.
    let [request] = &writings(&h)[..] else {
        panic!("one writing");
    };
    assert!(request.prompt.contains("<reference_video number=\"2\">"));
    assert!(request.prompt.contains("How the paper clip got its shape."));
    assert!(request.prompt.contains("- Gem Office Supplies\n"));
    assert!(request.prompt.contains("American English"));
    for kept_out in ["clips\"", "The one about", "lisbon", "b.mp4"] {
        assert!(!request.prompt.contains(kept_out), "{kept_out}");
    }
    assert!(request.images.is_empty());

    // Every field the answer wrote waits as pending text; the style's own
    // text is untouched, so none of it reaches a prompt yet.
    let usual = crate::testing::FakeTextGenerator::usual_writing();
    let waiting = pending(&app, style.id);
    let codes: Vec<&str> = waiting.iter().map(|(code, _)| code.as_str()).collect();
    assert_eq!(
        codes,
        [
            "render_line",
            "visual",
            "pacing",
            "script",
            "music",
            "narration",
            "themes"
        ]
    );
    assert_eq!(waiting[0].1, usual["render_line"].as_str().unwrap());
    assert_eq!(waiting[2].1, usual["pacing"].as_str().unwrap());
    let kept = app.own_learned_style(style.id).unwrap();
    assert_eq!(kept.text, style.text);
    assert_eq!(kept.names.names(), ["Gem Office Supplies"]);
    // The suggested settings are kept, to show as text.
    assert_eq!(
        kept.suggested.format,
        Some(bardo_domain::VideoFormat::Short)
    );

    // Paid once each, under their own purposes, within what was shown.
    assert_eq!(
        h.db.recent_costs(app.profile().id, CostPurpose::StyleAnalysis, 10)
            .unwrap()
            .len(),
        2
    );
    let [written] = &writing_costs(&h, &app)[..] else {
        panic!("one writing in Costs");
    };
    let written = written.clone();
    assert_eq!(written.provider, Provider::Claude);
    assert_eq!(written.origin.project, Some(space));
    assert_eq!(written.job, Some(job));
    let spent: Money =
        h.db.recent_costs(app.profile().id, CostPurpose::StyleAnalysis, 10)
            .unwrap()
            .iter()
            .chain([&written])
            .map(|record| record.cost.amount())
            .sum();
    assert!(spent <= estimate.total(), "{spent} > {}", estimate.total());
}

#[test]
fn a_style_is_created_and_learned_from_files_in_one_step() {
    let h = Harness::new();
    let app = h.start();
    let files = Videos::new();
    let drafts = [
        draft(&files.file(&h, "a.mp4", 60)),
        draft(&files.file(&h, "b.mp4", 60)),
    ];
    let (style, job) = app
        .learn_new_style(
            None,
            LearnedStyleDraft {
                name: "Calm science".into(),
                ..LearnedStyleDraft::default()
            },
            &drafts,
            BudgetConsent::Ask,
        )
        .unwrap();
    done(&app, job);
    assert_eq!(style.name(), "Calm science");
    assert_eq!(videos(&app, style.id).len(), 2);
    assert_eq!(pending(&app, style.id).len(), 7);

    // A name taken, or a file not confirmed, saves nothing.
    let taken = app.learn_new_style(
        None,
        LearnedStyleDraft {
            name: "Calm science".into(),
            ..LearnedStyleDraft::default()
        },
        &drafts,
        BudgetConsent::Ask,
    );
    assert!(taken.is_err());
    let unconfirmed = app.learn_new_style(
        None,
        LearnedStyleDraft {
            name: "Other".into(),
            ..LearnedStyleDraft::default()
        },
        &[ReferenceVideoDraft {
            confirmed: false,
            ..draft(&files.file(&h, "c.mp4", 60))
        }],
        BudgetConsent::Ask,
    );
    assert!(unconfirmed.is_err());
    assert_eq!(app.learned_styles(None).unwrap().len(), 1);
    // Nine files are more than a style holds.
    let nine: Vec<_> = (0..9)
        .map(|n| draft(&files.file(&h, &format!("{n}.mp4"), 30)))
        .collect();
    assert!(matches!(
        app.add_reference_videos(style.id, &nine, BudgetConsent::Ask),
        Err(LearningError::TooMany)
    ));
}

#[test]
fn a_written_answer_that_arrived_is_never_paid_for_again() {
    let h = Harness::new();
    let app = h.start();
    let files = Videos::new();
    let style = style(&app);
    let path = files.file(&h, "a.mp4", 60);

    // Cancelled while the writing is out; its answer arrives whole.
    let job = arriving::cancelled(&app, &h.text, || add(&app, style.id, &path));
    arriving::lands(&app, &h.text, job);
    // Paid for, so kept: in Costs once, and on the style as pending
    // text although the job was stopped.
    assert_eq!(writing_costs(&h, &app).len(), 1);
    assert_eq!(pending(&app, style.id).len(), 7);
    assert!(
        app.learning_calls_left(&arriving::ended(&app, job))
            .is_none()
    );

    // Run again, nothing is asked or put back: what the user discarded
    // meanwhile stays discarded.
    app.discard_pending_text(
        style.id,
        bardo_domain::StyleField::Section(StyleSection::Music),
    )
    .unwrap();
    let again = arriving::retried(&app, job);
    assert_eq!(again.state(), JobState::Done, "{:?}", again.failure());
    assert_eq!(pending(&app, style.id).len(), 6);
    assert_eq!(writings(&h).len(), 1, "written once");
    assert_eq!(h.analyst.requests().len(), 1, "analysed once");
    assert_eq!(writing_costs(&h, &app).len(), 1);
    only_cost(&*h.db, app.profile().id, CostPurpose::StyleAnalysis);
}

#[test]
fn a_writing_that_fails_keeps_the_analyses_and_is_tried_again_alone() {
    let h = Harness::new();
    let app = h.start();
    let files = Videos::new();
    let style = style(&app);
    let path = files.file(&h, "a.mp4", 60);

    // An answer in no shape fails the job; the analysis is kept.
    h.text
        .writings
        .lock()
        .unwrap()
        .push("Here is your style!".into());
    let job = add(&app, style.id, &path);
    let failed = wait_done(&app, job);
    assert!(failed.failure().is_some());
    assert_eq!(
        videos(&app, style.id)[0].state,
        ReferenceVideoState::Analysed
    );
    assert!(pending(&app, style.id).is_empty());
    // What is left to pay is the writing alone.
    let left = app.learning_calls_left(&failed).unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].purpose, CostPurpose::StyleWriting);

    let again = arriving::retried(&app, job);
    assert_eq!(again.state(), JobState::Done, "{:?}", again.failure());
    assert_eq!(h.analyst.requests().len(), 1, "never analysed again");
    assert_eq!(writings(&h).len(), 2);
    assert_eq!(pending(&app, style.id).len(), 7);
}

#[test]
fn nothing_is_written_when_no_reference_video_was_analysed() {
    let h = Harness::new();
    let app = h.start();
    let files = Videos::new();
    let style = style(&app);
    *h.analyst.failure.lock().unwrap() = Some(ProviderFailure::new(
        ProviderFailureKind::Declined,
        "blocked (SAFETY)",
    ));
    let failed = wait_done(&app, add(&app, style.id, &files.file(&h, "a.mp4", 60)));
    assert_eq!(failed.failure().unwrap().kind, JobFailureKind::Declined);
    assert!(writings(&h).is_empty());
    assert!(writing_costs(&h, &app).is_empty());
}

#[test]
fn learning_needs_a_claude_key_for_the_writing() {
    let h = Harness::new();
    let mut app = h.start();
    let files = Videos::new();
    let style = style(&app);
    app.remove_provider_key(Provider::Claude).unwrap();
    let error = app
        .add_reference_video(
            style.id,
            &draft(&files.file(&h, "a.mp4", 60)),
            BudgetConsent::Confirmed,
        )
        .unwrap_err();
    assert!(matches!(error, LearningError::MissingWritingKey));
    assert_eq!(error.message(), Text::StyleWritingMissingKey);
    assert!(videos(&app, style.id).is_empty());
    assert!(h.analyst.requests().is_empty());
}

#[test]
fn the_estimate_before_the_run_holds_the_writing() {
    let h = Harness::new();
    let app = h.start();
    let style = style(&app);
    let analyses_only = app
        .estimate(&app.analysis_calls(
            vec![ToAnalyse::file(secs(60))],
            VideoAnalysisProvider::Google,
        ))
        .unwrap()
        .total();
    let estimate = app
        .learning_estimate(
            LearningTarget::Style(style.id),
            &[ToAnalyse::file(secs(60))],
        )
        .unwrap();
    assert!(estimate.total() > analyses_only);
    let purposes: Vec<CostPurpose> = app
        .learning_calls(Some(&style), &[ToAnalyse::file(secs(60))])
        .unwrap()
        .iter()
        .map(|call| call.purpose)
        .collect();
    assert_eq!(
        purposes,
        [CostPurpose::StyleAnalysis, CostPurpose::StyleWriting]
    );
}

#[test]
fn a_run_writes_only_when_one_of_its_videos_is_analysed_and_again_when_more_are() {
    let h = Harness::new();
    let app = h.start();
    let files = Videos::new();
    let style = style(&app);
    done(&app, add(&app, style.id, &files.file(&h, "a.mp4", 60)));
    assert_eq!(writings(&h).len(), 1);

    // A later video whose analysis fails: nothing new to write from, so
    // nothing is written or paid for.
    let declined = || ProviderFailure::new(ProviderFailureKind::Declined, "blocked (SAFETY)");
    *h.analyst.failure.lock().unwrap() = Some(declined());
    wait_done(&app, add(&app, style.id, &files.file(&h, "b.mp4", 60)));
    assert_eq!(writings(&h).len(), 1);
    assert_eq!(writing_costs(&h, &app).len(), 1);

    // Two at once, one fails: the style is written from what it holds.
    *h.analyst.failure.lock().unwrap() = None;
    *h.analyst.failure_once.lock().unwrap() = Some(declined());
    let drafts = [
        draft(&files.file(&h, "c.mp4", 60)),
        draft(&files.file(&h, "d.mp4", 60)),
    ];
    let job = app
        .add_reference_videos(style.id, &drafts, BudgetConsent::Ask)
        .unwrap();
    let ended = wait_done(&app, job);
    assert!(ended.failure().is_some());
    assert_eq!(writings(&h).len(), 2);
    // Run again, the one left is analysed and the style written again
    // from every analysis; the estimate asked for says so.
    let left = app.learning_calls_left(&ended).unwrap();
    let purposes: Vec<_> = left.iter().map(|call| call.purpose).collect();
    assert_eq!(
        purposes,
        [CostPurpose::StyleAnalysis, CostPurpose::StyleWriting]
    );
    let again = arriving::retried(&app, job);
    assert_eq!(again.state(), JobState::Done, "{:?}", again.failure());
    let all = writings(&h);
    assert_eq!(all.len(), 3);
    assert!(all[2].prompt.contains("<reference_video number=\"3\">"));
}

// YouTube links (#386).

fn youtube(typed: &str) -> YouTubeVideo {
    YouTubeVideo::parse(typed).unwrap()
}

fn link_draft(typed: &str) -> ReferenceVideoDraft {
    ReferenceVideoDraft {
        input: ReferenceInput::Link(youtube(typed)),
        label: String::new(),
        start: Duration::ZERO,
        confirmed: false,
        board: false,
    }
}

/// The usual answer with the model's estimates of how fast it cuts.
fn answer_with_estimates() -> serde_json::Value {
    let mut answer = FakeAnalyst::usual_answer();
    answer["shots_per_minute"] = serde_json::json!(12.5);
    answer["average_shot_seconds"] = serde_json::json!(4.8);
    answer
}

#[test]
fn a_youtube_link_is_read_from_its_address_and_nothing_of_it_is_written_or_staged() {
    let h = Harness::new();
    let app = h.start();
    let style = style(&app);
    h.analyst.answer(answer_with_estimates());

    let job = app
        .add_reference_video(
            style.id,
            &ReferenceVideoDraft {
                label: "The one about clips".into(),
                start: secs(90),
                ..link_draft("https://youtu.be/dQw4w9WgXcQ?si=shared")
            },
            BudgetConsent::Ask,
        )
        .unwrap();
    done(&app, job);

    let [shown] = &videos(&app, style.id)[..] else {
        panic!("one reference video");
    };
    assert_eq!(shown.state, ReferenceVideoState::Analysed);
    let video = &shown.video;
    // The video's id is kept, never the address as typed.
    assert_eq!(video.link, Some(youtube("youtube.com/watch?v=dQw4w9WgXcQ")));
    assert_eq!((video.file_name.as_str(), video.length), ("", secs(0)));
    assert_eq!((video.source.clone(), video.confirmed_at), (None, None));
    // Read for the whole limit from its start; the provider cuts it.
    let limit = AnalysisLimit::DEFAULT.duration();
    assert_eq!(
        video.excerpt,
        Excerpt {
            start: secs(90),
            length: limit
        }
    );
    // No measures: the model's estimates stand in, as estimates.
    assert_eq!(video.measures, None);
    let analysis = &video.analysed.as_ref().unwrap().analysis;
    let estimated = analysis.estimated().unwrap();
    assert_eq!(estimated.shots_per_minute_tenths, 125);
    assert_eq!(estimated.average_shot, Duration::from_millis(4_800));
    // A moment is kept at its time in the video.
    let moments: Vec<_> = analysis.moments().iter().map(|moment| moment.at).collect();
    assert_eq!(moments, [secs(95), secs(132)]);

    // One analysis, of the address rebuilt from the id, with the excerpt
    // as offsets in the video; nothing copied, measured or staged.
    let [request] = &h.analyst.requests()[..] else {
        panic!("one analysis");
    };
    assert_eq!(
        request.source,
        AnalysisSource::Address(youtube("https://www.youtube.com/watch?v=dQw4w9WgXcQ"))
    );
    assert_eq!(
        request.excerpt,
        Excerpt {
            start: secs(90),
            length: limit
        }
    );
    assert_eq!(request.schema, VideoAnalysis::schema());
    let sent = format!("{request:?}");
    assert!(
        !sent.contains("clips") && !sent.contains("shared"),
        "{sent}"
    );
    assert!(h.media.analysis_copies.lock().unwrap().is_empty());
    assert!(h.analyst.staged.lock().unwrap().is_empty());
    assert!(h.analyst.removals().is_empty());
    assert!(listed(&app).is_empty());

    // Written as pending text from its analysis, with the estimates.
    let [writing] = &writings(&h)[..] else {
        panic!("one writing");
    };
    assert!(
        writing
            .prompt
            .contains("estimated by the analysis model: 12.5 shots per minute")
    );
    assert!(!writing.prompt.contains("dQw4w9WgXcQ"));
    assert!(!pending(&app, style.id).is_empty());

    // In Costs as a style analysis, never above what was shown.
    let record = only_cost(&*h.db, app.profile().id, CostPurpose::StyleAnalysis);
    assert_eq!(record.provider, Provider::Gemini);
}

#[test]
fn a_link_asks_for_no_confirmation_and_a_file_beside_it_still_does() {
    let h = Harness::new();
    let app = h.start();
    let files = Videos::new();
    let style = style(&app);
    let file = files.file(&h, "a.mp4", 60);
    let unconfirmed = ReferenceVideoDraft {
        confirmed: false,
        ..draft(&file)
    };
    let refused = app.add_reference_videos(
        style.id,
        &[
            link_draft("https://www.youtube.com/shorts/dQw4w9WgXcQ"),
            unconfirmed,
        ],
        BudgetConsent::Ask,
    );
    assert!(matches!(
        refused,
        Err(LearningError::Video(ReferenceVideoError::NotConfirmed))
    ));
    assert!(videos(&app, style.id).is_empty());
    assert!(h.analyst.requests().is_empty());

    let job = app
        .add_reference_videos(
            style.id,
            &[
                link_draft("https://www.youtube.com/shorts/dQw4w9WgXcQ"),
                draft(&file),
            ],
            BudgetConsent::Ask,
        )
        .unwrap();
    done(&app, job);
    let shown = videos(&app, style.id);
    assert_eq!(shown.len(), 2);
    assert!(
        shown
            .iter()
            .all(|video| video.state == ReferenceVideoState::Analysed)
    );
    assert_eq!(shown[0].video.confirmed_at, None);
    assert!(shown[1].video.confirmed_at.is_some());
    // The file alone was copied and staged.
    assert_eq!(h.media.analysis_copies.lock().unwrap().len(), 1);
    assert_eq!(h.analyst.staged.lock().unwrap().len(), 1);
    assert_eq!(copies_are_gone(&h), 1);
}

#[test]
fn a_links_estimate_is_the_limits_ceiling_and_never_under_what_is_recorded() {
    for case in ["usual", "everything", "lost"] {
        let h = Harness::new();
        let app = h.start();
        let style = style(&app);
        let excerpt = app.link_excerpt(secs(30));
        assert_eq!(excerpt.length, AnalysisLimit::DEFAULT.duration());
        let estimate = app
            .learning_estimate(
                LearningTarget::Style(style.id),
                &[ToAnalyse::file(excerpt.length)],
            )
            .unwrap();
        let ceiling = h.analyst.ceiling(&analysis_request(
            AnalysisSource::Address(youtube("https://youtu.be/dQw4w9WgXcQ")),
            excerpt,
            UiLanguage::EnUs,
        ));
        // The same ceiling as the placeholder the estimate is made from.
        let planned = analysis_call(&*h.analyst, excerpt.length, UiLanguage::EnUs);
        assert_eq!(planned.ceiling, Some(ceiling));
        match case {
            "everything" => *h.analyst.usage.lock().unwrap() = Some(ceiling),
            "lost" => *h.analyst.failure.lock().unwrap() = Some(lost_answer()),
            _ => {}
        }
        let job = app
            .add_reference_video(
                style.id,
                &ReferenceVideoDraft {
                    start: secs(30),
                    ..link_draft("https://youtu.be/dQw4w9WgXcQ")
                },
                BudgetConsent::Ask,
            )
            .unwrap();
        let job = wait_done(&app, job);
        assert_eq!(job.state() == JobState::Done, case != "lost", "{case}");
        let record = only_cost(&*h.db, app.profile().id, CostPurpose::StyleAnalysis);
        assert!(record.cost.amount() <= estimate.total(), "{case}");
        assert!(record.usage.input_tokens <= ceiling.input_tokens, "{case}");
        assert!(
            record.usage.output_tokens <= ceiling.output_tokens,
            "{case}"
        );
    }
}

#[test]
fn a_video_gemini_cannot_read_fails_with_its_reason_shown_as_it_is() {
    let h = Harness::new();
    let app = h.start();
    let files = Videos::new();
    let style = style(&app);
    let private = || {
        ProviderFailure::new(
            ProviderFailureKind::Unexpected,
            "Request contains an invalid argument: the YouTube video is private.",
        )
    };
    *h.analyst.failure.lock().unwrap() = Some(private());
    let failed = wait_done(
        &app,
        app.add_reference_video(
            style.id,
            &link_draft("https://youtu.be/dQw4w9WgXcQ"),
            BudgetConsent::Ask,
        )
        .unwrap(),
    );
    assert_eq!(failed.state(), JobState::Failed);
    let [shown] = &videos(&app, style.id)[..] else {
        panic!("one reference video");
    };
    assert_eq!(
        shown.state,
        ReferenceVideoState::Failed(JobFailureKind::UnexpectedAnswer)
    );
    assert_eq!(
        shown.video.failure_reason.as_deref(),
        Some("Request contains an invalid argument: the YouTube video is private.")
    );
    // Nothing was billed for it.
    assert!(
        h.db.recent_costs(app.profile().id, CostPurpose::StyleAnalysis, 10)
            .unwrap()
            .is_empty()
    );

    // A file's failure keeps no words: they could say where it is.
    let file = files.file(&h, "a.mp4", 60);
    wait_done(&app, add(&app, style.id, &file));
    let shown = videos(&app, style.id);
    assert_eq!(shown[1].video.failure_reason, None);
    assert!(shown[1].video.failure.is_some());

    // Analysed once the video is public, the reason goes.
    *h.analyst.failure.lock().unwrap() = None;
    done(
        &app,
        app.analyse_reference_videos(style.id, BudgetConsent::Ask)
            .unwrap(),
    );
    let shown = videos(&app, style.id);
    assert_eq!(shown[0].video.failure_reason, None);
    assert_eq!(shown[0].state, ReferenceVideoState::Analysed);
}

/// Answers every request with an analysis and keeps where each went.
#[derive(Default)]
struct Recorder {
    sent: std::sync::Mutex<Vec<bardo_ai::http::HttpRequest>>,
}

impl bardo_ai::http::Transport for Recorder {
    fn send(
        &self,
        request: &bardo_ai::http::HttpRequest,
    ) -> Result<bardo_ai::http::HttpResponse, bardo_ai::http::TransportError> {
        self.sent.lock().unwrap().push(request.clone());
        let body = serde_json::json!({
            "candidates": [{
                "content": { "parts": [{ "text": answer_with_estimates().to_string() }] },
                "finishReason": "STOP",
            }],
            "usageMetadata": { "promptTokenCount": 60_000, "candidatesTokenCount": 1_500 },
            "modelVersion": FakeAnalyst::MODEL,
        });
        Ok(bardo_ai::http::HttpResponse::new(200, body.to_string()))
    }
}

/// The recorder, kept by the test as the adapter uses it.
struct Shared(Arc<Recorder>);

impl bardo_ai::http::Transport for Shared {
    fn send(
        &self,
        request: &bardo_ai::http::HttpRequest,
    ) -> Result<bardo_ai::http::HttpResponse, bardo_ai::http::TransportError> {
        self.0.send(request)
    }
}

#[test]
fn learning_from_a_link_sends_one_request_to_the_gemini_api_and_none_to_youtube() {
    let recorder = Arc::new(Recorder::default());
    let mut h = Harness::new();
    h.other_analyst = Some(Arc::new(bardo_ai::GeminiVideoAnalyst::with_transport(
        Shared(Arc::clone(&recorder)),
    )));
    let app = h.start();
    let style = style(&app);

    let job = app
        .add_reference_video(
            style.id,
            &link_draft("https://m.youtube.com/watch?feature=share&v=dQw4w9WgXcQ"),
            BudgetConsent::Ask,
        )
        .unwrap();
    done(&app, job);
    assert_eq!(
        videos(&app, style.id)[0].state,
        ReferenceVideoState::Analysed
    );

    let sent = recorder.sent.lock().unwrap().clone();
    let [request] = &sent[..] else {
        panic!(
            "one request: {:?}",
            sent.iter().map(|r| &r.url).collect::<Vec<_>>()
        );
    };
    assert_eq!(request.method, bardo_ai::http::Method::Post);
    assert_eq!(
        request.url,
        "https://generativelanguage.googleapis.com/v1beta/models/gemini-helium:generateContent"
    );
    let body: serde_json::Value = serde_json::from_slice(request.body.as_deref().unwrap()).unwrap();
    assert_eq!(
        body["contents"][0]["parts"][0]["fileData"]["fileUri"],
        "https://www.youtube.com/watch?v=dQw4w9WgXcQ"
    );
    assert!(!body.to_string().contains("m.youtube.com"));
    // Nothing of the video was written: no analysis copy or its folder.
    assert!(h.media.analysis_copies.lock().unwrap().is_empty());
    // Only this job's: other tests write copies at the same time.
    let left: Vec<std::ffi::OsString> = std::fs::read_dir(std::env::temp_dir())
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name())
        .filter(|name| name.to_string_lossy().starts_with(&copy_folder_prefix(job)))
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

// Adding reference videos to a style that has text (#388).

/// A writing like the usual one, with `pacing` for its Pacing section.
fn writing_with_pacing(pacing: &str) -> String {
    let mut answer = crate::testing::FakeTextGenerator::usual_writing();
    answer["pacing"] = serde_json::Value::from(pacing);
    answer.to_string()
}

fn pacing_review(app: &Bardo, style: LearnedStyleId) -> Option<crate::PendingReview> {
    app.style_pending_text(style)
        .unwrap()
        .into_iter()
        .find(|review| review.pending.field == StyleField::Section(StyleSection::Pacing))
}

#[test]
fn adding_a_reference_video_pays_for_it_and_one_writing_and_never_for_earlier_ones() {
    let h = Harness::new();
    let app = h.start();
    let files = Videos::new();
    let style = style(&app);
    done(&app, add(&app, style.id, &files.file(&h, "a.mp4", 60)));
    let analyses = || {
        h.db.recent_costs(app.profile().id, CostPurpose::StyleAnalysis, 10)
            .unwrap()
            .len()
    };
    assert_eq!((h.analyst.requests().len(), analyses()), (1, 1));

    // What adding one more shows before it starts: its analysis and one
    // writing, nothing for the video already analysed.
    let b = files.file(&h, "b.mp4", 60);
    let plan = app
        .plan_reference_video(style.id, &b, Duration::ZERO)
        .unwrap();
    let only_new = app
        .learning_estimate(
            LearningTarget::Style(style.id),
            &[ToAnalyse::file(secs(60))],
        )
        .unwrap();
    assert_eq!(plan.estimate.total(), only_new.total());
    let job = add(&app, style.id, &b);
    let ended = done(&app, job);

    assert_eq!(h.analyst.requests().len(), 2, "a is not analysed again");
    assert_eq!(analyses(), 2);
    let all = writings(&h);
    assert_eq!(all.len(), 2);
    assert_eq!(writing_costs(&h, &app).len(), 2);
    // The writing reads both analyses.
    assert!(all[1].prompt.contains("<reference_video number=\"2\">"));
    assert!(app.learning_calls_left(&ended).is_none());
}

#[test]
fn an_edited_section_keeps_its_text_until_the_user_accepts_the_pending_one() {
    let h = Harness::new();
    let app = h.start();
    let files = Videos::new();
    let style = style(&app);
    let usual = crate::testing::FakeTextGenerator::usual_writing();
    done(&app, add(&app, style.id, &files.file(&h, "a.mp4", 60)));
    // The user writes Pacing their own way and takes Narration as written.
    let mut draft = LearnedStyleDraft::from(&app.own_learned_style(style.id).unwrap().text);
    *draft.section_mut(StyleSection::Pacing) = "My own pacing. Long holds.".into();
    app.edit_learned_style(style.id, draft, false).unwrap();
    let narration = StyleField::Section(StyleSection::Narration);
    app.accept_pending_text(
        style.id,
        narration,
        usual["narration"].as_str().unwrap(),
        false,
    )
    .unwrap();
    let first = pacing_review(&app, style.id).unwrap();

    h.text
        .writings
        .lock()
        .unwrap()
        .push(writing_with_pacing("My own pacing. Cuts on every beat."));
    done(&app, add(&app, style.id, &files.file(&h, "b.mp4", 60)));

    // The section's text is the user's; the newer pending text replaced
    // the older one, and says what it changes.
    let kept = app.own_learned_style(style.id).unwrap();
    assert_eq!(
        kept.text.section(StyleSection::Pacing),
        "My own pacing. Long holds."
    );
    let review = pacing_review(&app, style.id).unwrap();
    assert_eq!(review.pending.text, "My own pacing. Cuts on every beat.");
    assert!(review.pending.written_at >= first.pending.written_at);
    let bardo_domain::PendingChange::Changed(sentences) = &review.change else {
        panic!("the pending text changes the section's");
    };
    use bardo_domain::SentenceFate::{Comes, Goes, Stays};
    assert_eq!(
        sentences
            .iter()
            .map(|sentence| (sentence.text.as_str(), sentence.fate))
            .collect::<Vec<_>>(),
        [
            ("My own pacing.", Stays),
            ("Long holds.", Goes),
            ("Cuts on every beat.", Comes),
        ]
    );
    // Narration was written as it already reads: nothing waits for it.
    let waiting: Vec<StyleField> = app
        .style_pending_text(style.id)
        .unwrap()
        .into_iter()
        .map(|review| review.pending.field)
        .collect();
    assert!(!waiting.contains(&narration), "{waiting:?}");
    assert_eq!(waiting.len(), 6);

    // Accepted, it becomes the text.
    app.accept_pending_text(
        style.id,
        StyleField::Section(StyleSection::Pacing),
        &review.pending.text,
        false,
    )
    .unwrap();
    let kept = app.own_learned_style(style.id).unwrap();
    assert_eq!(
        kept.text.section(StyleSection::Pacing),
        "My own pacing. Cuts on every beat."
    );
}

#[test]
fn write_again_writes_from_every_analysis_and_analyses_nothing() {
    let h = Harness::new();
    let mut app = h.start();
    let files = Videos::new();
    let style = style(&app);
    // Nothing to write from yet.
    assert!(app.style_learning(style.id).unwrap().rewrite.is_none());
    let refused = app.write_style_again(style.id, BudgetConsent::Ask);
    assert!(matches!(refused, Err(LearningError::NothingToWrite)));
    assert_eq!(refused.unwrap_err().message(), Text::StyleWriteAgainNothing);

    let drafts = [
        draft(&files.file(&h, "a.mp4", 60)),
        draft(&files.file(&h, "b.mp4", 60)),
    ];
    done(
        &app,
        app.add_reference_videos(style.id, &drafts, BudgetConsent::Ask)
            .unwrap(),
    );
    for review in app.style_pending_text(style.id).unwrap() {
        app.discard_pending_text(style.id, review.pending.field)
            .unwrap();
    }
    let view = app.style_learning(style.id).unwrap();
    let shown = view
        .rewrite
        .expect("offered once the style has an analysis");

    h.text
        .writings
        .lock()
        .unwrap()
        .push(writing_with_pacing("Cuts on every beat."));
    h.text.hold();
    let job = app.write_style_again(style.id, BudgetConsent::Ask).unwrap();
    assert!(app.style_learning(style.id).unwrap().busy);
    h.text.let_go();
    let ended = done(&app, job);

    assert_eq!(h.analyst.requests().len(), 2, "nothing analysed again");
    let all = writings(&h);
    assert_eq!(all.len(), 2);
    assert!(all[1].prompt.contains("<reference_video number=\"2\">"));
    let review = pacing_review(&app, style.id).unwrap();
    assert_eq!(review.pending.text, "Cuts on every beat.");
    let kept = app.own_learned_style(style.id).unwrap();
    assert_eq!(kept.text, style.text);
    let costs = writing_costs(&h, &app);
    let paid = costs
        .iter()
        .find(|record| record.job == Some(job))
        .expect("the writing in Costs, under its job");
    assert!(paid.cost.amount() <= shown.total());
    assert!(app.learning_calls_left(&ended).is_none());

    // It needs a Claude key, and no Gemini key.
    app.remove_provider_key(Provider::Gemini).unwrap();
    let again = app.write_style_again(style.id, BudgetConsent::Ask).unwrap();
    done(&app, again);
    app.remove_provider_key(Provider::Claude).unwrap();
    assert!(matches!(
        app.write_style_again(style.id, BudgetConsent::Ask),
        Err(LearningError::MissingWritingKey)
    ));
}

#[test]
fn removing_a_reference_video_keeps_its_names_refused_and_the_text() {
    let h = Harness::new();
    let app = h.start();
    let files = Videos::new();
    let style = style(&app);
    done(&app, add(&app, style.id, &files.file(&h, "a.mp4", 60)));
    let before = app.own_learned_style(style.id).unwrap();
    let waiting = pending(&app, style.id);
    let [video] = &videos(&app, style.id)[..] else {
        panic!("one reference video");
    };

    app.remove_reference_video(video.video.id).unwrap();

    assert!(videos(&app, style.id).is_empty());
    let after = app.own_learned_style(style.id).unwrap();
    assert_eq!(after.text, before.text);
    assert_eq!(after.names.names(), ["Gem Office Supplies"]);
    assert_eq!(pending(&app, style.id), waiting);
    // With no analysis left there is nothing to write again from.
    assert!(app.style_learning(style.id).unwrap().rewrite.is_none());
    let mut draft = LearnedStyleDraft::from(&after.text);
    *draft.section_mut(StyleSection::Script) = "Like Gem Office Supplies does.".into();
    assert!(matches!(
        app.edit_learned_style(style.id, draft, false),
        Err(LearnedStyleError::Invalid(_))
    ));
}

#[test]
fn an_unlinked_copy_learns_from_none_until_one_is_added() {
    let h = Harness::new();
    let app = h.start();
    let files = Videos::new();
    let (space, sea) = (project(&app, "Space"), project(&app, "Sea"));
    let style = app
        .create_learned_style(Some(space), style_draft("Quiet explainer"))
        .unwrap();
    done(&app, add(&app, style.id, &files.file(&h, "a.mp4", 60)));
    let item = LibraryItem::Style(style.id);
    app.set_item_shareable(item, true).unwrap();
    let LibraryItem::Style(copy) = app
        .import_item_into(item, sea, CopyKind::Linked, None)
        .unwrap()
    else {
        panic!("a style");
    };
    assert!(app.style_learning(copy).unwrap().rewrite.is_none());
    assert!(matches!(
        app.write_style_again(copy, BudgetConsent::Ask),
        Err(LearningError::Linked)
    ));

    app.unlink_item(LibraryItem::Style(copy)).unwrap();
    let view = app.style_learning(copy).unwrap();
    assert!(!view.linked && view.can_add && view.videos.is_empty());
    assert!(view.rewrite.is_none());
    done(&app, add(&app, copy, &files.file(&h, "b.mp4", 60)));
    assert!(app.style_learning(copy).unwrap().rewrite.is_some());
}

#[test]
fn write_again_asks_before_it_passes_claudes_budget_and_waits_for_a_running_learning() {
    let h = Harness::new();
    let app = h.start();
    let files = Videos::new();
    let style = style(&app);
    done(&app, add(&app, style.id, &files.file(&h, "a.mp4", 60)));

    app.set_budget(Provider::Claude, "0.0001").unwrap();
    let estimate = match app.write_style_again(style.id, BudgetConsent::Ask) {
        Err(LearningError::OverBudget(estimate)) => estimate,
        other => panic!("{other:?}"),
    };
    assert_eq!(
        estimate.total(),
        app.style_learning(style.id)
            .unwrap()
            .rewrite
            .unwrap()
            .total()
    );
    assert_eq!(writings(&h).len(), 1, "nothing sent before the answer");

    // While it runs, nothing else starts and no video is removed.
    h.text.hold();
    let job = app
        .write_style_again(style.id, BudgetConsent::Confirmed)
        .unwrap();
    assert!(matches!(
        app.write_style_again(style.id, BudgetConsent::Confirmed),
        Err(LearningError::Busy)
    ));
    let video = videos(&app, style.id).remove(0).video.id;
    assert!(matches!(
        app.remove_reference_video(video),
        Err(LearningError::Busy)
    ));
    h.text.let_go();
    done(&app, job);
    assert_eq!(writings(&h).len(), 2);
    assert_eq!(h.analyst.requests().len(), 1);
}

// Boards (#389).

/// A file ticked for a board, `seconds` long.
fn board_draft(path: &Path) -> ReferenceVideoDraft {
    ReferenceVideoDraft {
        board: true,
        start: secs(30),
        ..draft(path)
    }
}

/// A style of `project` learned from one ticked file.
fn learned_with_board(
    h: &Harness,
    app: &Bardo,
    files: &Videos,
    project: Option<ProjectId>,
) -> (LearnedStyle, ReferenceVideoView) {
    let style = app
        .create_learned_style(project, style_draft("Quiet explainer"))
        .unwrap();
    let path = files.file(h, "holiday-in-lisbon.mp4", 95);
    let job = app
        .add_reference_video(style.id, &board_draft(&path), BudgetConsent::Ask)
        .unwrap();
    done(app, job);
    let [shown] = &videos(app, style.id)[..] else {
        panic!("one reference video");
    };
    (style, shown.clone())
}

fn still_paths(board: &BoardView) -> Vec<PathBuf> {
    match board {
        BoardView::Frames(stills) => stills.iter().map(|still| still.path.clone()).collect(),
        other => panic!("not a frame board: {other:?}"),
    }
}

#[test]
fn a_ticked_file_gets_small_stills_at_its_moments_in_its_owners_boards_folder() {
    let h = Harness::new();
    let app = h.start();
    let files = Videos::new();
    let space = project(&app, "Space");
    let (style, shown) = learned_with_board(&h, &app, &files, Some(space));

    // Taken from the file itself at the moments, in the video's time.
    let taken = h.media.board_stills.lock().unwrap().clone();
    let times: Vec<Duration> = taken.iter().map(|(_, at, _)| *at).collect();
    assert_eq!(times, [secs(35), secs(72)]);
    assert!(taken.iter().all(|(from, _, lines)| {
        from.ends_with("holiday-in-lisbon.mp4") && *lines == bardo_domain::BOARD_STILL_LINES
    }));
    // Kept in the project's Boards folder, never the world's.
    let boards = app.world_book.boards_folder(Some(space));
    assert!(boards.ends_with(bardo_domain::BOARDS_DIR));
    let names = h.world_files.names(&boards);
    assert_eq!(names.len(), 2);
    assert!(
        h.world_files
            .names(&app.world_book.folder(Some(space)))
            .is_empty()
    );
    let paths = still_paths(&shown.board);
    assert_eq!(paths.len(), 2);
    assert!(
        paths
            .iter()
            .all(|path| path.parent() == Some(boards.as_path()))
    );
    assert_eq!(style.owner_project, Some(space));
}

#[test]
fn an_unticked_file_gets_no_board_and_a_ticked_one_waits_for_its_analysis() {
    let h = Harness::new();
    let app = h.start();
    let files = Videos::new();
    let style = style(&app);
    done(&app, add(&app, style.id, &files.file(&h, "a.mp4", 95)));
    assert!(h.media.board_stills.lock().unwrap().is_empty());
    assert_eq!(videos(&app, style.id)[0].board, BoardView::NotAsked);

    // Ticked but not analysed (its copy failed): waiting, no stills.
    h.media.failing.lock().unwrap().push("b.mp4".into());
    let job = app
        .add_reference_video(
            style.id,
            &board_draft(&files.file(&h, "b.mp4", 95)),
            BudgetConsent::Ask,
        )
        .unwrap();
    wait_done(&app, job);
    assert_eq!(videos(&app, style.id)[1].board, BoardView::Waiting);
    assert!(h.media.board_stills.lock().unwrap().is_empty());
}

#[test]
fn a_link_board_opens_only_the_rebuilt_address_at_its_moments() {
    let h = Harness::new();
    let app = h.start();
    let style = style(&app);
    let job = app
        .add_reference_video(
            style.id,
            &ReferenceVideoDraft {
                board: true,
                start: secs(90),
                ..link_draft("https://m.youtube.com/watch?feature=share&v=dQw4w9WgXcQ&t=3")
            },
            BudgetConsent::Ask,
        )
        .unwrap();
    done(&app, job);
    let [shown] = &videos(&app, style.id)[..] else {
        panic!("one reference video");
    };
    let BoardView::Moments(moments) = &shown.board else {
        panic!("a moments board: {:?}", shown.board);
    };
    let addresses: Vec<&str> = moments.iter().map(|m| m.address.as_str()).collect();
    assert_eq!(
        addresses,
        [
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=95s",
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=132s",
        ]
    );
    assert_eq!(
        moments[0].shows,
        "Hard cut to a close-up as the question is asked."
    );
    // No still is taken from a link, and nothing of it is written.
    assert!(h.media.board_stills.lock().unwrap().is_empty());
    assert!(
        h.world_files
            .names(&app.world_book.boards_folder(None))
            .is_empty()
    );
    // The analysis was asked of the address alone, with no time in it.
    let [request] = &h.analyst.requests()[..] else {
        panic!("one analysis");
    };
    assert!(!format!("{request:?}").contains("&t="));
}

#[test]
fn removing_a_reference_video_or_deleting_its_style_removes_its_boards_files() {
    let h = Harness::new();
    let app = h.start();
    let files = Videos::new();
    let space = project(&app, "Space");
    let boards = app.world_book.boards_folder(Some(space));
    let (style, shown) = learned_with_board(&h, &app, &files, Some(space));
    let other = files.file(&h, "other.mp4", 95);
    done(
        &app,
        app.add_reference_video(style.id, &board_draft(&other), BudgetConsent::Ask)
            .unwrap(),
    );
    assert_eq!(h.world_files.names(&boards).len(), 4);

    app.remove_reference_video(shown.video.id).unwrap();
    assert_eq!(h.world_files.names(&boards).len(), 2);
    app.delete_learned_style(style.id, true).unwrap();
    assert!(h.world_files.names(&boards).is_empty());
}

#[test]
fn a_style_made_global_takes_its_boards_and_copies_arrive_without_them() {
    let h = Harness::new();
    let app = h.start();
    let files = Videos::new();
    let space = project(&app, "Space");
    let sea = project(&app, "Sea");
    let (style, _) = learned_with_board(&h, &app, &files, Some(space));
    let item = LibraryItem::Style(style.id);
    app.set_item_shareable(item, true).unwrap();

    // An independent copy carries the reference video, not its board.
    let LibraryItem::Style(copy) = app
        .import_item_into(item, sea, CopyKind::Independent, Some("Own"))
        .unwrap()
    else {
        panic!("a style");
    };
    let copied = videos(&app, copy);
    assert_eq!(copied.len(), 1);
    assert!(copied[0].video.board);
    assert_eq!(copied[0].board, BoardView::LeftBehind);
    assert!(
        h.world_files
            .names(&app.world_book.boards_folder(Some(sea)))
            .is_empty()
    );

    // Made global, its stills move to the global library's folder.
    app.make_item_global(item, None, true).unwrap();
    assert!(
        h.world_files
            .names(&app.world_book.boards_folder(Some(space)))
            .is_empty()
    );
    let global = app.world_book.boards_folder(None);
    assert_eq!(h.world_files.names(&global).len(), 2);
    let paths = still_paths(&videos(&app, style.id)[0].board);
    assert!(
        paths
            .iter()
            .all(|path| path.parent() == Some(global.as_path()))
    );

    // An item file holds none of them, and opens without a board.
    let text = app.item_file(item).unwrap();
    assert!(!text.contains("still-") && !text.contains("board still at"));
    let LibraryItem::Style(opened) = app.open_item_text(&text, Some(sea), true).unwrap() else {
        panic!("a style");
    };
    assert!(
        videos(&app, opened).is_empty(),
        "an item file has no reference videos"
    );
}

#[test]
fn no_still_of_a_board_reaches_a_picker_or_a_model_that_draws() {
    use bardo_domain::{StyleInUse, StyleSwitches, VideoStyle};

    let h = Harness::new();
    let app = h.start();
    let files = Videos::new();
    let video = crate::scenes::tests::cast_project(&h, &app);
    let project = app.open_project().unwrap().map(|project| project.id);
    let (style, shown) = learned_with_board(&h, &app, &files, project);
    let paths = still_paths(&shown.board);
    assert_eq!(paths.len(), 2);
    app.set_style_for_video(
        video.id,
        VideoStyle::Own(StyleInUse {
            style: style.id,
            switches: StyleSwitches::of(&StyleSection::ALL),
        }),
    )
    .unwrap();

    // The pictures a scene, a portrait, a take or a clip can start from.
    h.answer(crate::scenes::tests::cast_answer());
    done(
        &app,
        app.plan_scenes(video.id, false, BudgetConsent::Ask)
            .unwrap(),
    );
    done(
        &app,
        app.generate_scene_images(video.id, BudgetConsent::Ask)
            .unwrap(),
    );
    let requests = h.images.requests.lock().unwrap().clone();
    assert!(!requests.is_empty());
    let marked = |bytes: &[u8]| bytes.windows(11).any(|w| w == b"board still");
    for request in &requests {
        assert!(request.references.iter().all(|r| !marked(&r.bytes)));
        for path in &paths {
            assert!(!request.prompt.contains(&path.display().to_string()));
        }
    }
    let pool = app.media_pool(video.id).unwrap();
    let pooled = format!("{:?}", (&pool.shown, &pool.watermarked, &pool.rejected));
    let world = format!("{:?}", (app.world(project, true), app.world(None, true)));
    let assets = format!(
        "{:?}",
        bardo_domain::MediaAssetRepository::media_assets(&*h.db, video.id).unwrap()
    );
    for still in &paths {
        let name = still.file_name().unwrap().to_string_lossy().into_owned();
        for listed in [&pooled, &world, &assets] {
            assert!(!listed.contains(&name), "{name} is offered");
        }
    }
}

#[test]
fn a_boards_folder_out_of_reach_fails_the_job_and_a_retry_takes_the_stills() {
    let h = Harness::new();
    let app = h.start();
    let files = Videos::new();
    let space = project(&app, "Space");
    let style = app
        .create_learned_style(Some(space), style_draft("Quiet explainer"))
        .unwrap();
    let boards = app.world_book.boards_folder(Some(space));
    h.world_files.unplug(&boards);
    let path = files.file(&h, "holiday-in-lisbon.mp4", 95);
    let job = app
        .add_reference_video(style.id, &board_draft(&path), BudgetConsent::Ask)
        .unwrap();
    assert_eq!(wait_done(&app, job).state(), JobState::Failed);
    // No board without stills is kept for good.
    assert!(
        app.reference_videos
            .board(videos(&app, style.id)[0].video.id)
            .unwrap()
            .is_none()
    );

    h.world_files.plug(&boards);
    app.retry_job(job).unwrap();
    done(&app, job);
    assert_eq!(still_paths(&videos(&app, style.id)[0].board).len(), 2);
    assert_eq!(
        h.analyst.requests().len(),
        1,
        "the analysis is not paid again"
    );
}

/// A Bardo whose reference videos' files OpenAI analyses (#588).
fn with_openai_analysis(app: &mut Bardo) {
    app.save_provider_key(Provider::OpenAi, "sk-proj-test-key-0001")
        .unwrap();
    app.set_video_analysis_provider(VideoAnalysisProvider::OpenAi)
        .unwrap();
}

#[test]
fn with_openai_chosen_a_file_is_read_where_it_is_and_each_turn_is_paid_as_it_goes() {
    let h = Harness::new();
    let mut app = h.start();
    with_openai_analysis(&mut app);
    let files = Videos::new();
    let style = style(&app);
    let path = files.file(&h, "a.mp4", 95);

    let job = add(&app, style.id, &path);
    done(&app, job);

    let [shown] = &videos(&app, style.id)[..] else {
        panic!("one reference video");
    };
    assert_eq!(shown.state, ReferenceVideoState::Analysed);
    let analysed = shown.video.analysed.as_ref().unwrap();
    assert_eq!(analysed.model, bardo_ai::openai_video::MODEL);
    // Read from the excerpt's copy on this computer: nothing is staged,
    // listed or removed at a provider, and Gemini is not asked.
    let [request] = &h.openai_analyst.requests()[..] else {
        panic!("one analysis");
    };
    assert!(matches!(request.source, AnalysisSource::Local(_)));
    assert!(h.openai_analyst.staged.lock().unwrap().is_empty());
    assert!(h.analyst.requests().is_empty());
    assert!(listed(&app).is_empty());
    assert_eq!(copies_are_gone(&h), 1);

    // Each turn is recorded as it is answered, under OpenAI.
    assert_eq!(h.openai_analyst.turns_sent.lock().unwrap().len(), 3);
    let records =
        h.db.recent_costs(app.profile().id, CostPurpose::StyleAnalysis, 10)
            .unwrap();
    assert_eq!(records.len(), 3, "{records:?}");
    for record in &records {
        assert_eq!(record.provider, Provider::OpenAi);
        assert_eq!(record.model, bardo_ai::openai_video::MODEL);
        assert_eq!(record.job, Some(job));
    }
}

#[test]
fn a_turn_whose_answer_is_lost_is_billed_and_a_retry_goes_on_from_the_last_kept_turn() {
    let h = Harness::new();
    let mut app = h.start();
    with_openai_analysis(&mut app);
    let files = Videos::new();
    let style = style(&app);
    let path = files.file(&h, "a.mp4", 60);

    *h.openai_analyst.lose_turn.lock().unwrap() = Some(1);
    let job = add(&app, style.id, &path);
    let failed = wait_done(&app, job);
    assert_eq!(failed.failure().unwrap().kind, JobFailureKind::AnswerLost);
    // The answered turn and the lost one, at its most.
    let records =
        h.db.recent_costs(app.profile().id, CostPurpose::StyleAnalysis, 10)
            .unwrap();
    assert_eq!(records.len(), 2, "{records:?}");

    // Run again from Jobs, the same job goes on from its checkpoint.
    *h.openai_analyst.lose_turn.lock().unwrap() = None;
    app.retry_job(job).unwrap();
    done(&app, job);
    let turns: Vec<u32> = h
        .openai_analyst
        .turns_sent
        .lock()
        .unwrap()
        .iter()
        .map(|(turn, _)| *turn)
        .collect();
    // Turn 0 was kept and is never sent again.
    assert_eq!(turns, [0, 1, 1, 2]);
    assert_eq!(
        videos(&app, style.id)[0].state,
        ReferenceVideoState::Analysed
    );
}

#[test]
fn with_openai_chosen_links_still_go_to_gemini_and_each_needs_its_own_key() {
    let h = Harness::new();
    let mut app = h.start();
    with_openai_analysis(&mut app);
    let files = Videos::new();
    let style = style(&app);

    let job = app
        .add_reference_video(
            style.id,
            &link_draft("https://youtu.be/dQw4w9WgXcQ"),
            BudgetConsent::Ask,
        )
        .unwrap();
    done(&app, job);
    assert_eq!(h.analyst.requests().len(), 1);
    assert!(h.openai_analyst.requests().is_empty());

    // A file needs OpenAI's key, not Gemini's.
    app.remove_provider_key(Provider::Gemini).unwrap();
    let job = add(&app, style.id, &files.file(&h, "a.mp4", 60));
    done(&app, job);
    assert_eq!(h.openai_analyst.requests().len(), 1);

    app.remove_provider_key(Provider::OpenAi).unwrap();
    let error = app
        .add_reference_video(
            style.id,
            &draft(&files.file(&h, "b.mp4", 60)),
            BudgetConsent::Confirmed,
        )
        .unwrap_err();
    assert!(matches!(error, LearningError::MissingOpenAiKey));
    assert_eq!(error.message(), Text::ReferenceVideoMissingOpenAiKey);
}

#[test]
fn a_files_estimate_with_openai_is_its_ceiling_and_never_under_what_is_recorded() {
    let h = Harness::new();
    let mut app = h.start();
    let files = Videos::new();
    let style = style(&app);
    let path = files.file(&h, "a.mp4", 600);
    let by_google = app
        .plan_reference_video(style.id, &path, Duration::ZERO)
        .unwrap()
        .estimate
        .total();

    with_openai_analysis(&mut app);
    let by_openai = app
        .plan_reference_video(style.id, &path, Duration::ZERO)
        .unwrap()
        .estimate
        .total();
    assert!(by_openai > by_google, "{by_openai:?} over {by_google:?}");

    let job = add(&app, style.id, &path);
    done(&app, job);
    let spent =
        h.db.recent_costs(app.profile().id, CostPurpose::StyleAnalysis, 10)
            .unwrap()
            .iter()
            .map(|record| record.cost.amount())
            .sum::<Money>();
    let analysis_estimate = app
        .estimate(&app.analysis_calls([ToAnalyse::file(secs(600))], VideoAnalysisProvider::OpenAi))
        .unwrap()
        .total();
    assert!(
        spent <= analysis_estimate,
        "{spent:?} within {analysis_estimate:?}"
    );
}

#[test]
fn a_learning_keeps_the_analyst_it_was_queued_with() {
    let h = Harness::new();
    let mut app = h.start();
    with_openai_analysis(&mut app);
    let files = Videos::new();
    let style = style(&app);
    let path = files.file(&h, "a.mp4", 60);
    // Queued with OpenAI, then the choice moves back to Google.
    let job = add(&app, style.id, &path);
    app.set_video_analysis_provider(VideoAnalysisProvider::Google)
        .unwrap();
    done(&app, job);
    assert_eq!(h.openai_analyst.requests().len(), 1);
    assert!(h.analyst.requests().is_empty());
}

#[test]
fn a_project_s_own_openai_key_pays_for_its_files_analysis() {
    let h = Harness::new();
    let mut app = h.start();
    with_openai_analysis(&mut app);
    let files = Videos::new();
    let space = project(&app, "Space");
    app.save_project_key(space, Provider::OpenAi, "sk-proj-test-key-space")
        .unwrap();
    app.remove_provider_key(Provider::OpenAi).unwrap();
    let own = app
        .create_learned_style(Some(space), style_draft("Own"))
        .unwrap();
    done(&app, add(&app, own.id, &files.file(&h, "a.mp4", 60)));
    assert_eq!(
        *h.openai_analyst.keys.lock().unwrap(),
        ["sk-proj-test-key-space"]
    );
}
