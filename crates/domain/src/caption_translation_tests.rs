//! Captions in another language on fixed words: a translation goes on the
//! lines of its sentence and stays with them, whatever becomes of the cut.

use std::time::SystemTime;

use super::*;
use crate::highlight_piece::tests::word;
use crate::timeline::tests::ms;
use crate::*;

const INTO: ContentLanguage = ContentLanguage::Portuguese;

fn range(start: u64, end: u64) -> SourceRange {
    SourceRange {
        start: ms(start),
        end: ms(end),
    }
}

/// A piece of a minute whose highlight runs from 10 s to 40 s: a sentence
/// on two lines, one on a line, and one after the highlight.
fn piece() -> HighlightPiece {
    let mut words = Vec::new();
    let mut say = |text: &str, from: u64| {
        for (index, said) in text.split(' ').enumerate() {
            let start = from + 300 * index as u64;
            words.push(word(said, start, start + 250));
        }
    };
    say(
        "I never thought the damn door would open that night.",
        10_000,
    );
    say("It did.", 20_000);
    say("Nobody came after.", 41_000);
    HighlightPiece {
        id: HighlightPieceId::new(),
        project: VideoProjectId::new(),
        owner: ProfileId::new(),
        picture: "piece-1.mp4".into(),
        voice: "piece-1.flac".into(),
        from: ms(0),
        length: ms(60_000),
        stretch: range(10_000, 40_000),
        words,
        strongest: None,
        strong: Vec::new(),
        sounds: Vec::new(),
        made_at: SystemTime::UNIX_EPOCH,
        dub: None,
    }
}

fn shown(shown: TranslationShown) -> CaptionLanguage {
    CaptionLanguage {
        shown,
        language: INTO,
    }
}

fn cut(as_: TranslationShown) -> Timeline {
    Timeline::highlight_cut(&piece(), AspectRatio::Vertical).with_caption_language(shown(as_))
}

fn sources(made: &[(&str, &str)]) -> CaptionSources {
    CaptionSources {
        made: Translations(
            made.iter()
                .map(|(source, text)| TranslatedText {
                    source: (*source).into(),
                    text: (*text).into(),
                })
                .collect(),
        ),
        narrated: ContentLanguage::English,
        dubs: Vec::new(),
    }
}

const DOOR: &str = "I never thought the damn door would open that night.";

fn all() -> CaptionSources {
    sources(&[
        (DOOR, "Nunca pensei que a porta fosse abrir naquela noite."),
        ("It did.", "Abriu."),
    ])
}

fn drawn(timeline: &Timeline) -> Vec<(String, Option<String>)> {
    timeline
        .caption_spans()
        .iter()
        .filter_map(|span| timeline.shown_caption(span))
        .map(|shown| (shown.text, shown.under))
        .collect()
}

fn texts(timeline: &Timeline) -> Vec<Option<&str>> {
    (timeline.captions().lines().iter())
        .map(|line| line.translation.as_deref())
        .collect()
}

#[test]
fn what_the_cut_plays_is_translated_a_sentence_at_a_time() {
    let timeline = cut(TranslationShown::Instead);
    let lines: Vec<&str> = (timeline.captions().lines().iter())
        .map(|line| line.text.as_str())
        .collect();
    assert_eq!(
        lines,
        [
            "I never thought the damn door",
            "would open that night.",
            "It did.",
            "Nobody came after."
        ]
    );
    // Not what is said after the highlight.
    assert_eq!(timeline.to_translate(&sources(&[])), [DOOR, "It did."]);
    assert_eq!(
        timeline.to_translate(&sources(&[("It did.", "Abriu.")])),
        [DOOR]
    );
    assert!(timeline.to_translate(&all()).is_empty());
    // As spoken, there is nothing to translate.
    assert!(
        cut(TranslationShown::Off)
            .to_translate(&sources(&[]))
            .is_empty()
    );
}

#[test]
fn a_translation_goes_on_the_lines_of_its_sentence() {
    let mut timeline = cut(TranslationShown::Instead);
    // Until it is there, a line says what is said.
    assert_eq!(drawn(&timeline)[2], ("It did.".into(), None));
    timeline.take_translations(&all());
    assert_eq!(
        texts(&timeline),
        [
            Some("Nunca pensei que a porta fosse"),
            Some("abrir naquela noite."),
            Some("Abriu."),
            None
        ]
    );
    assert_eq!(
        drawn(&timeline)[0],
        ("Nunca pensei que a porta fosse".into(), None)
    );
    let mut under = cut(TranslationShown::Under);
    under.take_translations(&all());
    assert_eq!(
        drawn(&under)[1],
        (
            "would open that night.".into(),
            Some("abrir naquela noite.".into())
        )
    );
}

#[test]
fn a_text_is_shared_out_between_words_and_after_a_mark() {
    assert_eq!(shared_out("Abriu.", &[10, 10]), ["Abriu.", ""]);
    assert_eq!(shared_out("a b c d", &[1, 1]), ["a b", "c d"]);
    assert_eq!(shared_out("a b", &[0, 5]), ["", "a b"]);
    assert_eq!(
        shared_out("Quando cheguei, ela já tinha ido", &[16, 14]),
        ["Quando cheguei,", "ela já tinha ido"]
    );
    let long = "palavra ".repeat(60);
    let shares = shared_out(&long, &[30]);
    assert!(shares[0].chars().count() <= MAX_CAPTION_CHARS);
    assert!(!shares[0].is_empty());
}

#[test]
fn the_words_of_a_translation_light_up_over_its_line() {
    let mut timeline = cut(TranslationShown::Instead);
    timeline.take_translations(&all());
    let spans = timeline.caption_spans();
    let shown = timeline.shown_caption(&spans[1]).unwrap();
    assert_eq!(shown.starts.len(), 3);
    assert_eq!(shown.starts[0], spans[1].at);
    assert!(shown.starts.is_sorted());
    assert!(*shown.starts.last().unwrap() < spans[1].end());
}

#[test]
fn a_translation_stays_on_its_sentence_after_an_edit_of_the_cut() {
    let mut timeline = cut(TranslationShown::Instead);
    timeline.take_translations(&all());
    let before = timeline.clone();
    // The highlight starts at its second line now, and what it opened on is
    // gone.
    let undo = timeline
        .apply(&Edit::Trim {
            track: Track::Video,
            index: 0,
            edge: Edge::Start,
            by: Shift::later(ms(1_900)),
        })
        .unwrap();
    assert_eq!(
        drawn(&timeline),
        [
            ("abrir naquela noite.".into(), None),
            ("Abriu.".into(), None)
        ]
    );
    assert!(timeline.to_translate(&all()).is_empty());
    timeline.apply(&undo).unwrap();
    assert_eq!(timeline, before);
    // A line taken out takes its share with it, and gives it back.
    let undo = timeline
        .apply(&Edit::Delete {
            track: Track::Captions,
            index: 0,
        })
        .unwrap();
    timeline.take_translations(&all());
    assert_eq!(texts(&timeline)[0], Some("abrir naquela noite."));
    assert!(timeline.to_translate(&all()).is_empty());
    timeline.apply(&undo).unwrap();
    assert_eq!(timeline, before);
    // Played for longer, it says something not translated yet.
    timeline
        .apply(&Edit::Trim {
            track: Track::Video,
            index: 0,
            edge: Edge::End,
            by: Shift::later(ms(5_000)),
        })
        .unwrap();
    assert_eq!(timeline.to_translate(&all()), ["Nobody came after."]);
}

#[test]
fn a_mended_sentence_is_translated_anew_and_a_typed_one_never() {
    let mut timeline = cut(TranslationShown::Instead);
    timeline.take_translations(&all());
    timeline
        .apply(&Edit::SetCaptionText {
            index: 2,
            text: "It didn't.".into(),
        })
        .unwrap();
    // The one before it shows until the new one is there.
    assert_eq!(texts(&timeline)[2], Some("Abriu."));
    assert_eq!(timeline.to_translate(&all()), ["It didn't."]);
    let mut more = all();
    more.made.0.push(TranslatedText {
        source: "It didn't.".into(),
        text: "Não abriu.".into(),
    });
    timeline.take_translations(&more);
    assert_eq!(texts(&timeline)[2], Some("Não abriu."));

    let undo = timeline
        .apply(&Edit::SetTranslatedText {
            index: 2,
            text: Some("  Não,  não abriu. ".into()),
        })
        .unwrap();
    timeline.take_translations(&more);
    assert_eq!(texts(&timeline)[2], Some("Não, não abriu."));
    timeline
        .apply(&Edit::SetCaptionText {
            index: 2,
            text: "It did not.".into(),
        })
        .unwrap();
    assert!(timeline.to_translate(&more).is_empty());
    timeline.apply(&undo).unwrap();
    assert_eq!(texts(&timeline)[2], Some("Não abriu."));
    assert_eq!(
        timeline.apply(&Edit::SetTranslatedText {
            index: 2,
            text: Some("x".repeat(MAX_CAPTION_CHARS + 1)),
        }),
        Err(EditError::InvalidText)
    );
}

#[test]
fn a_line_typed_before_the_rest_is_translated_stays() {
    let mut timeline = cut(TranslationShown::Instead);
    timeline
        .apply(&Edit::SetTranslatedText {
            index: 0,
            text: Some("Eu não acreditava que a porta".into()),
        })
        .unwrap();
    assert_eq!(timeline.to_translate(&sources(&[])).len(), 2);
    timeline.take_translations(&all());
    assert_eq!(
        texts(&timeline)[..2],
        [
            Some("Eu não acreditava que a porta"),
            Some("abrir naquela noite.")
        ]
    );
}

#[test]
fn another_language_is_one_edit_and_undoes_whole() {
    let mut timeline = cut(TranslationShown::Off);
    assert_eq!(timeline.captions().target(), None);
    let before = timeline.clone();
    let undo = timeline
        .apply(&timeline.captions_in(shown(TranslationShown::Under), &all()))
        .unwrap();
    assert_eq!(timeline.captions().target(), Some(INTO));
    assert_eq!(texts(&timeline)[2], Some("Abriu."));
    timeline
        .apply(&Edit::SetTranslatedText {
            index: 2,
            text: Some("Pois abriu.".into()),
        })
        .unwrap();
    // As spoken and back, what was typed is still there.
    let off = timeline.captions_in(shown(TranslationShown::Off), &all());
    timeline.apply(&off).unwrap();
    assert_eq!(drawn(&timeline)[2], ("It did.".into(), None));
    let back = timeline.captions_in(shown(TranslationShown::Instead), &all());
    timeline.apply(&back).unwrap();
    assert_eq!(texts(&timeline)[2], Some("Pois abriu."));
    // Another language is another text.
    let german = timeline.captions_in(
        CaptionLanguage {
            shown: TranslationShown::Instead,
            language: ContentLanguage::German,
        },
        &sources(&[]),
    );
    let back = timeline.apply(&german).unwrap();
    assert_eq!(texts(&timeline), [None; 4]);
    timeline.apply(&back).unwrap();
    assert_eq!(texts(&timeline)[2], Some("Pois abriu."));

    let mut again = before.clone();
    again
        .apply(&again.captions_in(shown(TranslationShown::Under), &all()))
        .unwrap();
    again.apply(&undo).unwrap();
    assert_eq!(again, before);
}

#[test]
fn covered_words_are_sent_covered() {
    let touches = Touches {
        masked: Some(vec!["damn".into()]),
        ..Touches::default()
    };
    let timeline = cut(TranslationShown::Instead).with_touches(touches);
    let sent = timeline.to_translate(&sources(&[]));
    assert!(!sent[0].contains("damn"), "{sent:?}");
    // One made before they were covered says them.
    let mut told = cut(TranslationShown::Instead);
    told.take_translations(&all());
    let told = told.with_touches(timeline.touches().clone());
    assert_eq!(told.to_translate(&all()), [sent[0].clone()]);
}

#[test]
fn the_opening_line_goes_with_captions_shown_in_place() {
    let touches = Touches {
        opening: OpeningLine::Start,
        line: "The door".into(),
        ..Touches::default()
    };
    let mut timeline = cut(TranslationShown::Instead).with_touches(touches.clone());
    assert_eq!(timeline.to_translate(&all()), ["The door"]);
    assert_eq!(timeline.shown_opening_line(), "The door");
    let mut more = all();
    more.made.0.push(TranslatedText {
        source: "The door".into(),
        text: "A porta".into(),
    });
    timeline.take_translations(&more);
    assert_eq!(timeline.shown_opening_line(), "A porta");
    // Another line is another text.
    let other = timeline.clone().with_touches(Touches {
        line: "O portão".into(),
        ..touches.clone()
    });
    assert_eq!(other.shown_opening_line(), "O portão");
    let under = cut(TranslationShown::Under).with_touches(touches);
    assert!(under.to_translate(&all()).is_empty());
    assert_eq!(under.translated_opening(), None);
}

#[test]
fn the_opening_line_is_told_apart_and_corrected_by_hand() {
    let mut timeline = cut(TranslationShown::Instead).with_touches(Touches {
        opening: OpeningLine::Start,
        line: "The door".into(),
        ..Touches::default()
    });
    assert!(timeline.only_opening_waits(&all()));
    // With sentences that wait too, it is one of them.
    assert!(!timeline.only_opening_waits(&sources(&[])));
    timeline.take_translations(&all());
    assert_eq!(timeline.translated_opening(), Some(""));
    let typed = timeline.opening_in("O portal", &all()).unwrap();
    let mut history = crate::History::default();
    history.apply(&mut timeline, &typed).unwrap();
    assert_eq!(timeline.shown_opening_line(), "O portal");
    assert_eq!(timeline.translated_opening(), Some("O portal"));
    assert!(timeline.to_translate(&all()).is_empty());
    assert_eq!(timeline.opening_in("O portal", &all()), None);
    // What is made later does not write over it; cleared, it comes back.
    let mut more = all();
    more.made.0.push(TranslatedText {
        source: "The door".into(),
        text: "A porta".into(),
    });
    timeline.take_translations(&more);
    assert_eq!(timeline.shown_opening_line(), "O portal");
    let cleared = timeline.opening_in("", &more).unwrap();
    history.apply(&mut timeline, &cleared).unwrap();
    assert_eq!(timeline.shown_opening_line(), "A porta");
    history.undo(&mut timeline).unwrap();
    assert_eq!(timeline.shown_opening_line(), "O portal");
}

#[test]
fn a_dub_says_its_own_captions() {
    let dubbed = PieceVoice {
        id: PieceVoiceId::new(),
        piece: HighlightPieceId::new(),
        project: VideoProjectId::new(),
        order: VoiceOrder {
            change: None,
            speaker: None,
            dub: Some(DubOrder {
                language: INTO,
                masked: vec!["damn".into()],
            }),
        },
        file: "v.flac".into(),
        model: "m".into(),
        covered: vec![range(10_000, 40_000)],
        said: [
            ("Jamais", 10_100, 10_600),
            ("imaginei", 10_600, 11_500),
            ("aquilo", 11_900, 12_400),
            ("aberto.", 12_400, 12_900),
            ("Mas", 20_000, 20_200),
            ("abriu.", 20_200, 20_600),
        ]
        .map(|(text, start, end)| word(text, start, end))
        .to_vec(),
        made_at: SystemTime::UNIX_EPOCH,
    };
    let piece = HighlightPiece {
        dub: dubbed.dub(),
        ..piece()
    };
    let mut timeline = Timeline::highlight_cut(&piece, AspectRatio::Vertical)
        .with_caption_language(shown(TranslationShown::Instead))
        .with_touches(Touches {
            masked: Some(vec!["damn".into()]),
            ..Touches::default()
        });
    assert!(timeline.to_translate(&all()).is_empty());
    timeline.take_translations(&all());
    assert_eq!(
        texts(&timeline),
        [
            Some("Jamais imaginei"),
            Some("aquilo aberto."),
            Some("Mas abriu."),
            None
        ]
    );
    // No tone where the word was: the dub says another one there.
    assert!(timeline.covers().is_empty());
    // Captions translated before the dub was made give way to its words.
    let before = cut(TranslationShown::Instead);
    let mut before = before.captions().clone();
    before.lines[2].translation = Some("Abriu.".into());
    let mut later = timeline.clone();
    later.captions = before;
    later.take_translations(&all());
    assert_eq!(texts(&later)[2], Some("Mas abriu."));
}

#[test]
fn what_is_kept_of_a_translation_reads_back() {
    let translation = CaptionTranslation {
        language: INTO,
        shown: TranslationShown::Under,
        opening: Some(TranslatedText {
            source: "The door".into(),
            text: "A porta".into(),
        }),
    };
    assert_eq!(
        CaptionTranslation::from_json(&translation.to_json()),
        Some(translation)
    );
    assert_eq!(CaptionTranslation::from_json("{}"), None);
    for shown in TranslationShown::ALL {
        assert_eq!(TranslationShown::from_code_or_default(shown.code()), shown);
    }
}

#[test]
fn the_words_of_a_dub_stay_with_the_voice_filmed_and_give_way_to_another_dub() {
    let says = |words: [(&str, u64); 3]| -> Vec<ReadWord> {
        (words.into_iter())
            .map(|(text, at)| word(text, at, at + 200))
            .collect()
    };
    let first = says([("Jamais", 10_100), ("aberto.", 12_400), ("Abriu.", 20_100)]);
    let second = says([("Nunca", 10_100), ("aberto.", 12_400), ("Abriu.", 20_100)]);
    let mut kept = sources(&[]);
    kept.dubs = vec![first];
    let mut timeline = cut(TranslationShown::Instead);
    // The voice filmed plays, and nothing is to be paid for.
    assert!(timeline.to_translate(&kept).is_empty());
    timeline.take_translations(&kept);
    let filled = [Some("Jamais"), Some("aberto."), Some("Abriu.")];
    assert_eq!(texts(&timeline)[..3], filled);

    // Another dub takes their place, but not that of what was typed.
    kept.dubs.push(second);
    timeline
        .apply(&Edit::SetTranslatedText {
            index: 2,
            text: Some("Pois abriu.".into()),
        })
        .unwrap();
    timeline.take_translations(&kept);
    let filled = [Some("Nunca"), Some("aberto."), Some("Pois abriu.")];
    assert_eq!(texts(&timeline)[..3], filled);
}
