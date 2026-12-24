use std::path::PathBuf;
use std::time::Duration;

use bardo_domain::{
    BasisKind, CostPurpose, CostRecord, CostRepository, DeclarationDraft, ItemRef, Job, JobState,
    Provider, ReadingRepository, VideoProject,
};
use bardo_media::ffmpeg::{AudioStream, MediaInfo, VideoStream};

use super::*;
use crate::readings::SourceReadingState;
use crate::readings::tests::Listener;
use crate::scenes::tests::Harness;
use crate::testing::arriving;
use crate::{ClipShows, EditAction, Editor};

const LENGTH: u64 = 30 * 60;

fn secs(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

fn stretch(start: u64, end: u64) -> SourceRange {
    SourceRange {
        start: secs(start),
        end: secs(end),
    }
}

struct Setup {
    h: Harness,
    app: Bardo,
    listener: Arc<Listener>,
    video: VideoProject,
    dir: tempfile::TempDir,
}

/// A video with its cut, whose files are on disk too: a map goes by them.
fn setup() -> Setup {
    let listener = Arc::new(Listener::default());
    let mut h = Harness::new();
    h.transcribers = Some(vec![Arc::clone(&listener) as _]);
    let dir = tempfile::tempdir().unwrap();
    h.files.keep_on_disk(dir.path().join("projects"));
    let app = h.start();
    let (video, _) = h.drawn_project(&app);
    Setup {
        h,
        app,
        listener,
        video,
        dir,
    }
}

impl Setup {
    /// A video file of half an hour that holds `contents`.
    fn file(&self, contents: &str, sound: bool) -> PathBuf {
        let path = self.dir.path().join(format!("{contents}.mp4"));
        std::fs::write(&path, contents).unwrap();
        self.h.media.probes.lock().unwrap().insert(
            contents.into(),
            MediaInfo {
                duration: secs(LENGTH),
                video: Some(VideoStream {
                    codec: "h264".into(),
                    width: 1920,
                    height: 1080,
                    frame_rate: (30, 1),
                }),
                audio: sound.then(|| AudioStream {
                    codec: "aac".into(),
                    sample_rate: 48_000,
                    channels: 2,
                }),
            },
        );
        path
    }

    fn import(&self, contents: &str, sound: bool) -> MediaAsset {
        let path = self.file(contents, sound);
        let import = self.app.media_import(self.video.id).unwrap();
        import.run(&path).unwrap()
    }

    fn status(&self, asset: &MediaAsset) -> ReadingStatus {
        self.app
            .footage_status(self.video.id, asset.id)
            .unwrap()
            .expect("looked at as it came in")
    }

    fn read(&self, asset: &MediaAsset, what: FootageReading) -> Job {
        let job = self
            .app
            .read_footage(self.video.id, asset.id, what, BudgetConsent::Ask)
            .unwrap();
        arriving::ended(&self.app, job)
    }

    fn map(&self, asset: &MediaAsset) -> FootageMap {
        self.app.footage_map(self.video.id, asset.id).unwrap()
    }

    fn costs(&self) -> Vec<CostRecord> {
        self.h
            .db
            .recent_costs(self.app.profile().id, CostPurpose::SourceReading, 20)
            .unwrap()
    }
}

#[test]
fn footage_is_read_into_moments_once_its_price_was_shown() {
    let mut s = setup();
    let asset = s.import("interview", true);
    let status = s.status(&asset);
    assert_eq!(status.state, SourceReadingState::NotRead);
    let plan = status.plan.unwrap();
    assert_eq!(plan.sound, secs(LENGTH));
    assert_eq!(plan.provider, Provider::ElevenLabs);
    assert!(!plan.estimate.total().is_zero());
    assert!(s.listener.asked().is_empty());
    // Whole, to mark in with nothing read.
    assert_eq!(s.map(&asset).moments.len(), 1);

    let job = s.read(&asset, FootageReading::SpeechAndShots);
    assert_eq!(job.state(), JobState::Done, "{:?}", job.failure());
    assert_eq!(s.listener.asked(), [(0, LENGTH)]);
    // What it costs is the video's.
    let [cost] = &s.costs()[..] else {
        panic!("one answer costs once");
    };
    assert_eq!(cost.project, Some(s.video.id));
    assert_eq!(cost.channel, s.video.channel);
    assert_eq!(cost.cost.amount(), plan.estimate.total());

    let map = s.map(&asset);
    assert_eq!(s.status(&asset).state, SourceReadingState::Read);
    // The fakes change the shot every minute, and say a word every ten
    // seconds.
    assert!(map.moments.iter().any(|m| m.stretch.start == secs(60)));
    assert_eq!(map.moments[0].stretch.start, Duration::ZERO);
    assert_eq!(map.moments.last().unwrap().stretch.end, secs(LENGTH));
    let word = map.transcript.text.find("w600")[0].start;
    let held = map
        .moments
        .iter()
        .find(|moment| moment.words.contains(&word))
        .unwrap();
    assert!(held.stretch.start <= secs(600) && secs(600) < held.stretch.end);

    // After Bardo is closed, and in another video that has the same file.
    s.app = s.h.start();
    assert_eq!(s.map(&asset), map);
    let again = s.import("interview", true);
    assert_eq!(s.map(&again), map);
    assert!(matches!(
        s.app.read_footage(
            s.video.id,
            again.id,
            FootageReading::SpeechAndShots,
            BudgetConsent::Ask
        ),
        Err(ReadingError::NothingToRead)
    ));
    assert_eq!(s.listener.asked().len(), 1);
}

#[test]
fn the_shots_alone_and_footage_with_no_sound_cost_nothing() {
    let mut s = setup();
    s.app.remove_provider_key(Provider::ElevenLabs).unwrap();
    let silent = s.import("drone", false);
    let plan = s.status(&silent).plan.unwrap();
    assert!(plan.silent && plan.sound.is_zero() && plan.missing_key.is_none());
    assert!(plan.estimate.total().is_zero());
    let job = s.read(&silent, FootageReading::SpeechAndShots);
    assert_eq!(job.state(), JobState::Done, "{:?}", job.failure());
    assert_eq!(s.status(&silent).state, SourceReadingState::Read);
    assert_eq!(s.map(&silent).moments.len(), LENGTH as usize / 60);

    let talk = s.import("talk", true);
    assert!(matches!(
        s.app.read_footage(
            s.video.id,
            talk.id,
            FootageReading::SpeechAndShots,
            BudgetConsent::Ask
        ),
        Err(ReadingError::MissingKey(_))
    ));
    let job = s.read(&talk, FootageReading::Shots);
    assert_eq!(job.state(), JobState::Done, "{:?}", job.failure());
    assert_eq!(job.progress().percent(), 100);
    assert!((s.app.reading_calls_left(&job)).is_some_and(|calls| calls.is_empty()));
    assert_eq!(s.map(&talk).moments.len(), LENGTH as usize / 60);
    // What is said is still to be read, all of it.
    let status = s.status(&talk);
    assert_eq!(status.state, SourceReadingState::NotRead);
    assert!(status.read.missing_shots(status.range).is_empty());
    assert_eq!(status.plan.unwrap().sound, secs(LENGTH));
    assert!(s.listener.asked().is_empty() && s.costs().is_empty());
}

#[test]
fn a_replaced_file_is_mapped_again() {
    let s = setup();
    let asset = s.import("before", true);
    s.read(&asset, FootageReading::SpeechAndShots);
    s.file("after", false);
    let path = s.h.files.path(s.video.id, &asset.file);
    s.h.files.write(s.video.id, &asset.file, b"after").unwrap();
    // A reading of the old file is not taken for the new one's.
    s.app.footage_look().run(&asset).unwrap();
    let status = s.status(&asset);
    assert_eq!(status.state, SourceReadingState::Partly);
    assert!(status.plan.unwrap().silent);
    assert_eq!(s.map(&asset).moments.len(), 1);
    s.read(&asset, FootageReading::SpeechAndShots);
    assert_eq!(s.map(&asset).moments.len(), LENGTH as usize / 60);

    std::fs::remove_file(path).unwrap();
    assert!(matches!(
        s.app.footage_look().run(&asset),
        Err(FootageError::FileMissing)
    ));
    assert!(matches!(
        s.app.footage_player(s.video.id, asset.id),
        Err(ReadingError::FileMissing)
    ));
}

#[test]
fn only_own_and_declared_footage_has_a_map() {
    let s = setup();
    let path = s.file("press", true);
    let declared = s
        .app
        .declared_import(s.video.id)
        .unwrap()
        .run(
            &path,
            &DeclarationDraft {
                basis: BasisKind::MyOwn,
                detail: String::new(),
                credit_line: String::new(),
                notice: String::new(),
                confirmed: true,
            },
        )
        .unwrap();
    let job = s.read(&declared, FootageReading::Shots);
    assert_eq!(job.state(), JobState::Done, "{:?}", job.failure());
    // Removed, it takes along what only it used.
    s.app
        .remove_declared_import(s.video.id, declared.id)
        .unwrap();
    assert!(
        s.h.db
            .read_stretches(s.app.profile().id)
            .unwrap()
            .is_empty()
    );

    let mut found = s.import("bank", true);
    found.id = MediaAssetId::new();
    found.file = MediaAsset::file_name(found.id, "bank.mp4");
    found.source = bardo_domain::AssetSource::Found;
    s.h.db.save_media_asset(&found).unwrap();
    assert!(matches!(
        s.app.footage_status(s.video.id, found.id),
        Err(ReadingError::Source(SourceVideoError::NotFound))
    ));
}

#[test]
fn footage_from_before_the_map_is_looked_at_once() {
    let s = setup();
    let mut asset = s.import("old", true);
    asset.id = MediaAssetId::new();
    let file = MediaAsset::file_name(asset.id, "old.mp4");
    s.h.files.write(s.video.id, &file, b"old").unwrap();
    asset.file = file;
    s.h.db.save_media_asset(&asset).unwrap();
    assert!(
        s.app
            .footage_status(s.video.id, asset.id)
            .unwrap()
            .is_none()
    );
    assert!(s.map(&asset).moments.is_empty());
    s.app.look_at_footage()();
    assert_eq!(s.status(&asset).state, SourceReadingState::NotRead);
}

#[test]
fn a_stretch_picked_on_the_map_goes_on_the_cut_and_undoes() {
    let s = setup();
    // Nothing of it is read: two points are enough.
    let asset = s.import("interview", true);
    let mut editor: Editor = s.app.open_editor(s.video.id).unwrap();
    let before = editor.view().timeline.clone();
    editor.seek(Duration::ZERO);
    s.app
        .edit(
            &mut editor,
            EditAction::PlaceStretch {
                asset: asset.id,
                stretch: stretch(600, 612),
            },
        )
        .unwrap();
    assert_eq!(editor.selection(), Some(ItemRef::video(0)));
    let clip = &editor.view().clips[0];
    assert_eq!(clip.shows, ClipShows::Footage("interview.mp4".into()));
    assert_eq!(clip.duration, secs(12));
    let placed = &editor.view().timeline.as_ref().unwrap().video()[0];
    assert_eq!(placed.start, secs(600));
    assert!(s.listener.asked().is_empty());

    s.app.edit(&mut editor, EditAction::Undo).unwrap();
    assert_eq!(editor.view().timeline, before);
    let far = EditAction::PlaceStretch {
        asset: asset.id,
        stretch: stretch(LENGTH + 5, LENGTH + 9),
    };
    assert!(s.app.edit(&mut editor, far).is_err());
}
