//! Soundtracks: taking a file, composing one that is paid for once, laying
//! one under every video of a batch, and changing it later.

use bardo_domain::{
    BatchOptions, CostRepository, HighlightOptions, MakingGoal, Network, ProviderFailure,
    ProviderFailureKind, SoundOptions, VoiceChoice,
};
use bardo_media::ffmpeg::{AudioStream, MediaInfo};

use super::*;
use crate::EditAction;
use crate::highlight_batches::tests::channel_with;
use crate::highlight_videos::tests::{Setup, in_a_channel};
use crate::source_videos::tests::secs;
use crate::testing::arriving;

/// A file of the user's that plays for a minute.
fn user_file(s: &Setup, dir: &tempfile::TempDir, name: &str) -> PathBuf {
    let path = dir.path().join(name);
    std::fs::write(&path, name).unwrap();
    s.h.media.probes.lock().unwrap().insert(
        name.to_owned(),
        MediaInfo {
            duration: secs(60),
            video: None,
            audio: Some(AudioStream {
                codec: "mp3".into(),
                sample_rate: 48_000,
                channels: 2,
            }),
        },
    );
    path
}

fn imported(s: &Setup, name: &str) -> Soundtrack {
    let dir = tempfile::tempdir().unwrap();
    let path = user_file(s, &dir, name);
    s.app.soundtrack_import().run(&path).unwrap()
}

fn compose(s: &Setup, provider: Provider) -> (Job, SoundtrackId) {
    let (job, id) = s
        .app
        .compose_soundtrack(
            None,
            "  calm piano,\n slow ",
            provider,
            secs(30),
            BudgetConsent::Ask,
        )
        .unwrap();
    (arriving::ended(&s.app, job), id)
}

/// The music of the cut as it renders: the file, from when and until when.
fn music(s: &Setup, video: VideoProjectId) -> Vec<(String, Duration, Duration)> {
    let view = s.app.editor_view(video).unwrap();
    let timeline = view.timeline.unwrap();
    timeline
        .music()
        .iter()
        .map(|item| (item.file.clone(), item.start, item.end()))
        .collect()
}

fn under(soundtrack: SoundtrackId) -> BatchOptions {
    BatchOptions {
        options: HighlightOptions {
            sound: SoundOptions {
                voice: VoiceChoice::default(),
                soundtrack: Some(soundtrack),
            },
            ..HighlightOptions::default()
        },
        goal: MakingGoal::Render,
    }
}

#[test]
fn a_file_of_the_users_is_kept_with_its_own_sound_and_nothing_else_is() {
    let s = in_a_channel();
    let dir = tempfile::tempdir().unwrap();
    let path = user_file(&s, &dir, "Morning walk.MP3");
    let import = s.app.soundtrack_import();
    let soundtrack = import.run(&path).unwrap();
    assert_eq!(
        (soundtrack.name.as_str(), soundtrack.extension.as_str()),
        ("Morning walk", "mp3")
    );
    assert!(soundtrack.composed.is_none() && !soundtrack.must_be_heard());
    // It no longer needs the file.
    std::fs::remove_file(&path).unwrap();
    assert_eq!(s.app.soundtracks().unwrap(), [soundtrack]);

    assert!(matches!(
        import.run(&path),
        Err(SoundtrackError::Unreadable)
    ));
    let text = dir.path().join("notes.txt");
    std::fs::write(&text, "notes").unwrap();
    assert!(matches!(
        import.run(&text),
        Err(SoundtrackError::Unsupported)
    ));
    let large = dir.path().join("large.wav");
    std::fs::File::create(&large)
        .unwrap()
        .set_len(MAX_SOUNDTRACK_BYTES + 1)
        .unwrap();
    assert!(matches!(import.run(&large), Err(SoundtrackError::TooLarge)));
}

#[test]
fn one_is_composed_and_paid_for_once_and_goes_under_every_video() {
    let s = channel_with(&[Network::YouTube]);
    s.keep(3);
    assert_eq!(s.app.batch_soundtrack_length(s.source).unwrap(), secs(30));
    let (job, id) = compose(&s, Provider::ElevenLabs);
    assert_eq!(job.state(), JobState::Done);
    assert_eq!(s.app.soundtrack_of(&job), Some(id));
    let sent = s.h.music.requests();
    assert_eq!(sent.len(), 1);
    assert_eq!(
        (sent[0].prompt.as_str(), sent[0].length),
        ("calm piano,\n slow", secs(30))
    );

    s.app
        .start_batch(s.source, &under(id), false, BudgetConsent::Ask)
        .unwrap();
    s.run();
    for made in s.made() {
        let laid = music(&s, made.project);
        assert_eq!(laid[0].1, Duration::ZERO, "{laid:?}");
        let ends = s.app.editor_view(made.project).unwrap().duration();
        assert!(laid.last().unwrap().2 <= ends, "it stops with the video");
        let cut = s.app.editor_view(made.project).unwrap().timeline.unwrap();
        assert!(
            cut.ducking([(secs(1), secs(2))]).is_some(),
            "it goes down while someone speaks"
        );
    }
    assert_eq!(s.h.music.requests().len(), 1);
    let paid =
        s.h.db
            .recent_costs(s.app.profile.id, CostPurpose::Music, 50)
            .unwrap();
    assert_eq!(paid.len(), 1);
    // Each video has its own copy.
    s.app.delete_soundtrack(id).unwrap();
    assert_eq!(
        s.app.editor_view(s.made()[0].project).unwrap().problems(),
        []
    );
}

#[test]
fn one_that_may_sing_is_played_before_it_goes_under_anything() {
    let s = channel_with(&[]);
    s.keep(1);
    *s.h.lyria.structure.lock().unwrap() = Some("[Verse]\nWalking home tonight".into());
    let (_, id) = compose(&s, Provider::Gemini);
    let soundtrack = &s.app.soundtracks().unwrap()[0];
    assert!(soundtrack.may_have_vocals() && soundtrack.must_be_heard());
    assert!(matches!(
        s.app.batch_plan(s.source, &under(id), false),
        Err(HighlightError::SoundtrackNotHeard)
    ));
    let played = s.app.play_soundtrack(id).unwrap();
    let file = played._file.0.clone();
    assert!(file.exists());
    drop(played);
    assert!(!file.exists(), "what was written to play it goes with it");
    s.app.batch_plan(s.source, &under(id), false).unwrap();
}

#[test]
fn what_stands_in_the_way_of_composing_is_said_before_anything_is_sent() {
    let mut s = in_a_channel();
    let ask = |s: &Setup, prompt: &str, length| {
        s.app
            .compose_soundtrack(None, prompt, Provider::Gemini, length, BudgetConsent::Ask)
            .map(drop)
    };
    assert!(matches!(
        ask(&s, "  \n", secs(30)),
        Err(SoundtrackError::NoPrompt)
    ));
    assert!(matches!(
        ask(&s, "piano", secs(400)),
        Err(SoundtrackError::NotOffered(Provider::Gemini))
    ));
    s.app.set_budget(Provider::Gemini, "0.0001").unwrap();
    assert!(matches!(
        ask(&s, "piano", secs(30)),
        Err(SoundtrackError::OverBudget(_))
    ));
    s.app.remove_provider_key(Provider::Gemini).unwrap();
    assert!(matches!(
        ask(&s, "piano", secs(30)),
        Err(SoundtrackError::MissingKey(Provider::Gemini))
    ));
    assert!(s.h.lyria.requests().is_empty());

    *s.h.music.failure.lock().unwrap() = Some(ProviderFailure::new(
        ProviderFailureKind::Declined,
        "not this",
    ));
    let (job, _) = compose(&s, Provider::ElevenLabs);
    assert_eq!(job.state(), JobState::Failed);
    assert_eq!(s.app.soundtrack_of(&job), None);
    assert!(s.app.soundtracks().unwrap().is_empty());
}

#[test]
fn a_highlight_takes_another_soundtrack_or_none_and_keeps_its_cut() {
    let s = in_a_channel();
    s.read();
    let (one, two) = (imported(&s, "one.mp3"), imported(&s, "two.mp3"));
    let video = s.make();
    assert!(music(&s, video).is_empty());
    let picture = |s: &Setup| {
        let cut = s.app.editor_view(video).unwrap().timeline.unwrap();
        format!("{:?}", cut.video())
    };
    let before = picture(&s);
    // The first cut takes it as it is made.
    s.app.set_highlight_soundtrack(video, Some(one.id)).unwrap();
    let first = music(&s, video);
    assert!(!first.is_empty());
    assert_eq!(picture(&s), before);

    // One the user edited has it changed in place.
    let mut editor = s.app.open_editor(video).unwrap();
    editor.seek(secs(5));
    let split = EditAction::SplitAtPlayhead {
        reach: Duration::ZERO,
    };
    s.app.edit(&mut editor, split).unwrap();
    let edited = picture(&s);
    s.app.set_highlight_soundtrack(video, Some(two.id)).unwrap();
    let second = music(&s, video);
    assert_ne!(second[0].0, first[0].0);
    assert_eq!(picture(&s), edited);
    s.app.set_highlight_soundtrack(video, None).unwrap();
    assert!(music(&s, video).is_empty());
    assert_eq!(picture(&s), edited);
    assert!(matches!(
        s.app
            .set_highlight_soundtrack(video, Some(SoundtrackId::new())),
        Err(HighlightError::SoundtrackGone)
    ));
}

#[test]
fn a_soundtrack_with_no_room_changes_nothing() {
    let s = in_a_channel();
    s.read();
    let (own, track) = (imported(&s, "own.mp3"), imported(&s, "track.mp3"));
    let video = s.make();
    // The user's own music fills the track from the start.
    let theirs = s
        .app
        .soundtrack_copier()
        .copy(own.id, video)
        .unwrap()
        .unwrap();
    let mut editor = s.app.open_editor(video).unwrap();
    editor.seek(Duration::ZERO);
    let place = EditAction::Place {
        asset: theirs.id,
        track: bardo_domain::Track::Music,
    };
    s.app.edit(&mut editor, place).unwrap();
    let before = music(&s, video);
    assert_eq!(before.len(), 1);
    assert!(matches!(
        s.app.set_highlight_soundtrack(video, Some(track.id)),
        Err(HighlightError::NoRoomForSoundtrack)
    ));
    assert_eq!(music(&s, video), before);
    let kept = s.app.highlight_videos.highlight_video(video).unwrap();
    assert_eq!(kept.unwrap().soundtrack, None);
    assert_eq!(s.app.editor_view(video).unwrap().media.len(), 1);
}

#[test]
fn one_a_video_still_waits_for_stays() {
    let s = channel_with(&[]);
    s.keep(1);
    let soundtrack = imported(&s, "one.mp3");
    s.app
        .start_batch(s.source, &under(soundtrack.id), false, BudgetConsent::Ask)
        .unwrap();
    assert!(matches!(
        s.app.delete_soundtrack(soundtrack.id),
        Err(SoundtrackError::Awaited)
    ));
    s.run();
    s.app.delete_soundtrack(soundtrack.id).unwrap();
    assert!(!music(&s, s.made()[0].project).is_empty());
    // The options kept from last time ask for it no more.
    let kept = s.app.batch_options(s.source).unwrap();
    assert_eq!(kept.options.sound.soundtrack, None);
}
