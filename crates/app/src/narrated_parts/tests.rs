//! What a narrator says around a highlight: that its text waits for the
//! user, that it plays over the source silenced and captioned, that it is
//! read again only when asked, and that taking it out leaves nothing.
//!
//! The words of the source are `word0`, `word1` and so on, one a second, and
//! the highlight is made of those from 60 to 90.

use bardo_domain::{
    BatchOptions, CostRepository, HighlightOptions, MakingGoal, MakingHalt, MakingStep, Network,
    PersonaDraft, PersonaRepository, ProviderFailure, ProviderFailureKind, SyntheticReason,
};
use bardo_media::ffmpeg::{ClipSource, RenderPlan};

use super::*;
use crate::highlight_batches::MadeState;
use crate::highlight_batches::tests::channel_with;
use crate::highlight_videos::tests::{Setup, in_a_channel};
use crate::render::tests::render_all;
use crate::source_videos::tests::secs;
use crate::testing::arriving;

const OPENING: PartPlace = PartPlace::Opening;
const CLOSING: PartPlace = PartPlace::Closing;

fn narrator(s: &Setup) -> Persona {
    s.app.part_narrators(None).unwrap().remove(0)
}

/// A highlight that is cut, in a channel, whose parts read in five seconds.
fn cut() -> (Setup, VideoProjectId) {
    let s = in_a_channel();
    s.read();
    let video = s.make();
    *s.h.speech.length.lock().unwrap() = secs(5);
    (s, video)
}

/// What the text provider answered, recorded: a text, the sentences it
/// rests on and whether it is the channel's view.
fn answers(s: &Setup, text: &str, sentences: &[i64], view: bool) {
    let answer = serde_json::json!({"text": text, "sentences": sentences, "view": view});
    s.h.text.answers.lock().unwrap().push(answer.to_string());
}

fn ended(s: &Setup, video: VideoProjectId, place: PartPlace) -> Job {
    let (job, _) = s.app.part_job(video, place).unwrap();
    arriving::ended(&s.app, job.id())
}

fn draft(s: &Setup, kind: PartKind) -> PartDraft {
    PartDraft {
        kind,
        narrator: Some(narrator(s).id),
    }
}

fn write(s: &Setup, video: VideoProjectId, place: PartPlace, kind: PartKind) -> Job {
    s.app
        .write_part(video, place, draft(s, kind), BudgetConsent::Ask)
        .unwrap();
    ended(s, video, place)
}

fn read(s: &Setup, video: VideoProjectId, place: PartPlace) -> Job {
    s.app.read_part(video, place, BudgetConsent::Ask).unwrap();
    ended(s, video, place)
}

/// Types `text` at `place` and has it read by the first narrator.
fn said(s: &Setup, video: VideoProjectId, place: PartPlace, text: &str) {
    s.app.set_part_text(video, place, text).unwrap();
    let narrator = PartChange::Narrator(Some(narrator(s).id));
    s.app.change_part(video, place, narrator).unwrap();
    assert_eq!(read(s, video, place).state(), JobState::Done);
}

fn at(s: &Setup, video: VideoProjectId, place: PartPlace) -> PartView {
    s.app
        .highlight_parts(video)
        .unwrap()
        .unwrap()
        .at(place)
        .clone()
}

fn part(s: &Setup, video: VideoProjectId, place: PartPlace) -> NarratedPart {
    at(s, video, place).part.unwrap()
}

/// The cut as it is rendered, once what it is shown with is ready.
fn plan(s: &Setup, video: VideoProjectId) -> RenderPlan {
    // Opening it asks for what it is shown with.
    s.app.open_editor(video).unwrap();
    arriving::wait_until("the jobs end", || {
        s.app.jobs().iter().all(|job| !s.app.at_work(job))
    });
    let editor = s.app.open_editor(video).unwrap();
    editor.preview_plan().unwrap()
}

/// When each file's sound plays, in seconds: `true` for a narrator's.
fn heard(plan: &RenderPlan) -> Vec<(bool, u64, u64)> {
    let mut heard: Vec<_> = plan
        .audio
        .iter()
        .flat_map(|track| &track.clips)
        .map(|clip| {
            let narrated = clip.source.to_string_lossy().contains("narrated-");
            let end = clip.at + clip.duration;
            (
                narrated,
                clip.at.as_secs(),
                end.as_millis().div_ceil(1_000) as u64,
            )
        })
        .collect();
    heard.sort_by_key(|(_, at, _)| *at);
    heard
}

/// What is captioned before `end`.
fn captioned(plan: &RenderPlan, from: Duration, end: Duration) -> String {
    let lines = &plan.captions.as_ref().unwrap().lines;
    lines
        .iter()
        .filter(|line| line.at >= from && line.at < end)
        .map(|line| line.text.replace('\n', " "))
        .collect::<Vec<_>>()
        .join(" ")
}

fn length(plan: &RenderPlan) -> Duration {
    plan.video.iter().map(|clip| clip.duration).sum()
}

#[test]
fn a_text_is_written_from_the_highlight_and_waits_for_the_user() {
    let (s, video) = cut();
    let before = plan(&s, video);
    let question = draft(&s, PartKind::Question);
    let asked = s
        .app
        .part_plan(video, OPENING, PartStep::Write, question)
        .unwrap();
    assert!(!asked.estimate.total().is_zero() && asked.missing_key.is_none());
    assert!(s.h.text.requests().is_empty(), "an estimate sends nothing");

    answers(&s, "Why would anyone wait?", &[1], false);
    assert_eq!(
        write(&s, video, OPENING, PartKind::Question).state(),
        JobState::Done
    );
    let requests = s.h.text.requests();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].prompt.contains("a question:"));
    assert!(requests[0].prompt.contains("Language: English."));
    assert!(requests[0].prompt.contains("word60") && !requests[0].prompt.contains("word59 "));
    assert!(requests[0].prompt.contains(narrator(&s).details.name()));

    let written = part(&s, video, OPENING);
    assert_eq!(written.text, "Why would anyone wait?");
    assert!(matches!(&written.basis, PartBasis::Said(said) if said[0].starts_with("word6")));
    assert!(written.waits());
    assert!(
        s.h.speech.requests().is_empty(),
        "nobody asked for it aloud"
    );
    assert_eq!(plan(&s, video), before, "the cut goes on as it was");
    let costs = s.h.db.project_costs(video).unwrap();
    assert_eq!(costs.len(), 1);
    assert_eq!(costs[0].purpose, CostPurpose::NarratedPart);
}

/// Answers as they were given for the same highlight: what each says that
/// the highlight does not.
#[test]
fn what_the_highlight_does_not_say_is_marked() {
    let (s, video) = cut();
    let names = |names: &[&str]| {
        PartBasis::Unfounded(names.iter().map(|name| (*name).to_owned()).collect())
    };
    for (text, sentences, view, basis) in [
        // Nobody in it is called Clara and no year is told.
        (
            "It all started when Clara left in 2009.",
            &[1][..],
            false,
            names(&["Clara", "2009"]),
        ),
        // Calling it a view does not let a made up fact through.
        ("We think Clara was right.", &[], true, names(&["Clara"])),
        (
            "We think this is the wrong way round.",
            &[],
            true,
            PartBasis::View,
        ),
        // It rests on nothing, or on a sentence that is not there.
        ("This changed everything.", &[], false, names(&[])),
        (
            "This changed everything.",
            &[0, 9_000, -3],
            false,
            names(&[]),
        ),
    ] {
        answers(&s, text, sentences, view);
        write(&s, video, OPENING, PartKind::Context);
        let written = part(&s, video, OPENING);
        assert_eq!((written.text.as_str(), &written.basis), (text, &basis));
        assert!(written.waits());
    }
    // The source's author and the title are what the video says of itself.
    answers(&s, "Ana on why nobody saves first.", &[1], false);
    write(&s, video, OPENING, PartKind::Context);
    assert!(part(&s, video, OPENING).basis.holds());
}

#[test]
fn a_covered_word_goes_out_covered() {
    let (s, video) = cut();
    let mut editor = s.app.open_editor(video).unwrap();
    s.app
        .save_word_list(
            bardo_domain::WordList::Masked,
            &["word61".into(), "nobody".into()],
        )
        .unwrap();
    let choice = bardo_domain::TouchChoice {
        masks: true,
        ..Default::default()
    };
    s.app.choose_touches(&mut editor, &choice).unwrap();
    answers(&s, "Why would anyone wait?", &[1], false);
    write(&s, video, OPENING, PartKind::Question);
    let prompt = &s.h.text.requests()[0].prompt;
    assert!(
        prompt.contains("word60") && !prompt.contains("word61"),
        "{prompt}"
    );
    assert!(!prompt.to_lowercase().contains("nobody"), "{prompt}");
}

#[test]
fn an_opening_plays_first_captioned_and_with_the_source_silent() {
    let (s, video) = cut();
    let before = plan(&s, video);
    said(&s, video, OPENING, "Here is why it matters");
    assert_eq!(s.h.speech.requests()[0].text, "Here is why it matters");
    assert!(at(&s, video, OPENING).in_cut);

    let with = plan(&s, video);
    let opening = with.video[0].duration;
    assert!(opening >= secs(5) && opening < secs(7), "{opening:?}");
    assert_eq!(length(&with), length(&before) + opening);
    assert!(matches!(with.video[0].source, ClipSource::Held { .. }));
    // The narrator alone, then the source alone.
    let heard = heard(&with);
    assert!(heard[0].0 && heard[0].1 == 0, "{heard:?}");
    for (narrated, from, _) in &heard[1..] {
        assert!(!narrated && *from >= 5, "{heard:?}");
    }
    assert_eq!(
        captioned(&with, Duration::ZERO, opening).to_lowercase(),
        "here is why it matters"
    );
    // After it, everything as it was, later.
    assert_eq!(
        captioned(&with, opening, length(&with)),
        captioned(&before, Duration::ZERO, length(&before))
    );
}

#[test]
fn a_closing_plays_last_and_both_leave_the_stretch_between() {
    let (s, video) = cut();
    let before = plan(&s, video);
    said(&s, video, CLOSING, "What would you do");
    let with = plan(&s, video);
    let end = length(&before);
    let shows =
        |plan: &RenderPlan, clip: usize| matches!(plan.video[clip].source, ClipSource::Held { .. });
    assert!(shows(&with, with.video.len() - 1) && !shows(&with, 0));
    let last = heard(&with).last().copied().unwrap();
    assert!(last.0 && last.1 >= end.as_secs(), "{last:?}");
    assert_eq!(
        captioned(&with, end, length(&with)).to_lowercase(),
        "what would you do"
    );

    said(&s, video, OPENING, "Here is why it matters");
    let both = plan(&s, video);
    assert!(shows(&both, 0) && shows(&both, both.video.len() - 1));
    let voices: Vec<bool> = heard(&both)
        .iter()
        .map(|(narrated, ..)| *narrated)
        .collect();
    assert_eq!(voices.iter().filter(|narrated| **narrated).count(), 2);
    assert!(voices[0] && voices[voices.len() - 1]);
}

#[test]
fn what_the_picture_does_changes_for_free() {
    let (s, video) = cut();
    said(&s, video, OPENING, "Here is why it matters");
    let source = |backdrop| {
        let change = PartChange::Backdrop(backdrop);
        s.app.change_part(video, OPENING, change).unwrap();
        plan(&s, video).video[0].source.clone()
    };
    let held = |source: &ClipSource| match source {
        ClipSource::Held { blurred, .. } => Some(*blurred),
        _ => None,
    };
    assert_eq!(held(&source(PartBackdrop::Held)), Some(false));
    assert_eq!(held(&source(PartBackdrop::Blurred)), Some(true));
    // Muted, the source goes on under it, and stays silent.
    assert_eq!(held(&source(PartBackdrop::Muted)), None);
    assert_eq!(s.h.speech.requests().len(), 1);
}

#[test]
fn changed_text_is_read_again_after_an_estimate_and_removing_it_leaves_nothing() {
    let (s, video) = cut();
    let before = plan(&s, video);
    said(&s, video, OPENING, "Here is why it matters");
    let first = part(&s, video, OPENING).read.unwrap().file;

    s.app
        .set_part_text(video, OPENING, "Nobody told her that")
        .unwrap();
    // The cut plays what was read until the new text is.
    assert!(plan(&s, video) != before && part(&s, video, OPENING).waits());
    let asked = s
        .app
        .part_plan(video, OPENING, PartStep::Read, PartDraft::default())
        .unwrap();
    assert!(!asked.estimate.total().is_zero());
    assert_eq!(s.h.speech.requests().len(), 1);
    read(&s, video, OPENING);
    assert_eq!(s.h.speech.requests().len(), 2);
    let with = plan(&s, video);
    assert_eq!(
        captioned(&with, Duration::ZERO, with.video[0].duration).to_lowercase(),
        "nobody told her that"
    );
    assert!(!s.h.files.exists(video, &first), "the old reading is gone");

    s.app.remove_part(video, OPENING).unwrap();
    assert_eq!(plan(&s, video), before);
    assert_eq!(at(&s, video, OPENING).part, None);
    let left = s.h.files.list(video).unwrap();
    assert!(
        left.iter().all(|name| !name.contains("narrated-")),
        "{left:?}"
    );
}

#[test]
fn a_cut_edited_with_an_opening_in_it_is_as_edited_without_it() {
    let (s, video) = cut();
    said(&s, video, OPENING, "Here is why it matters");
    let mut editor = s.app.open_editor(video).unwrap();
    let end = length(&plan(&s, video));
    let shorter = crate::EditAction::Trim {
        item: bardo_domain::ItemRef::narration(1),
        edge: bardo_domain::Edge::End,
        to: end - secs(4),
        reach: Duration::ZERO,
    };
    s.app.edit(&mut editor, shorter).unwrap();
    let with = plan(&s, video);
    s.app.remove_part(video, OPENING).unwrap();
    let without = plan(&s, video);
    assert_eq!(length(&with), length(&without) + with.video[0].duration);
    assert!(length(&without) < secs(29));
}

#[test]
fn an_opening_leaves_the_cut_and_comes_back_without_being_read_again() {
    let (s, video) = cut();
    let before = plan(&s, video);
    said(&s, video, OPENING, "Here is why it matters");
    let with = plan(&s, video);
    s.app.play_part(video, OPENING, false).unwrap();
    assert_eq!(plan(&s, video), before);
    assert!(!at(&s, video, OPENING).in_cut);
    s.app.play_part(video, OPENING, true).unwrap();
    assert_eq!(plan(&s, video), with);
    assert_eq!(s.h.speech.requests().len(), 1);
}

#[test]
fn a_realistic_narrator_is_disclosed_while_the_cut_plays_them() {
    let (s, video) = cut();
    let mut persona = narrator(&s);
    let disclosed = |s: &Setup| s.app.export_view(video).unwrap().synthetic_reasons;
    said(&s, video, OPENING, "Here is why it matters");
    render_all(&s.app, video);
    s.write_posts(video);
    assert!(disclosed(&s).is_empty(), "this voice fools nobody");

    persona.details = bardo_domain::PersonaDetails::validate(PersonaDraft {
        realistic_voice: true,
        ..PersonaDraft::from(&persona.details)
    })
    .unwrap();
    PersonaRepository::save(&*s.h.db, &persona).unwrap();
    said(&s, video, OPENING, "Here is why it all matters");
    assert_eq!(disclosed(&s), [SyntheticReason::NarratedPart]);
    s.app.play_part(video, OPENING, false).unwrap();
    assert!(disclosed(&s).is_empty());
}

#[test]
fn a_part_that_failed_is_asked_for_again_and_what_is_paid_is_not() {
    let (s, video) = cut();
    s.app
        .set_part_text(
            video,
            OPENING,
            "She said it first. Then everybody else did.",
        )
        .unwrap();
    let named = PartChange::Narrator(Some(narrator(&s).id));
    s.app.change_part(video, OPENING, named).unwrap();
    *s.h.speech.max_chars.lock().unwrap() = 30;
    *s.h.speech.fail_at.lock().unwrap() = Some(1);
    assert_eq!(read(&s, video, OPENING).state(), JobState::Done);
    // Only the half that failed was sent again.
    let sent = s.h.speech.requests();
    assert_eq!(sent.len(), 3);
    assert_eq!(sent[1].text, sent[2].text);
    assert_eq!(s.h.db.project_costs(video).unwrap().len(), 2);
    let left = s.h.files.list(video).unwrap();
    assert!(left.iter().all(|name| !name.contains(".part")), "{left:?}");

    // One the provider refuses stays there to be asked for again.
    *s.h.speech.failure.lock().unwrap() = Some(ProviderFailure::new(
        ProviderFailureKind::Declined,
        "not today",
    ));
    s.app
        .set_part_text(video, OPENING, "She said it first.")
        .unwrap();
    assert_eq!(read(&s, video, OPENING).state(), JobState::Failed);
    let view = at(&s, video, OPENING);
    assert!(matches!(view.job, Some((PartStep::Read, _))));
    assert!(view.in_cut, "what was read before plays on");
    *s.h.speech.failure.lock().unwrap() = None;
    assert_eq!(read(&s, video, OPENING).state(), JobState::Done);
    assert_eq!(at(&s, video, OPENING).job, None);
    assert_eq!(s.h.db.project_costs(video).unwrap().len(), 3);

    // Writing: an answer nobody can use is billed, and says so.
    s.h.text.answers.lock().unwrap().push("no idea".into());
    let job = write(&s, video, CLOSING, PartKind::View);
    assert_eq!(
        job.failure().unwrap().kind,
        JobFailureKind::UnexpectedAnswer
    );
    assert_eq!(s.h.db.project_costs(video).unwrap().len(), 4);
}

#[test]
fn a_missing_key_or_a_budget_is_said_before_anything_is_sent() {
    let (mut s, video) = cut();
    let write = |s: &Setup, consent| {
        s.app
            .write_part(video, OPENING, PartDraft::default(), consent)
    };
    s.app.set_budget(Provider::Claude, "0.0001").unwrap();
    assert!(matches!(
        write(&s, BudgetConsent::Ask),
        Err(HighlightError::OverBudget(_))
    ));
    assert_eq!(at(&s, video, OPENING).part, None, "nothing was begun");
    s.app.remove_provider_key(Provider::Claude).unwrap();
    assert!(matches!(
        write(&s, BudgetConsent::Confirmed),
        Err(HighlightError::NoPartWriterKey)
    ));

    s.app
        .set_part_text(video, OPENING, "Listen to this")
        .unwrap();
    let read = |s: &Setup| s.app.read_part(video, OPENING, BudgetConsent::Ask);
    // The channel has no narrator and none was chosen.
    assert!(matches!(read(&s), Err(HighlightError::NoPartNarrator)));
    let named = PartChange::Narrator(Some(narrator(&s).id));
    s.app.change_part(video, OPENING, named).unwrap();
    s.app.remove_provider_key(Provider::ElevenLabs).unwrap();
    assert!(matches!(
        read(&s),
        Err(HighlightError::NoPartVoiceKey(Provider::ElevenLabs))
    ));
    assert!(s.h.text.requests().is_empty() && s.h.speech.requests().is_empty());
    for text in ["", " … ", &"a".repeat(PART_TEXT_LIMIT + 1)] {
        assert!(matches!(
            s.app.set_part_text(video, OPENING, text),
            Err(HighlightError::PartText)
        ));
    }
}

fn batch(s: &Setup, straight_on: bool, goal: MakingGoal) -> BatchOptions {
    BatchOptions {
        options: HighlightOptions {
            narration: PartChoice {
                opening: Some(PartKind::Question),
                narrator: Some(narrator(s).id),
                straight_on,
                ..PartChoice::default()
            },
            ..HighlightOptions::default()
        },
        goal,
    }
}

#[test]
fn a_batch_writes_stops_for_the_user_and_goes_on_once_the_text_is_read() {
    let s = channel_with(&[Network::YouTube]);
    s.keep(1);
    let options = batch(&s, false, MakingGoal::Render);
    let plan = s.app.batch_plan(s.source, &options, false).unwrap();
    assert!(!plan.narration_cost.total().is_zero());
    assert_eq!(plan.narration_cost.total(), plan.estimate.total());
    answers(&s, "Why would anyone wait?", &[1], false);
    s.app
        .start_batch(s.source, &options, false, BudgetConsent::Ask)
        .unwrap();
    s.run();
    let video = s.made()[0].project;
    let halted = MadeState::Halted(MakingHalt::TextToRead);
    assert_eq!(s.made()[0].state, halted);
    assert!(s.h.speech.requests().is_empty());
    assert!(s.h.media.renders.lock().unwrap().is_empty());
    // Going on with the rest does not answer for the user.
    s.app
        .continue_batches(s.source, BudgetConsent::Ask)
        .unwrap();
    s.run();
    assert_eq!(s.made()[0].state, halted);

    s.app.read_part(video, OPENING, BudgetConsent::Ask).unwrap();
    s.run();
    assert_eq!(s.made()[0].state, MadeState::Made(MakingGoal::Render));
    let renders = s.h.media.renders.lock().unwrap();
    assert!(matches!(
        renders[0].plan.video[0].source,
        ClipSource::Held { .. }
    ));
    // Next time the same is offered.
    let kept = s.app.batch_options(s.source).unwrap().options.narration;
    assert_eq!(kept, options.options.narration);
}

#[test]
fn a_part_taken_out_of_a_batch_lets_its_video_go_on() {
    let s = channel_with(&[Network::YouTube]);
    s.keep(1);
    answers(&s, "Why would anyone wait?", &[1], false);
    let options = batch(&s, false, MakingGoal::Render);
    s.app
        .start_batch(s.source, &options, false, BudgetConsent::Ask)
        .unwrap();
    s.run();
    s.app.remove_part(s.made()[0].project, OPENING).unwrap();
    s.run();
    assert_eq!(s.made()[0].state, MadeState::Made(MakingGoal::Render));
    assert!(s.h.speech.requests().is_empty());
}

#[test]
fn straight_on_a_batch_stops_only_at_what_the_highlight_does_not_say() {
    let s = channel_with(&[Network::YouTube]);
    s.keep(2);
    // Taken in the order they are asked for, whichever video asks first.
    answers(&s, "Clara left in 2009.", &[1], false);
    answers(&s, "Why would anyone wait?", &[1], false);
    let options = batch(&s, true, MakingGoal::Render);
    s.app
        .start_batch(s.source, &options, false, BudgetConsent::Ask)
        .unwrap();
    s.run();
    let mut states: Vec<_> = s.made().iter().map(|made| made.state.clone()).collect();
    states.sort_by_key(|state| matches!(state, MadeState::Halted(_)));
    assert_eq!(
        states,
        [
            MadeState::Made(MakingGoal::Render),
            MadeState::Halted(MakingHalt::TextToRead)
        ]
    );
    let sent = s.h.speech.requests();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].text, "Why would anyone wait?");
}

#[test]
fn a_batch_that_cannot_write_says_so_and_goes_on_from_there() {
    let s = channel_with(&[Network::YouTube]);
    s.keep(1);
    let mut options = batch(&s, true, MakingGoal::Edit);
    *s.h.text.failure.lock().unwrap() = Some(ProviderFailure::new(
        ProviderFailureKind::Declined,
        "not today",
    ));
    s.app
        .start_batch(s.source, &options, false, BudgetConsent::Ask)
        .unwrap();
    s.run();
    let failed = MakingHalt::Failed {
        step: MakingStep::Narration,
    };
    assert_eq!(s.made()[0].state, MadeState::Halted(failed));
    *s.h.text.failure.lock().unwrap() = None;
    answers(&s, "Why would anyone wait?", &[1], false);
    s.app
        .continue_batches(s.source, BudgetConsent::Ask)
        .unwrap();
    s.run();
    assert_eq!(s.made()[0].state, MadeState::Made(MakingGoal::Edit));

    // With nobody to read it, nothing starts.
    s.app
        .mark_highlight(s.source, secs(200), secs(230))
        .unwrap();
    options.options.narration.narrator = Some(PersonaId::new());
    assert!(matches!(
        s.app
            .start_batch(s.source, &options, true, BudgetConsent::Ask),
        Err(HighlightError::NoPartNarrator)
    ));
}
