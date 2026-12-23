use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use bardo_domain::{
    ApiKey, CostRecord, CostRepository, HeardSound, HeardWord, JobState, Piece, ProviderFailure,
    ProviderFailureKind, Transcript,
};

use super::*;

#[test]
fn common_sounds_are_named_in_the_interfaces_language() {
    assert_eq!(sound_name("Laughter"), Some(Text::ReadingLaughter));
    assert_eq!(sound_name("audience laughing"), Some(Text::ReadingLaughter));
    assert_eq!(sound_name("applause"), Some(Text::ReadingApplause));
    assert_eq!(sound_name("music"), Some(Text::ReadingMusic));
    assert_eq!(sound_name("door slams"), None);
    assert_eq!(sound_name("laughs and then coughs"), None);
}
use crate::ad_angles::testing::channel;
use crate::scenes::tests::Harness;
use crate::source_videos::tests::{HOUR, Videos, add, project, secs};
use crate::testing::arriving;

/// Hears a word every ten seconds, said by `a` and `b` in turns, and a
/// laugh half a minute in, in the sound the media fake writes. A word is
/// its own moment in the file, in seconds.
#[derive(Default)]
pub(crate) struct Listener {
    google: bool,
    silent: AtomicBool,
    /// Holds answers back while set.
    held: AtomicBool,
    /// What a request fails with, by its number from 0.
    failures: Mutex<HashMap<usize, ProviderFailure>>,
    /// The stretches heard, in seconds of the file.
    asked: Mutex<Vec<(u64, u64)>>,
    extras: Mutex<Vec<TranscriptionExtras>>,
}

impl Listener {
    pub(crate) fn asked(&self) -> Vec<(u64, u64)> {
        self.asked.lock().unwrap().clone()
    }

    /// Holds every answer back until told otherwise.
    pub(crate) fn hold(&self, held: bool) {
        self.held.store(held, Ordering::SeqCst);
    }

    pub(crate) fn lose(&self, request: usize) {
        self.failures.lock().unwrap().insert(
            request,
            ProviderFailure::new(ProviderFailureKind::AnswerLost, "the connection dropped"),
        );
    }
}

impl SpeechTranscriber for Listener {
    fn provider(&self) -> Provider {
        if self.google {
            Provider::Gemini
        } else {
            Provider::ElevenLabs
        }
    }

    fn offer(&self) -> TranscriptionOffer {
        TranscriptionOffer {
            extras: TranscriptionExtras {
                speakers: true,
                sounds: !self.google,
            },
            longest: secs(if self.google { 870 } else { HOUR }),
        }
    }

    fn transcribe(
        &self,
        _key: &ApiKey,
        request: &TranscriptionRequest<'_>,
    ) -> Result<Transcript, ProviderFailure> {
        // Only the sound the media tools wrote is sent, and nothing of the
        // file: not its name either.
        assert_eq!(request.file_name, "sound.mp3");
        assert_eq!(request.language, None);
        let sound = String::from_utf8(request.audio.to_vec()).unwrap();
        let (start, end) = sound.split_once(' ').unwrap();
        let (start, end) = (
            start.parse::<u64>().unwrap() / 1000,
            end.parse::<u64>().unwrap() / 1000,
        );
        let number = {
            let mut asked = self.asked.lock().unwrap();
            asked.push((start, end));
            asked.len() - 1
        };
        self.extras.lock().unwrap().push(request.extras);
        while self.held.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(2));
        }
        if let Some(failure) = self.failures.lock().unwrap().get(&number) {
            return Err(failure.clone());
        }
        let model = "scribe_v2".to_owned();
        if self.silent.load(Ordering::SeqCst) {
            return Ok(Transcript {
                model,
                ..Transcript::default()
            });
        }
        let moments: Vec<u64> = (0..end - start).step_by(10).collect();
        Ok(Transcript {
            words: moments
                .iter()
                .map(|at| HeardWord {
                    text: format!("w{}", start + at),
                    start: secs(*at),
                    end: secs(at + 1),
                })
                .collect(),
            speakers: moments
                .iter()
                .map(|at| Some(if at / 10 % 2 == 0 { "a" } else { "b" }.to_owned()))
                .collect(),
            sounds: request
                .extras
                .sounds
                .then(|| HeardSound {
                    text: "laughter".into(),
                    start: secs(35),
                    end: secs(37),
                })
                .into_iter()
                .collect(),
            model,
        })
    }
}

struct Setup {
    h: Harness,
    app: Bardo,
    listener: Arc<Listener>,
    google: Arc<Listener>,
    files: Videos,
    project: bardo_domain::ProjectId,
}

fn setup() -> Setup {
    let (listener, google) = (
        Arc::new(Listener::default()),
        Arc::new(Listener {
            google: true,
            ..Listener::default()
        }),
    );
    let mut h = Harness::new();
    h.transcribers = Some(vec![Arc::clone(&listener) as _, Arc::clone(&google) as _]);
    let app = h.start();
    let project = project(&app, "Space");
    Setup {
        h,
        app,
        listener,
        google,
        files: Videos::new(),
        project,
    }
}

impl Setup {
    /// A source of `length` seconds.
    fn source(&mut self, length: u64) -> SourceVideoId {
        let path = self.files.file(&self.h, "talk.mp4", "a talk", length);
        add(&mut self.app, &path)
    }

    fn read(&self, id: SourceVideoId) -> Job {
        let job = self.app.read_source(id, BudgetConsent::Ask).unwrap();
        arriving::ended(&self.app, job)
    }

    fn status(&self, id: SourceVideoId) -> ReadingStatus {
        self.app.reading_status(id).unwrap()
    }

    fn costs(&self) -> Vec<CostRecord> {
        self.h
            .db
            .recent_costs(self.app.profile().id, CostPurpose::SourceReading, 20)
            .unwrap()
    }

    fn set_range(&mut self, id: SourceVideoId, start: &str, end: &str) {
        let mut form = self.app.source_video_form(id).unwrap();
        form.range_start = start.into();
        form.range_end = end.into();
        self.app.save_source_video(&form).unwrap();
    }

    /// Bardo closed and opened again.
    fn restart(&mut self) {
        self.app = self.h.start();
        self.app.switch_project(self.project).unwrap();
    }
}

fn said(transcript: &SourceTranscript) -> Vec<&str> {
    transcript
        .text
        .words
        .iter()
        .map(|word| word.text.as_str())
        .collect()
}

#[test]
fn a_reading_says_what_it_sends_and_costs_before_anything_is_sent() {
    let mut s = setup();
    let channel = channel(&s.app);
    let id = s.source(30 * 60);
    let status = s.status(id);
    assert_eq!(status.state, SourceReadingState::NotRead);
    let plan = status.plan.unwrap();
    assert_eq!(plan.sound, secs(30 * 60));
    assert_eq!(plan.provider, Provider::ElevenLabs);
    assert!(plan.tells.speakers && plan.tells.sounds && !plan.extends);
    assert_eq!(plan.missing_key, None);
    assert!(s.listener.asked().is_empty());
    assert!(s.h.media.sound_parts.lock().unwrap().is_empty());

    let job = s.read(id);
    assert_eq!(job.state(), JobState::Done, "{:?}", job.failure());
    assert_eq!(s.listener.asked(), [(0, 30 * 60)]);
    let [cost] = &s.costs()[..] else {
        panic!("one answer costs once");
    };
    assert_eq!(cost.usage.audio_seconds, 30 * 60);
    assert_eq!(cost.channel, Some(channel.id));
    assert_eq!(cost.cost.amount(), plan.estimate.total());

    let status = s.status(id);
    assert_eq!(status.state, SourceReadingState::Read);
    assert!(status.plan.is_none() && status.job.is_none());
    assert_eq!(
        s.app.source_videos().unwrap()[0].reading,
        SourceReadingState::Read
    );
    let transcript = s.app.source_transcript(id).unwrap();
    assert_eq!(transcript.text.words.len(), 180);
    assert_eq!(transcript.text.sounds[0].text, "laughter");
    assert_eq!(transcript.text.shots.len(), 29);
    assert_eq!(transcript.people.len(), 2);
    assert!(transcript.untold.is_empty());
    assert!(transcript.text.passages[0].pieces.contains(&Piece::Word(0)));
}

#[test]
fn a_lost_answer_costs_one_part_and_the_rest_is_never_sent_again() {
    let mut s = setup();
    let id = s.source(2 * HOUR);
    s.listener.lose(1);
    let job = s.read(id);
    assert_eq!(job.failure().unwrap().kind, JobFailureKind::AnswerLost);
    // Cut at the pause before the hour.
    assert_eq!(s.listener.asked(), [(0, 3590), (3590, 7180)]);
    // The lost answer may have been billed: it counts.
    assert_eq!(s.costs().len(), 2);
    let status = s.status(id);
    assert_eq!(status.state, SourceReadingState::Partly);
    assert_eq!(status.job.map(|job| job.id()), Some(job.id()));
    let plan = status.plan.unwrap();
    assert!(plan.extends);
    assert_eq!(plan.sound, secs(2 * HOUR - 3590));

    // What is read can be used meanwhile, also after Bardo is closed.
    s.restart();
    assert_eq!(s.app.source_transcript(id).unwrap().text.words.len(), 359);
    let again = arriving::retried(&s.app, job.id());
    assert_eq!(again.state(), JobState::Done, "{:?}", again.failure());
    assert_eq!(s.listener.asked()[2..], [(3590, 7180), (7180, 7200)]);
    assert_eq!(s.costs().len(), 4);
    let transcript = s.app.source_transcript(id).unwrap();
    assert_eq!(transcript.text.words.len(), 720);
    // Each part's speakers are their own until the user says otherwise.
    assert_eq!(transcript.people.len(), 6);
}

#[test]
fn a_file_is_read_once_whatever_asks_for_it() {
    let mut s = setup();
    let id = s.source(20 * 60);
    s.read(id);
    assert!(matches!(
        s.app.read_source(id, BudgetConsent::Ask),
        Err(ReadingError::NothingToRead)
    ));
    // In another project, and after the first source is gone.
    project(&s.app, "Ocean");
    let other = s.source(20 * 60);
    assert_eq!(s.status(other).state, SourceReadingState::Read);
    s.app.remove_source_video(id).unwrap();
    assert_eq!(s.status(other).state, SourceReadingState::Read);
    // The last one takes it along.
    s.app.remove_source_video(other).unwrap();
    let again = s.source(20 * 60);
    assert_eq!(s.status(again).state, SourceReadingState::NotRead);
    assert_eq!(s.listener.asked().len(), 1);
}

#[test]
fn a_longer_range_reads_only_what_is_new() {
    let mut s = setup();
    let id = s.source(HOUR);
    s.set_range(id, "0:10:00", "0:20:00");
    s.read(id);
    assert_eq!(s.listener.asked(), [(600, 1200)]);
    assert_eq!(
        said(&s.app.source_transcript(id).unwrap())[..2],
        ["w600", "w610"]
    );

    s.set_range(id, "0:05:00", "0:25:00");
    let status = s.status(id);
    assert_eq!(status.state, SourceReadingState::Partly);
    assert_eq!(status.plan.unwrap().sound, secs(600));
    s.read(id);
    assert_eq!(s.listener.asked()[1..], [(300, 600), (1200, 1500)]);
    assert_eq!(
        *s.h.media.shot_looks.lock().unwrap(),
        [
            (secs(600), secs(600)),
            (secs(300), secs(300)),
            (secs(1200), secs(300))
        ]
    );
    let transcript = s.app.source_transcript(id).unwrap();
    assert_eq!(transcript.text.words.len(), 120);
    // A shorter one shows less, and is read.
    s.set_range(id, "0:12:00", "0:14:00");
    assert_eq!(s.status(id).state, SourceReadingState::Read);
    assert_eq!(s.app.source_transcript(id).unwrap().text.words.len(), 12);
}

#[test]
fn google_hears_in_shorter_parts_and_says_what_it_cannot_tell() {
    let mut s = setup();
    s.app
        .set_transcription_provider(TranscriptionProvider::Google)
        .unwrap();
    let id = s.source(20 * 60);
    let plan = s.status(id).plan.unwrap();
    assert_eq!(plan.provider, Provider::Gemini);
    assert!(plan.tells.speakers && !plan.tells.sounds);
    // The job keeps the provider its estimate was for.
    let job = s.app.read_source(id, BudgetConsent::Ask).unwrap();
    s.app
        .set_transcription_provider(TranscriptionProvider::ElevenLabs)
        .unwrap();
    assert_eq!(arriving::ended(&s.app, job).state(), JobState::Done);
    assert_eq!(s.google.asked(), [(0, 860), (860, 1200)]);
    assert!(s.listener.asked().is_empty());
    let transcript = s.app.source_transcript(id).unwrap();
    assert!(transcript.text.sounds.is_empty());
    assert_eq!(
        transcript.untold,
        [Untold {
            provider: Provider::Gemini,
            speakers: false,
            sounds: true,
        }]
    );
}

#[test]
fn a_reading_stopped_while_an_answer_is_out_keeps_it() {
    let mut s = setup();
    let id = s.source(2 * HOUR);
    s.listener.held.store(true, Ordering::SeqCst);
    let job = s.app.read_source(id, BudgetConsent::Ask).unwrap();
    arriving::wait_until("the first part is out", || s.listener.asked().len() == 1);
    assert!(matches!(s.status(id).state, SourceReadingState::Reading(_)));
    assert!(matches!(
        s.app.read_source(id, BudgetConsent::Ask),
        Err(ReadingError::Busy)
    ));
    s.app.cancel_job(job).unwrap();
    // Said on both screens until the answer is in.
    assert_eq!(s.status(id).state, SourceReadingState::Stopping);
    assert_eq!(
        s.app.source_videos().unwrap()[0].reading,
        SourceReadingState::Stopping
    );
    s.listener.held.store(false, Ordering::SeqCst);
    assert_eq!(arriving::ended(&s.app, job).state(), JobState::Cancelled);
    assert_eq!(s.listener.asked().len(), 1);
    assert_eq!(s.costs().len(), 1);
    let status = s.status(id);
    assert_eq!(status.state, SourceReadingState::Partly);
    assert_eq!(status.plan.unwrap().sound, secs(2 * HOUR - 3590));
    assert_eq!(s.read(id).state(), JobState::Done);
    assert_eq!(s.listener.asked()[1].0, 3590);
}

#[test]
fn only_the_shots_left_cost_nothing_and_need_no_key() {
    let mut s = setup();
    let id = s.source(20 * 60);
    s.h.media.copy_hold.store(true, Ordering::SeqCst);
    let job = s.app.read_source(id, BudgetConsent::Ask).unwrap();
    arriving::wait_until("shots are looked for", || {
        !s.h.media.shot_looks.lock().unwrap().is_empty()
    });
    s.app.cancel_job(job).unwrap();
    assert_eq!(arriving::ended(&s.app, job).state(), JobState::Cancelled);
    s.h.media.copy_hold.store(false, Ordering::SeqCst);
    s.app.remove_provider_key(Provider::ElevenLabs).unwrap();

    let plan = s.status(id).plan.unwrap();
    assert!(plan.sound.is_zero() && plan.estimate.total().is_zero());
    assert_eq!(plan.missing_key, None);
    assert_eq!(s.read(id).state(), JobState::Done);
    assert_eq!(s.listener.asked().len(), 1);
    assert_eq!(s.app.source_transcript(id).unwrap().text.shots.len(), 19);
}

#[test]
fn a_source_removed_while_it_is_read_leaves_nothing() {
    let mut s = setup();
    let id = s.source(2 * HOUR);
    s.listener.held.store(true, Ordering::SeqCst);
    let job = s.app.read_source(id, BudgetConsent::Ask).unwrap();
    arriving::wait_until("the first part is out", || s.listener.asked().len() == 1);
    s.app.remove_source_video(id).unwrap();
    s.listener.held.store(false, Ordering::SeqCst);
    assert_eq!(arriving::ended(&s.app, job).state(), JobState::Cancelled);
    // Paid for all the same, and nothing more is.
    assert_eq!(s.costs().len(), 1);
    assert_eq!(s.listener.asked().len(), 1);
    let again = s.source(2 * HOUR);
    assert_eq!(s.status(again).state, SourceReadingState::NotRead);
}

#[test]
fn what_stands_in_the_way_is_said_before_anything_is_sent() {
    let mut s = setup();
    let id = s.source(30 * 60);
    let path = s.app.source_videos().unwrap()[0].path.clone().unwrap();

    s.app.set_budget(Provider::ElevenLabs, "0.01").unwrap();
    assert!(matches!(
        s.app.read_source(id, BudgetConsent::Ask),
        Err(ReadingError::OverBudget(_))
    ));
    s.app.remove_budget(Provider::ElevenLabs).unwrap();

    s.app.remove_provider_key(Provider::ElevenLabs).unwrap();
    assert_eq!(
        s.status(id).plan.unwrap().missing_key,
        Some(TranscriptionProvider::ElevenLabs)
    );
    assert!(matches!(
        s.app.read_source(id, BudgetConsent::Ask),
        Err(ReadingError::MissingKey(TranscriptionProvider::ElevenLabs))
    ));
    s.app
        .save_provider_key(Provider::ElevenLabs, crate::scenes::tests::ELEVENLABS_KEY)
        .unwrap();

    // Another file took its place: it is not read as the one chosen.
    std::fs::write(&path, "another talk").unwrap();
    let job = s.read(id);
    let failure = job.failure().unwrap();
    assert_eq!(failure.kind, JobFailureKind::Files);
    assert!(!failure.detail.contains("talk.mp4"), "{}", failure.detail);

    std::fs::remove_file(&path).unwrap();
    assert!(matches!(
        s.app.read_source(id, BudgetConsent::Ask),
        Err(ReadingError::FileMissing)
    ));
    assert!(s.listener.asked().is_empty());
    assert!(s.costs().is_empty());
}

#[test]
fn speakers_are_named_joined_and_separated_for_good() {
    let mut s = setup();
    let id = s.source(2 * HOUR);
    s.read(id);
    s.app.name_speaker(id, 1, "  Dana \n Reyes ").unwrap();
    s.app.join_speakers(id, 3, 1).unwrap();
    s.restart();
    let transcript = s.app.source_transcript(id).unwrap();
    assert_eq!(transcript.people.len(), 5);
    assert_eq!(transcript.name(1), Some("Dana Reyes"));
    assert_eq!(transcript.people[0].joined, [3]);
    assert!(transcript.text.words.iter().all(|w| w.speaker != Some(3)));

    s.app.separate_speaker(id, 3).unwrap();
    s.app.name_speaker(id, 1, " ").unwrap();
    let transcript = s.app.source_transcript(id).unwrap();
    assert_eq!(transcript.people.len(), 6);
    assert_eq!(transcript.name(1), None);
    assert!(matches!(
        s.app.name_speaker(id, 99, "Nobody"),
        Err(ReadingError::NoSpeaker)
    ));
}

#[test]
fn a_silent_stretch_is_read_too() {
    let mut s = setup();
    let id = s.source(10 * 60);
    s.listener.silent.store(true, Ordering::SeqCst);
    assert_eq!(s.read(id).state(), JobState::Done);
    assert_eq!(s.status(id).state, SourceReadingState::Read);
    let transcript = s.app.source_transcript(id).unwrap();
    assert!(transcript.heard && transcript.text.words.is_empty());
}

#[test]
fn the_player_waits_and_plays_from_the_moment_asked_for() {
    let mut s = setup();
    let id = s.source(HOUR);
    s.set_range(id, "0:10:00", "0:20:00");
    let mut player = s.app.source_player(id).unwrap();
    assert!(!player.is_playing());
    assert_eq!(player.position(), secs(600));
    assert!(s.h.media.previews().is_empty());

    player.play_from(secs(700));
    let calls = s.h.media.previews();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].from, secs(700));
    let mut now = Instant::now();
    let deadline = now + secs(30);
    while player.tick(now).is_none() {
        assert!(Instant::now() < deadline, "no picture came");
        std::thread::sleep(Duration::from_millis(2));
        now = Instant::now();
    }
    assert!(player.position() >= secs(700));
    player.stop();
    player.resume();
    assert!(s.h.media.previews()[1].from >= secs(700));
}
