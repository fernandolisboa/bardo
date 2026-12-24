//! A highlight dubbed: as long as it was, ordered and paid once whatever
//! stops the job, without the covered words, and taken back for nothing.

use bardo_domain::{CaptionLanguage, DubStanding, TouchChoice, TranslationShown, WordList};

use super::*;

const PORTUGUESE: ContentLanguage = ContentLanguage::Portuguese;

fn dub(language: ContentLanguage) -> VoiceChoice {
    VoiceChoice {
        treatment: VoiceTreatment::Dub,
        narrator: None,
        speaker: None,
        language,
    }
}

fn failure(kind: ProviderFailureKind) -> ProviderFailure {
    ProviderFailure::new(kind, "as recorded")
}

/// How many orders were counted, and how many seconds of sound.
fn counted(s: &Setup, video: VideoProjectId) -> usize {
    let costs = s.h.db.project_costs(video).unwrap();
    assert!(
        costs
            .iter()
            .all(|cost| cost.purpose == CostPurpose::Dubbing)
    );
    costs.len()
}

/// What the captions show, first line above and second under.
fn captions(s: &Setup, video: VideoProjectId) -> Vec<(String, Option<String>)> {
    let editor = s.app.open_editor(video).unwrap();
    let plan = editor.preview_plan().unwrap();
    (plan.captions.iter().flat_map(|track| &track.lines))
        .map(|line| (line.text.clone(), line.under.clone()))
        .collect()
}

#[test]
fn a_dub_is_as_long_as_the_highlight_and_goes_back_for_free() {
    let s = two_people();
    let video = s.make();
    let filmed = plays(&s, video);
    let before = captions(&s, video);

    let plan = s.app.voice_plan(video, &dub(PORTUGUESE)).unwrap();
    // Everyone at once, and nothing of it but what the cut plays.
    assert!(plan.sound >= secs(29) && plan.sound <= secs(31), "{plan:?}");
    let clean = s.app.voice_plan(video, &CLEAN).unwrap();
    let (dubbed, cleaned) = (plan.estimate.total(), clean.estimate.total());
    assert!(dubbed > cleaned, "{dubbed:?} {cleaned:?}");
    assert!(s.h.dubber.orders().is_empty(), "an estimate sends nothing");

    let job = treat(&s, video, &dub(PORTUGUESE));
    assert_eq!(job.state(), JobState::Done, "{:?}", job.failure());
    let orders = s.h.dubber.orders();
    assert_eq!(orders.len(), 1);
    assert_eq!(orders[0].language, PORTUGUESE);
    assert_eq!(orders[0].file_name, "voice.wav", "no name of the video's");
    assert!(orders[0].forgotten, "nothing of it stays with the provider");
    assert_eq!(counted(&s, video), 1);

    let new = plays(&s, video);
    assert_eq!(new.duration(), filmed.duration());
    let start = starts(&s, video);
    assert_eq!(said(&new, start + 1..start + 29), [-3_000, 0]);
    // Outside the cut it is what it was.
    let outside = secs(0)..secs(start - 1);
    assert_eq!(new.mono(&outside), filmed.mono(&outside));

    // The captions say what is heard, on the lines there were.
    let now = captions(&s, video);
    assert!(!now.is_empty() && now.len() <= before.len());
    let words: Vec<&str> = now.iter().map(|(text, _)| text.as_str()).collect();
    assert!(words.concat().contains("dubbed"), "{words:?}");
    assert!(!words.concat().contains("word"), "{words:?}");

    s.app.use_voice(video, None).unwrap();
    assert_eq!(plays(&s, video), filmed);
    // What it said is paid for, and stays the captions' in its language.
    let shown = s.app.highlight_captions(video).unwrap().unwrap();
    assert_eq!((shown.waiting, shown.dubbed), (0, None));
    assert_eq!(captions(&s, video), now);
    let plan = s.app.voice_plan(video, &dub(PORTUGUESE)).unwrap();
    assert!(plan.sound.is_zero() && plan.estimate.total().is_zero());
    treat(&s, video, &dub(PORTUGUESE));
    assert_eq!((plays(&s, video), s.h.dubber.orders().len()), (new, 1));
    // Into another language it is another dub.
    let plan = s.app.voice_plan(video, &dub(ContentLanguage::German));
    assert!(!plan.unwrap().sound.is_zero());
}

#[test]
fn a_dub_is_told_to_the_platforms_and_the_posts_follow_its_language() {
    let s = two_people();
    let video = s.make();
    render_all(&s.app, video);
    treat(&s, video, &dub(PORTUGUESE));
    assert!(outdated(&s, video) > 0);
    s.write_posts(video);
    let view = s.app.export_view(video).unwrap();
    assert!(view.disclosure);
    assert_eq!(view.synthetic_reasons, [SyntheticReason::Dub]);
    let asked = s.h.text.requests().pop().unwrap().prompt;
    assert!(asked.contains("Portuguese"), "{asked}");
    assert_eq!(s.stage(video).language, PORTUGUESE);
    s.app.use_voice(video, None).unwrap();
    assert!(!s.app.export_view(video).unwrap().disclosure);
}

#[test]
fn captions_the_user_has_in_another_language_stay_with_a_dub() {
    let s = two_people();
    let video = s.make();
    let german = CaptionLanguage {
        shown: TranslationShown::Under,
        language: ContentLanguage::German,
    };
    s.app.set_caption_language(video, german).unwrap();
    treat(&s, video, &dub(PORTUGUESE));
    let view = s.app.highlight_captions(video).unwrap().unwrap();
    assert_eq!(view.choice, german);
    assert_eq!(view.dubbed, Some(PORTUGUESE));
    assert!(view.waiting > 0);
}

#[test]
fn an_order_whose_answer_was_lost_is_found_and_paid_once() {
    let s = two_people();
    let video = s.make();
    *s.h.dubber.loses.lock().unwrap() = Some(failure(ProviderFailureKind::AnswerLost));
    let job = treat(&s, video, &dub(PORTUGUESE));
    assert_eq!(job.state(), JobState::Done, "{:?}", job.failure());
    assert_eq!((s.h.dubber.orders().len(), counted(&s, video)), (1, 1));
}

#[test]
fn an_order_nobody_heard_of_is_counted_until_the_next_run_asks_for_it() {
    for listed in [true, false] {
        let s = two_people();
        let video = s.make();
        *s.h.dubber.loses.lock().unwrap() = Some(failure(ProviderFailureKind::AnswerLost));
        *s.h.dubber.hides.lock().unwrap() = true;
        assert_eq!(treat(&s, video, &dub(PORTUGUESE)).state(), JobState::Failed);
        assert_eq!(counted(&s, video), 1, "it may have been taken");
        *s.h.dubber.hides.lock().unwrap() = !listed;
        assert_eq!(treat(&s, video, &dub(PORTUGUESE)).state(), JobState::Done);
        // Found, it is that one; never taken, another was ordered and the
        // first was not billed.
        let orders = if listed { 1 } else { 2 };
        assert_eq!(s.h.dubber.orders().len(), orders);
        assert_eq!(counted(&s, video), 1, "listed: {listed}");
    }
}

#[test]
fn a_dub_that_was_ordered_is_waited_for_and_not_ordered_again() {
    let mut s = two_people();
    let video = s.make();
    *s.h.dubber.standings.lock().unwrap() = vec![
        Ok(DubStanding::Working),
        Err(failure(ProviderFailureKind::Rejected)),
    ];
    assert_eq!(treat(&s, video, &dub(PORTUGUESE)).state(), JobState::Failed);
    assert_eq!(counted(&s, video), 1);
    s.app = s.h.start();
    // Paid for: nothing is left to send or to pay, whatever the budget.
    let plan = s.app.voice_plan(video, &dub(PORTUGUESE)).unwrap();
    assert!(
        plan.sound.is_zero() && plan.estimate.total().is_zero(),
        "{plan:?}"
    );
    s.app.set_budget(PROVIDER, "0.0001").unwrap();
    assert_eq!(treat(&s, video, &dub(PORTUGUESE)).state(), JobState::Done);
    assert_eq!((s.h.dubber.orders().len(), counted(&s, video)), (1, 1));
    // Nothing of the way there is left in the video's folder.
    let left = s.h.files.list(video).unwrap();
    assert!(left.iter().all(|name| !name.contains(".part")), "{left:?}");
}

#[test]
fn a_dub_the_provider_refused_costs_nothing_and_one_it_broke_is_made_again_for_free() {
    let s = two_people();
    let video = s.make();
    *s.h.dubber.standings.lock().unwrap() =
        vec![Ok(DubStanding::Refused("no speech was found".into()))];
    let job = treat(&s, video, &dub(PORTUGUESE));
    let failed = job.failure().unwrap();
    assert!(failed.detail.contains("no speech was found"), "{failed:?}");
    assert_eq!(counted(&s, video), 0, "the provider gave it back");

    *s.h.dubber.standings.lock().unwrap() = vec![Ok(DubStanding::Failed {
        detail: "the dub broke".into(),
        again: true,
    })];
    assert_eq!(treat(&s, video, &dub(PORTUGUESE)).state(), JobState::Done);
    assert_eq!(*s.h.dubber.agains.lock().unwrap(), 1);
    assert_eq!((s.h.dubber.orders().len(), counted(&s, video)), (2, 1));
}

#[test]
fn an_order_that_was_not_taken_is_not_counted() {
    let s = two_people();
    let video = s.make();
    *s.h.dubber.refuses.lock().unwrap() = Some(failure(ProviderFailureKind::Declined));
    assert_eq!(treat(&s, video, &dub(PORTUGUESE)).state(), JobState::Failed);
    assert_eq!(counted(&s, video), 0);
    let left = s.h.files.list(video).unwrap();
    assert!(left.iter().all(|name| !name.contains(".part")), "{left:?}");
}

#[test]
fn covered_words_are_not_sent_and_ones_covered_later_are_told() {
    let s = two_people();
    let cover = |words: &[&str]| {
        let words: Vec<String> = words.iter().map(|word| (*word).to_owned()).collect();
        s.app.save_word_list(WordList::Masked, &words).unwrap();
    };
    let video = s.make();
    cover(&["word65"]);
    let mut editor = s.app.open_editor(video).unwrap();
    let masks = TouchChoice {
        masks: true,
        ..editor.view().timeline.as_ref().unwrap().touches().choice()
    };
    s.app.choose_touches(&mut editor, &masks).unwrap();
    treat(&s, video, &dub(PORTUGUESE));
    let sent = crate::editor::testing::sound_of(&s.h.dubber.orders()[0].audio);
    // Word 65 is five seconds into what the cut plays.
    assert_eq!(said(&sent, 5..6), [0]);
    assert_ne!(said(&sent, 3..5), [0]);
    let view = s.app.highlight_voice(video).unwrap().unwrap();
    assert!(view.uncovered.is_empty());

    cover(&["word65", "word70"]);
    s.app.take_word_list(&mut editor, WordList::Masked).unwrap();
    let view = s.app.highlight_voice(video).unwrap().unwrap();
    assert_eq!(view.uncovered, ["word70"]);
    let again = s.app.voice_plan(video, &dub(PORTUGUESE)).unwrap();
    assert!(!again.in_use && !again.sound.is_zero());
}

#[test]
fn a_cut_that_grew_has_only_the_rest_dubbed() {
    let s = two_people();
    let video = s.make();
    treat(&s, video, &dub(PORTUGUESE));
    let mut editor = s.app.open_editor(video).unwrap();
    let grow = EditAction::Trim {
        item: ItemRef::narration(0),
        edge: Edge::End,
        to: secs(38),
        reach: Duration::ZERO,
    };
    s.app.edit(&mut editor, grow).unwrap();
    let plan = s.app.rest_of_voice_plan(video).unwrap();
    assert!(plan.sound > secs(4) && plan.sound < secs(10), "{plan:?}");
    s.app.finish_voice(video, BudgetConsent::Ask).unwrap();
    arriving::ended(&s.app, s.app.highlight_voice_job(video).unwrap().id());
    let view = s.app.highlight_voice(video).unwrap().unwrap();
    assert!(view.missing.is_zero());
    assert_eq!((view.voices.len(), s.h.dubber.orders().len()), (2, 2));
    let start = starts(&s, video);
    assert_eq!(said(&plays(&s, video), start + 1..start + 37), [-3_000, 0]);
}

#[test]
fn a_batch_dubs_says_its_price_apart_and_has_captions_and_posts_in_the_language() {
    let s = channel_with(&[Network::YouTube]);
    s.keep(2);
    let mut options = batch(dub(PORTUGUESE), MakingGoal::Posts);
    options.options.language = CaptionLanguage {
        shown: TranslationShown::Instead,
        language: PORTUGUESE,
    };
    let plan = s.app.batch_plan(s.source, &options, false).unwrap();
    assert!(!plan.voices_cost.total().is_zero());
    assert!(
        plan.estimate.total() > plan.voices_cost.total(),
        "the posts"
    );
    assert!(
        plan.captions_cost.total().is_zero(),
        "they come with the dub"
    );
    s.answer_posts();
    s.answer_posts();
    s.app
        .start_batch(s.source, &options, false, BudgetConsent::Ask)
        .unwrap();
    s.run();
    assert_eq!(s.h.dubber.orders().len(), 2);
    for made in s.made() {
        assert_eq!(made.state, crate::MadeState::Made(MakingGoal::Posts));
        let view = s.app.highlight_captions(made.project).unwrap().unwrap();
        assert_eq!((view.waiting, view.dubbed), (0, Some(PORTUGUESE)));
    }
    let requests = s.h.text.requests();
    assert_eq!(requests.len(), 2, "only the posts");
    assert!(
        requests
            .iter()
            .all(|asked| asked.prompt.contains("Portuguese"))
    );
    assert_eq!(s.app.batch_options(s.source).unwrap(), options);
}
