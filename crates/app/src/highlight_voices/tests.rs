//! The voice of a highlight, cleaned and changed: what is sent, what comes
//! back and where it is laid, what is paid once, and that no cut and no
//! caption moves.

use std::ops::Range;
use std::sync::atomic::Ordering;

use bardo_domain::{
    BatchOptions, ContentLanguage, CostRepository, Edge, HighlightOptions, ItemRef, JobState,
    MakingGoal, MakingHalt, MakingStep, Network, ProviderFailure, ProviderFailureKind, ReadingPart,
    ReadingRepository, SoundOptions, SyntheticReason, TranscriptionExtras, VoiceChoice,
};

use super::*;
use crate::EditAction;
use crate::editor::testing::filmed_voice;
use crate::highlight_batches::tests::channel_with;
use crate::highlight_videos::tests::{Setup, in_a_channel};
use crate::render::tests::render_all;
use crate::source_videos::tests::secs;
use crate::testing::arriving;

mod dubs;

const CLEAN: VoiceChoice = VoiceChoice {
    treatment: VoiceTreatment::Clean,
    narrator: None,
    speaker: None,
    language: ContentLanguage::English,
};

/// A channel whose source is read: person 1 speaks, and person 2 in the ten
/// seconds from 70 on.
fn two_people() -> Setup {
    let s = in_a_channel();
    let source = s.app.own_source(s.source).unwrap();
    let words = (0..600)
        .map(|at| ReadWord {
            text: format!("word{at}"),
            start: secs(at),
            end: secs(at + 1),
            speaker: Some(if (70..80).contains(&at) { 2 } else { 1 }),
        })
        .collect();
    let part = ReadingPart {
        range: SourceRange {
            start: Duration::ZERO,
            end: secs(600),
        },
        provider: Provider::ElevenLabs,
        model: "scribe_v2".into(),
        told: TranscriptionExtras::default(),
        words,
        sounds: Vec::new(),
    };
    s.h.db
        .save_reading_part(source.owner, &source.file.fingerprint, &part)
        .unwrap();
    echoing(&s);
    s
}

fn echoing(s: &Setup) {
    s.h.voice_changer.echoes.store(true, Ordering::SeqCst);
    s.h.voice_isolator.echoes.store(true, Ordering::SeqCst);
}

fn changed(s: &Setup, speaker: Option<u32>) -> VoiceChoice {
    VoiceChoice {
        treatment: VoiceTreatment::Change,
        narrator: Some(s.app.voice_narrators(None).unwrap()[0].id),
        speaker,
        language: ContentLanguage::default(),
    }
}

fn treat(s: &Setup, video: VideoProjectId, choice: &VoiceChoice) -> Job {
    s.app
        .treat_voice(video, choice, BudgetConsent::Ask)
        .unwrap();
    arriving::ended(&s.app, s.app.highlight_voice_job(video).unwrap().id())
}

fn piece(s: &Setup, video: VideoProjectId) -> HighlightPiece {
    s.app.piece_of(video).unwrap()
}

/// When the highlight starts in its piece, in seconds: at 60 of the source.
fn starts(s: &Setup, video: VideoProjectId) -> u64 {
    piece(s, video).stretch.start.as_secs()
}

/// How many of its files were made with another voice than it plays.
fn outdated(s: &Setup, video: VideoProjectId) -> usize {
    s.app.render_summary(video).unwrap().outdated
}

/// The sound the highlight plays.
fn plays(s: &Setup, video: VideoProjectId) -> VoiceSound {
    let file = piece(s, video).voice;
    s.h.media.read_voice(&s.h.files.path(video, &file)).unwrap()
}

/// The loudest sample, with its sign, of what plays between two moments of
/// the piece, away from where voices give way to each other.
fn said(sound: &VoiceSound, range: Range<u64>) -> Vec<i16> {
    let mut levels: Vec<i16> = sound
        .mono(&(secs(range.start)..secs(range.end)))
        .chunks(4_800)
        .filter_map(|step| step.get(2_400).copied())
        .collect();
    levels.sort();
    levels.dedup();
    levels
}

/// The cut and what is written over it, but for the file its voice is read
/// from.
fn cut_of(s: &Setup, video: VideoProjectId) -> String {
    let editor = s.app.open_editor(video).unwrap();
    let voice = piece(s, video).voice;
    let plan = editor.preview_plan().unwrap();
    let timeline = &editor.view().timeline;
    format!("{timeline:?} {:?} {:?}", plan.captions, plan.credits).replace(&voice, "VOICE")
}

#[test]
fn another_voice_moves_no_cut_and_no_caption_and_the_first_comes_back_for_free() {
    let s = two_people();
    let video = s.make();
    let before = cut_of(&s, video);
    let filmed = plays(&s, video);
    let choice = changed(&s, None);

    let plan = s.app.voice_plan(video, &choice).unwrap();
    assert!(plan.sound >= secs(30) && plan.sound < secs(33), "{plan:?}");
    assert!(!plan.estimate.total().is_zero() && !plan.missing_key);
    assert!(s.h.voice_changer.requests.lock().unwrap().is_empty());

    assert_eq!(treat(&s, video, &choice).state(), JobState::Done);
    let sent = s.h.voice_changer.requests.lock().unwrap().clone();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].file_name, "voice.wav", "no name of the video's");
    let narrator = &s.app.voice_narrators(None).unwrap()[0];
    assert_eq!(&sent[0].voice, narrator.details.voice());
    assert!(cut_of(&s, video) == before, "the cut moved");
    let new = plays(&s, video);
    assert_eq!(new.duration(), filmed.duration());
    let start = starts(&s, video);
    // The other voice, each word where it was and as loud.
    assert_eq!(said(&new, start..start + 30), [-1_000, 0]);
    // Outside the cut nothing was sent and nothing changed.
    assert_eq!(
        new.mono(&(secs(0)..secs(start - 1))),
        filmed.mono(&(secs(0)..secs(start - 1)))
    );

    let costs = s.h.db.project_costs(video).unwrap();
    assert_eq!(costs.len(), 1);
    assert_eq!(costs[0].purpose, CostPurpose::VoiceChange);

    // Back, and back again: one press each, nothing sent.
    s.app.use_voice(video, None).unwrap();
    assert_eq!(plays(&s, video), filmed);
    assert!(cut_of(&s, video) == before, "the cut moved");
    let plan = s.app.voice_plan(video, &choice).unwrap();
    assert_eq!(
        (plan.sound, plan.estimate.total().is_zero()),
        (secs(0), true)
    );
    s.app
        .treat_voice(video, &choice, BudgetConsent::Ask)
        .unwrap();
    assert_eq!(plays(&s, video), new);
    assert_eq!(s.h.voice_changer.requests.lock().unwrap().len(), 1);
    assert_eq!(s.h.db.project_costs(video).unwrap().len(), 1);
    assert!(s.app.voice_plan(video, &choice).unwrap().in_use);
    assert!(!s.app.voice_plan(video, &CLEAN).unwrap().in_use);
    let view = s.app.highlight_voice(video).unwrap().unwrap();
    assert_eq!(view.choice, choice);
    let voices = view.voices;
    assert_eq!(
        voices.iter().map(|voice| voice.in_use).collect::<Vec<_>>(),
        [false, true]
    );
}

#[test]
fn with_one_person_chosen_the_others_are_not_sent_and_do_not_change() {
    let s = two_people();
    let video = s.make();
    let filmed = plays(&s, video);
    let people = s.app.highlight_voice(video).unwrap().unwrap().people;
    assert_eq!(
        people
            .iter()
            .map(|person| person.number)
            .collect::<Vec<_>>(),
        [1, 2]
    );
    let choice = changed(&s, Some(2));
    assert!(s.app.voice_plan(video, &choice).unwrap().sound <= secs(11));
    treat(&s, video, &choice);
    let sent = s.h.voice_changer.requests.lock().unwrap()[0].bytes;
    assert!(sent < 11 * 96_000, "{sent}");
    let new = plays(&s, video);
    let start = starts(&s, video);
    assert_eq!(said(&new, start + 10..start + 20), [-1_000, 0]);
    for (from, to) in [(0, start + 9), (start + 21, start + 30)] {
        let range = secs(from)..secs(to);
        assert_eq!(new.mono(&range), filmed.mono(&range));
    }
    // Somebody who says nothing in it: nothing to do.
    let nobody = changed(&s, Some(9));
    assert!(matches!(
        s.app.voice_plan(video, &nobody),
        Err(HighlightError::NotHeardThere)
    ));
}

#[test]
fn cleaning_keeps_the_voice_and_says_nothing_of_synthetic_content() {
    let s = two_people();
    let video = s.make();
    render_all(&s.app, video);
    s.write_posts(video);
    assert!(!s.app.export_view(video).unwrap().disclosure);

    treat(&s, video, &CLEAN);
    let start = starts(&s, video);
    assert_eq!(said(&plays(&s, video), start..start + 30), [0, 500]);
    assert_eq!(s.h.voice_isolator.requests.lock().unwrap().len(), 1);
    let view = s.app.export_view(video).unwrap();
    assert!(!view.disclosure && view.synthetic_reasons.is_empty());
    // Its files were made with the voice before.
    assert!(outdated(&s, video) > 0);

    treat(&s, video, &changed(&s, Some(1)));
    let view = s.app.export_view(video).unwrap();
    assert!(view.disclosure);
    assert_eq!(view.synthetic_reasons, [SyntheticReason::ChangedVoice]);
    s.app.use_voice(video, None).unwrap();
    assert!(!s.app.export_view(video).unwrap().disclosure);
    // The first voice is back, and so is the render made with it.
    assert_eq!(outdated(&s, video), 0);
}

#[test]
fn a_part_that_failed_is_asked_for_again_and_the_paid_ones_are_not() {
    let s = two_people();
    // Over six minutes: more than is sent at once.
    let id = s
        .app
        .mark_highlight(s.source, secs(100), secs(480))
        .unwrap();
    let video = s.app.make_highlight(id, false, BudgetConsent::Ask).unwrap();
    s.wait(video);
    let choice = changed(&s, None);
    let whole = s.app.voice_plan(video, &choice).unwrap().sound;
    *s.h.voice_changer.fails_after.lock().unwrap() = Some(1);
    assert_eq!(treat(&s, video, &choice).state(), JobState::Failed);
    let view = s.app.highlight_voice(video).unwrap().unwrap();
    assert_eq!(view.voices.len(), 1);
    assert_eq!(view.job.unwrap().state(), JobState::Failed);
    // What failed is named, and can be asked for again as it was.
    let failed = view.asked.unwrap();
    assert_eq!(failed.treatment(), VoiceTreatment::Change);
    assert_eq!(view.again, Some(choice));
    assert_ne!(view.choice, choice, "it plays what it did before");
    assert_eq!(plays(&s, video), filmed_voice(piece(&s, video).length));
    assert_eq!(s.h.voice_changer.requests.lock().unwrap().len(), 2);
    // The price is of what is left to send.
    let rest = s.app.voice_plan(video, &choice).unwrap().sound;
    assert!(!rest.is_zero() && rest + secs(60) < whole, "{rest:?}");

    assert_eq!(treat(&s, video, &choice).state(), JobState::Done);
    assert_eq!(s.h.voice_changer.requests.lock().unwrap().len(), 3);
    let view = s.app.highlight_voice(video).unwrap().unwrap();
    assert_eq!((view.job, view.asked, view.again), (None, None, None));
    let start = starts(&s, video);
    // Where one part gives way to the next, too.
    assert_eq!(said(&plays(&s, video), start..start + 380), [-1_000, 0]);
    // Nothing of the way there is left in the video's folder.
    let left = s.h.files.list(video).unwrap();
    assert!(left.iter().all(|name| !name.contains(".part")), "{left:?}");
}

#[test]
fn an_answer_that_was_paid_for_is_kept_when_the_voice_is_not() {
    let s = two_people();
    let video = s.make();
    let choice = changed(&s, None);
    s.h.media.voices_failing.store(true, Ordering::SeqCst);
    assert_eq!(treat(&s, video, &choice).state(), JobState::Failed);
    assert_eq!(
        s.app.highlight_voice(video).unwrap().unwrap().voices.len(),
        1
    );
    s.h.media.voices_failing.store(false, Ordering::SeqCst);
    // Nothing is left to pay, so no key and no budget is asked for.
    s.app.set_budget(PROVIDER, "0.0001").unwrap();
    assert_eq!(treat(&s, video, &choice).state(), JobState::Done);
    assert_eq!(s.h.voice_changer.requests.lock().unwrap().len(), 1);
    assert_eq!(s.h.db.project_costs(video).unwrap().len(), 1);
}

#[test]
fn an_answer_shorter_than_what_was_sent_is_refused_and_counted() {
    let s = two_people();
    s.h.voice_isolator.echoes.store(false, Ordering::SeqCst);
    let video = s.make();
    let job = treat(&s, video, &CLEAN);
    assert_eq!(job.state(), JobState::Failed);
    assert_eq!(
        job.failure().unwrap().kind,
        JobFailureKind::UnexpectedAnswer
    );
    assert_eq!(s.h.db.project_costs(video).unwrap().len(), 1);
    assert_eq!(
        s.app.highlight_voice(video).unwrap().unwrap().voices.len(),
        1
    );
}

#[test]
fn a_cut_that_grew_asks_only_for_the_rest() {
    let s = two_people();
    let video = s.make();
    treat(&s, video, &CLEAN);
    assert!(
        s.app
            .highlight_voice(video)
            .unwrap()
            .unwrap()
            .missing
            .is_zero()
    );
    let mut editor = s.app.open_editor(video).unwrap();
    let grow = EditAction::Trim {
        item: ItemRef::narration(0),
        edge: Edge::End,
        to: secs(38),
        reach: Duration::ZERO,
    };
    s.app.edit(&mut editor, grow).unwrap();
    let missing = s.app.highlight_voice(video).unwrap().unwrap().missing;
    assert!(missing > secs(6) && missing < secs(9), "{missing:?}");
    let plan = s.app.rest_of_voice_plan(video).unwrap();
    assert!(plan.sound > secs(6) && plan.sound < secs(10), "{plan:?}");
    s.app.finish_voice(video, BudgetConsent::Ask).unwrap();
    arriving::ended(&s.app, s.app.highlight_voice_job(video).unwrap().id());
    let view = s.app.highlight_voice(video).unwrap().unwrap();
    assert!(view.missing.is_zero());
    assert_eq!(view.voices.len(), 2, "it took the shorter one's place");
    let start = starts(&s, video);
    assert_eq!(said(&plays(&s, video), start..start + 37), [0, 500]);
}

fn batch(voice: VoiceChoice, goal: MakingGoal) -> BatchOptions {
    BatchOptions {
        options: HighlightOptions {
            sound: SoundOptions {
                voice,
                soundtrack: None,
            },
            ..HighlightOptions::default()
        },
        goal,
    }
}

#[test]
fn a_batch_makes_every_voice_before_it_renders_and_counts_it_first() {
    let s = channel_with(&[Network::YouTube]);
    echoing(&s);
    s.keep(3);
    let voiced = batch(changed(&s, None), MakingGoal::Render);
    let plan = s.app.batch_plan(s.source, &voiced, false).unwrap();
    assert!(!plan.estimate.total().is_zero());
    // How much is sent for the voices is said before anything is.
    assert_eq!(plan.voices_cost.total(), plan.estimate.total());
    let as_filmed = batch(VoiceChoice::default(), MakingGoal::Render);
    let without = s.app.batch_plan(s.source, &as_filmed, false).unwrap();
    assert!(without.voices.is_zero() && without.voices_cost.total().is_zero());
    s.app
        .start_batch(s.source, &voiced, false, BudgetConsent::Ask)
        .unwrap();
    s.run();
    assert_eq!(s.h.voice_changer.requests.lock().unwrap().len(), 3);
    let sent: Duration = (s.made().iter())
        .map(|made| {
            let piece = piece(&s, made.project);
            (piece.stretch.end - piece.stretch.start) + secs(1)
        })
        .sum();
    assert!(!plan.voices.is_zero() && plan.voices <= sent, "{plan:?}");
    for made in s.made() {
        let voice = piece(&s, made.project).voice;
        assert_ne!(voice, piece(&s, made.project).first_voice());
        let plan = format!("{:?}", s.h.media.renders.lock().unwrap());
        assert!(plan.contains(&voice), "it was rendered with its new voice");
        assert_eq!(outdated(&s, made.project), 0);
    }
    // Next time the same is offered.
    assert_eq!(
        s.app.batch_options(s.source).unwrap().options.sound,
        voiced.options.sound
    );
}

#[test]
fn a_batch_stops_at_a_voice_it_cannot_make_and_goes_on_from_there() {
    let mut s = channel_with(&[Network::YouTube]);
    echoing(&s);
    s.keep(1);
    let clean = batch(CLEAN, MakingGoal::Render);
    s.app.remove_provider_key(Provider::ElevenLabs).unwrap();
    let plan = s.app.batch_plan(s.source, &clean, false).unwrap();
    assert_eq!(
        plan.missing_keys,
        [(MakingStep::Voice, Provider::ElevenLabs)]
    );
    assert!(matches!(
        s.app
            .start_batch(s.source, &clean, false, BudgetConsent::Ask),
        Err(HighlightError::NoVoiceKey)
    ));
    s.app
        .save_provider_key(Provider::ElevenLabs, "sk_another_key_for_the_tests_0001")
        .unwrap();
    *s.h.voice_isolator.failure.lock().unwrap() = Some(ProviderFailure::new(
        ProviderFailureKind::Declined,
        "not today",
    ));
    s.app
        .start_batch(s.source, &clean, false, BudgetConsent::Ask)
        .unwrap();
    s.run();
    let halted = crate::MadeState::Halted(MakingHalt::Failed {
        step: MakingStep::Voice,
    });
    assert_eq!(s.made()[0].state, halted);
    let words = s.app.batch_halt(s.made()[0].project).unwrap().unwrap();
    assert!(words.starts_with("Its voice was not made."), "{words}");
    *s.h.voice_isolator.failure.lock().unwrap() = None;
    s.app
        .continue_batches(s.source, BudgetConsent::Ask)
        .unwrap();
    s.run();
    assert_eq!(
        s.made()[0].state,
        crate::MadeState::Made(MakingGoal::Render)
    );
}

#[test]
fn a_narrator_that_is_gone_is_asked_for_before_anything_starts() {
    let s = channel_with(&[]);
    s.keep(1);
    let mut options = batch(changed(&s, None), MakingGoal::Edit);
    options.options.sound.voice.narrator = Some(bardo_domain::PersonaId::new());
    assert!(matches!(
        s.app.batch_plan(s.source, &options, false),
        Err(HighlightError::NoNarrator)
    ));
    options.options.sound.voice.speaker = Some(2);
    let there = s
        .app
        .still_there(options, None)
        .unwrap()
        .options
        .sound
        .voice;
    // Person 2 of another video is somebody else.
    assert_eq!((there.narrator, there.speaker), (None, None));
    assert_eq!(there.treatment, VoiceTreatment::Change);
}
