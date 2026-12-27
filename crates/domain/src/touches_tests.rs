//! A highlight's text and rhythm (#713) on fixed words: each setting on and
//! off with the rest of the cut staying, and undone whole.

use std::time::{Duration, SystemTime};

use crate::highlight_cut_tests::assert_together;
use crate::highlight_piece::tests::word;
use crate::timeline::tests::{asset, ms};
use crate::*;

const PIECE: u64 = 60_000;

fn range(start: u64, end: u64) -> SourceRange {
    SourceRange {
        start: ms(start),
        end: ms(end),
    }
}

/// A piece of a minute whose highlight runs from 10 s to 40 s.
fn piece() -> HighlightPiece {
    let words = [
        ("Before.", 8_000, 9_000),
        // The highlight opens on a filler.
        ("Um,", 10_000, 10_300),
        ("so", 10_500, 10_700),
        ("I", 10_700, 10_800),
        ("went", 10_800, 11_200),
        ("home.", 11_200, 11_600),
        // A pause of 1.4 s.
        ("It", 13_000, 13_200),
        ("was,", 13_200, 13_500),
        // One of 0.7 s: not long.
        ("uh,", 14_200, 14_500),
        ("damn", 14_600, 15_000),
        ("cold.", 15_000, 15_500),
        // Two seconds that hold a laugh.
        ("Nobody", 17_500, 18_000),
        ("came.", 18_000, 18_400),
        ("That", 25_000, 25_300),
        ("changed", 25_300, 25_800),
        ("everything.", 25_800, 26_500),
        ("I", 38_000, 38_200),
        ("left.", 38_200, 38_800),
        ("After.", 41_000, 42_000),
    ]
    .map(|(text, start, end)| word(text, start, end))
    .to_vec();
    HighlightPiece {
        id: HighlightPieceId::new(),
        project: VideoProjectId::new(),
        owner: ProfileId::new(),
        picture: "piece-1.mp4".into(),
        voice: "piece-1.flac".into(),
        from: ms(5_000),
        length: ms(PIECE),
        stretch: range(10_000, 40_000),
        words,
        strongest: Some(range(25_000, 26_500)),
        strong: vec![range(10_000, 11_600)],
        sounds: vec![range(15_800, 17_100)],
        made_at: SystemTime::UNIX_EPOCH,
        dub: None,
    }
}

fn cut() -> Timeline {
    Timeline::highlight_cut(&piece(), AspectRatio::Vertical)
}

fn list(words: &[&str]) -> Option<Vec<String>> {
    Some(words.iter().map(|word| (*word).to_owned()).collect())
}

/// `timeline` with `change` made to its touches, checked to undo and redo
/// whole.
fn retouched(timeline: &Timeline, change: impl FnOnce(&mut Touches)) -> Timeline {
    let mut touches = timeline.touches().clone();
    change(&mut touches);
    let mut changed = timeline.clone();
    let undo = changed
        .apply(&Edit::Retouch {
            touches: Box::new(touches),
            tracks: None,
        })
        .unwrap();
    let mut back = changed.clone();
    let redo = back.apply(&undo).unwrap();
    assert_eq!(back, *timeline);
    back.apply(&redo).unwrap();
    assert_eq!(back, changed);
    assert_together(&changed, ms(PIECE));
    changed
}

/// Each clip of the piece as `start-end` of it, in milliseconds.
fn clips(timeline: &Timeline) -> Vec<(u128, u128)> {
    let near = |time: Duration| (time + Duration::from_micros(500)).as_millis();
    timeline
        .video()
        .iter()
        .map(|item| (near(item.start), near(item.start + item.duration)))
        .collect()
}

#[test]
fn long_pauses_go_down_to_a_quarter_of_a_second_and_come_back() {
    let plain = cut();
    let short = retouched(&plain, |touches| touches.pauses = true);
    // 11.6 to 13.0, 18.4 to 25.0, 26.5 to 38.0 and the end after 38.8 lose
    // all but 0.125 s on each side; the 0.7 s before *uh* and the laugh
    // stay. Each edge is on a frame of the clip.
    assert_eq!(
        clips(&short),
        [
            (10_000, 11_733),
            (12_867, 18_533),
            (24_867, 26_633),
            (37_867, 38_933)
        ]
    );
    let off = retouched(&short, |touches| touches.pauses = false);
    assert_eq!(off.video(), plain.video());

    // A laugh nobody told Bardo of is a pause like another.
    let mut quiet = piece();
    quiet.sounds.clear();
    let short = Timeline::highlight_cut(&quiet, AspectRatio::Vertical).with_touches(Touches {
        pauses: true,
        ..Touches::default()
    });
    assert_eq!(clips(&short)[1..3], [(12_867, 15_633), (17_367, 18_533)]);
}

#[test]
fn fillers_go_and_what_the_captions_say_with_them() {
    let plain = cut();
    let said = |timeline: &Timeline| -> Vec<String> {
        timeline
            .caption_spans()
            .iter()
            .filter_map(|span| Some(timeline.shown_caption(span)?.text))
            .collect()
    };
    assert_eq!(
        said(&plain)[..2],
        ["Um, so I went home.", "It was, uh, damn cold."]
    );
    let clean = retouched(&plain, |touches| touches.fillers = list(&["um", "uh"]));
    assert_eq!(
        clips(&clean),
        [(10_300, 14_200), (14_500, 40_000)],
        "only the fillers themselves"
    );
    let lines = said(&clean);
    assert_eq!(lines[0], "So I went home.");
    assert!(
        lines[1..3].iter().all(|line| line == "It was, damn cold."),
        "{lines:?}"
    );
    // One time to each word left.
    let span = clean.caption_spans()[0];
    let shown = clean.shown_caption(&span).unwrap();
    assert_eq!(shown.starts.len(), 4);
    assert_eq!(shown.starts[0], ms(200));

    // With the pauses, the silence around a filler goes too.
    let both = retouched(&clean, |touches| touches.pauses = true);
    assert_eq!(
        clips(&both)[..3],
        [(10_367, 11_733), (12_867, 13_633), (14_500, 18_533)]
    );
    let fillers = retouched(&both, |touches| touches.pauses = false);
    assert_eq!(fillers.video(), clean.video());
    let off = retouched(&both, |touches| {
        touches.pauses = false;
        touches.fillers = None;
    });
    assert_eq!(off.video(), plain.video());
    assert_eq!(said(&off), said(&plain));
}

#[test]
fn a_caption_the_user_wrote_keeps_their_words_and_a_filler_put_back_is_shown() {
    let mut timeline = retouched(&cut(), |touches| touches.fillers = list(&["um", "uh"]));
    let first = timeline.caption_spans()[0];
    timeline
        .apply(&Edit::SetCaptionText {
            index: first.index,
            text: "So I just went home.".into(),
        })
        .unwrap();
    let shown = timeline.shown_caption(&first).unwrap();
    assert_eq!(shown.text, "So I just went home.");
    // *uh* lies between the two clips: the first made longer plays it.
    timeline
        .apply(&Edit::Trim {
            track: Track::Video,
            index: 0,
            edge: Edge::End,
            by: Shift::later(ms(300)),
        })
        .unwrap();
    let second = timeline.caption_spans()[1];
    assert_eq!(
        timeline.shown_caption(&second).unwrap().text,
        "It was, uh, damn cold."
    );
}

#[test]
fn a_setting_changed_leaves_what_the_user_cut_as_it_is() {
    let mut timeline = retouched(&cut(), |touches| touches.pauses = true);
    // The user drops the third clip and frames the first otherwise.
    for edit in [
        Edit::Delete {
            track: Track::Video,
            index: 2,
        },
        Edit::SetFraming {
            index: 0,
            framing: Framing::Fit,
        },
    ] {
        timeline.apply(&edit).unwrap();
    }
    let cut = clips(&timeline);
    let lit = retouched(&timeline, |touches| touches.progress_bar = true);
    assert_eq!(clips(&lit), cut, "no rhythm in it");
    let off = retouched(&lit, |touches| touches.pauses = false);
    // Two clips framed apart do not come together, nor does what the user
    // took out come back; the end does.
    assert_eq!(
        clips(&off),
        [(10_000, 11_733), (12_867, 18_533), (37_867, 40_000)]
    );
}

#[test]
fn the_strongest_line_opens_the_cut_and_then_it_plays_from_the_start() {
    let plain = cut();
    assert!(plain.can_open_on_strongest() && !plain.touches().strongest);
    let opened = retouched(&plain, |touches| touches.strongest = true);
    assert!(opened.touches().strongest);
    assert_eq!(clips(&opened), [(24_900, 26_767), (10_000, 40_000)]);
    assert_eq!(opened.video()[1..].len(), 1);
    let spans = opened.caption_spans();
    assert_eq!(
        opened.captions().lines()[spans[0].index].text,
        "That changed everything."
    );

    // It is as short as the rest, and stays when the pauses come back.
    let short = retouched(&opened, |touches| touches.pauses = true);
    assert_eq!(clips(&short)[..2], [(24_900, 26_633), (10_000, 11_733)]);
    let long = retouched(&short, |touches| touches.pauses = false);
    assert_eq!(clips(&long)[1..], clips(&plain));
    let off = retouched(&short, |touches| touches.strongest = false);
    assert_eq!(
        clips(&off),
        clips(&retouched(&plain, |touches| touches.pauses = true))
    );

    // Taken out by hand, it is off, and undoing puts it on again.
    let mut by_hand = opened.clone();
    let undo = by_hand
        .apply(&Edit::Delete {
            track: Track::Video,
            index: 0,
        })
        .unwrap();
    assert!(!by_hand.touches().strongest);
    assert_eq!(by_hand, plain);
    by_hand.apply(&undo).unwrap();
    assert_eq!(by_hand, opened);
}

#[test]
fn a_line_said_right_at_the_start_or_nowhere_opens_nothing() {
    for strongest in [Some(range(10_500, 11_600)), None] {
        let piece = HighlightPiece {
            strongest,
            ..piece()
        };
        let timeline = Timeline::highlight_cut(&piece, AspectRatio::Vertical);
        assert!(!timeline.can_open_on_strongest());
        let opened = timeline.clone().with_touches(Touches {
            strongest: true,
            ..Touches::default()
        });
        assert_eq!(opened, timeline);
    }
}

#[test]
fn a_masked_word_is_silent_under_a_tone_and_covered_in_the_captions() {
    let plain = cut();
    let masked = retouched_masked(&plain);
    // *damn*, from 14.6 s to 15.0 s, 10 s into the piece: a little earlier,
    // and no later, since the next word follows at once.
    assert_eq!(masked.covers(), [(ms(4_550), ms(450))]);
    let heard = masked.played_narration();
    assert_eq!(heard.len(), 2);
    assert_eq!(heard[0].end(), ms(4_550));
    assert_eq!((heard[1].at, heard[1].start), (ms(5_000), ms(15_000)));
    assert!(!heard[0].fade_out.is_zero() && !heard[1].fade_in.is_zero());
    let line = masked.caption_spans()[1];
    let shown = masked.shown_caption(&line).unwrap();
    assert_eq!(shown.text, "It was, uh, d*** cold.");
    assert_eq!(shown.starts.len(), 5);
    assert_eq!(masked.captions(), plain.captions(), "the words are kept");
    assert_eq!(masked.video(), plain.video());
    assert!(plain.covers().is_empty());

    // Where the cut leaves the word out there is nothing to cover.
    let mut without = masked.clone();
    without
        .apply(&Edit::Trim {
            track: Track::Video,
            index: 0,
            edge: Edge::Start,
            by: Shift::later(ms(10_000)),
        })
        .unwrap();
    assert!(without.covers().is_empty());
}

fn retouched_masked(timeline: &Timeline) -> Timeline {
    let mut masked = timeline.clone();
    masked
        .apply(&Edit::Retouch {
            touches: Box::new(Touches {
                masked: list(&["damn"]),
                ..timeline.touches().clone()
            }),
            tracks: None,
        })
        .unwrap();
    masked
}

#[test]
fn the_end_card_comes_after_the_last_clip_and_the_music_plays_on_under_it() {
    let mut plain = cut();
    let song = asset(MediaKind::Audio, "song.mp3", 200_000);
    plain = plain.use_music(None, &song).unwrap();
    assert_eq!(plain.music()[0].end(), ms(30_000));
    let carded = retouched(&plain, |touches| touches.end_card = true);
    assert_eq!(carded.end_card_span(), Some((ms(30_000), END_CARD_TIME)));
    assert_eq!(carded.duration(), ms(33_000));
    assert_eq!(carded.music()[0].end(), ms(33_000));
    assert_eq!(carded.video(), plain.video());

    // The music follows a shorter cut, and nothing plays over black.
    let short = retouched(&carded, |touches| touches.pauses = true);
    assert_eq!(short.music()[0].end(), short.duration());
    let off = retouched(&short, |touches| touches.end_card = false);
    assert_eq!(off.duration(), off.video_end());
    assert_eq!(off.music()[0].end(), off.duration());
    assert_eq!(off.end_card_span(), None);

    // As a network that wants no channel in the picture gets it.
    let marked = retouched(&short, |touches| touches.mark = Some("mark.png".into()));
    let bare = marked.without_channel();
    assert_eq!(bare, off);
}

#[test]
fn the_opening_line_shows_at_the_start_or_throughout_and_never_over_the_card() {
    let line = |opening| Touches {
        opening,
        line: "What nobody told me".into(),
        end_card: true,
        ..Touches::default()
    };
    let span = |touches| cut().with_touches(touches).opening_line_span();
    assert_eq!(span(line(OpeningLine::Off)), None);
    assert_eq!(
        span(line(OpeningLine::Start)),
        Some((Duration::ZERO, OPENING_LINE_START))
    );
    assert_eq!(
        span(line(OpeningLine::Throughout)),
        Some((Duration::ZERO, ms(30_000)))
    );
    let empty = Touches {
        line: "  ".into(),
        ..line(OpeningLine::Throughout)
    };
    assert_eq!(span(empty), None);
}

#[test]
fn touches_are_saved_with_the_cut_and_read_whatever_is_missing() {
    let touches = Touches {
        opening: OpeningLine::Throughout,
        line: "Look".into(),
        progress_bar: true,
        mark: Some("mark-1.png".into()),
        end_card: true,
        masked: list(&["damn"]),
        pauses: true,
        fillers: list(&["um", "uh"]),
        language: ContentLanguage::Portuguese,
        strongest: true,
        two_windows: true,
        closer: true,
        closer_lines: Some(vec![range(25_000, 26_500)]),
    };
    assert_eq!(Touches::from_json(&touches.to_json()), touches);
    assert_eq!(Touches::from_json("{}"), Touches::default());
    assert_eq!(Touches::from_json("?"), Touches::default());
    assert_eq!(Touches::default().choice(), TouchChoice::default());

    let piece = piece();
    let timeline = Timeline::highlight_cut(&piece, AspectRatio::Vertical).with_touches(touches);
    let saved = timeline.to_saved(
        piece.project,
        piece.owner,
        CutBasis::Highlight { piece: piece.id },
        SystemTime::UNIX_EPOCH,
    );
    let restored = Timeline::restore_highlight(&saved, &piece, &[], &[]).unwrap();
    assert_eq!(restored, timeline);
    assert_eq!(restored.duration(), timeline.duration());
}

const NARRATED: &str = "The radio went quiet. Nobody in the room moved for a minute.";

/// A narrated cut of ten seconds, captioned.
fn scenes_cut() -> Timeline {
    let words: Vec<WordTiming> = spoken_words(NARRATED)
        .into_iter()
        .enumerate()
        .map(|(at, text)| WordTiming {
            text,
            start: ms(at as u64 * 400),
            end: ms(at as u64 * 400 + 400),
        })
        .collect();
    let mut narration = crate::timeline::tests::narration(10_000);
    narration.text = ScriptText::new(NARRATED).unwrap();
    narration.words = WordTimings::restore(NARRATED, words).unwrap();
    Timeline::rough_cut(
        &crate::timeline::tests::plan(vec![crate::timeline::tests::scene(0, 10_000)]),
        &narration,
        AspectRatio::Vertical,
    )
}

fn captions_of(timeline: &Timeline) -> Vec<String> {
    timeline
        .caption_spans()
        .iter()
        .filter_map(|span| timeline.shown_caption(span))
        .map(|caption| caption.text)
        .collect()
}

#[test]
fn a_cut_of_scenes_takes_the_opening_line_alone_and_undoes_it_whole() {
    let plain = scenes_cut();
    let asked = Touches {
        opening: OpeningLine::Start,
        line: "Damn, the radio".into(),
        masked: list(&["damn", "radio"]),
        progress_bar: true,
        mark: Some("mark-1.png".into()),
        end_card: true,
        pauses: true,
        fillers: list(&["um"]),
        strongest: true,
        two_windows: true,
        closer: true,
        ..Touches::default()
    };
    let mut timeline = plain.clone();
    let mut history = History::default();
    let edit = Edit::Retouch {
        touches: Box::new(asked.clone()),
        tracks: None,
    };
    history.apply(&mut timeline, &edit).unwrap();
    assert_eq!(timeline.touches(), &asked.clone().of_scenes());
    assert_eq!(timeline.touches().choice().opening, OpeningLine::Start);
    assert!(!timeline.touches().progress_bar && !timeline.touches().pauses);
    assert_eq!(timeline.video(), plain.video());
    assert_eq!(timeline.duration(), plain.duration());
    assert_eq!(timeline.opening_line_span(), Some((ms(0), ms(3_000))));
    // The list covers the line; what the narrator says stays readable.
    assert!(!timeline.shown_opening_line().contains("Damn"));
    assert_eq!(captions_of(&timeline), captions_of(&plain));
    assert_eq!(timeline.apply(&edit), Err(EditError::NoChange));

    assert!(history.undo(&mut timeline).unwrap());
    assert_eq!(timeline, plain);
    assert!(history.redo(&mut timeline).unwrap());
    assert_eq!(timeline.touches(), &asked.of_scenes());

    let mut tied = cut();
    let nothing = Edit::Retouch {
        touches: Box::default(),
        tracks: None,
    };
    assert_eq!(tied.apply(&nothing), Err(EditError::NoChange));
}

#[test]
fn an_opening_text_is_what_fits_of_the_line() {
    assert_eq!(opening_text("  Nobody \n heard   it. "), "Nobody heard it.");
    assert_eq!(opening_text(" \n "), "");
    // The sentences that fit, whole.
    let sentence = "The probe answered one last time in March.";
    let long = format!("{sentence} Then came forty years of silence that nobody could explain.");
    assert_eq!(opening_text(&long), sentence);
    // A very short sentence says too little: words, and an ellipsis.
    let words = opening_text(&format!("Listen. {}", "the silence, ".repeat(12)));
    assert!(words.starts_with("Listen. the silence"), "{words}");
    assert!(words.ends_with('…'), "{words}");
    assert!(words.chars().count() <= MAX_OPENING_LINE);
    // One word longer than the line, by characters and not by bytes.
    let cut = opening_text(&"é".repeat(200));
    assert_eq!(cut.chars().count(), MAX_OPENING_LINE);
    // What fits exactly is left alone, and shortening twice changes nothing.
    let exact = "a".repeat(MAX_OPENING_LINE);
    assert_eq!(opening_text(&exact), exact);
    assert_eq!(opening_text(&words), words);
    for length in 80..100 {
        let line = "word ".repeat(length / 5) + &"x".repeat(length % 5);
        assert!(opening_text(&line).chars().count() <= MAX_OPENING_LINE);
    }
}

#[test]
fn a_new_short_opens_with_its_ideas_line_or_with_nothing() {
    let opened = Touches::opening_with("Nobody heard it.");
    assert_eq!(opened.opening, OpeningLine::Start);
    assert_eq!(opened.line, "Nobody heard it.");
    assert_eq!(Touches::opening_with("  "), Touches::default());
}

#[test]
fn an_opening_line_that_repeats_the_first_caption_is_told() {
    let with = |opening: OpeningLine, line: &str| {
        scenes_cut().with_touches(Touches {
            opening,
            line: line.into(),
            ..Touches::default()
        })
    };
    let repeats = |line: &str| with(OpeningLine::Start, line).opening_repeats_a_caption();
    let first = captions_of(&scenes_cut()).remove(0);
    assert!(repeats(&first));
    assert!(repeats("the RADIO went"), "marks and capitals aside");
    assert!(!repeats("The radio lied"));
    assert!(!repeats("Nobody moved"));
    assert!(!repeats("…"));
    assert!(!with(OpeningLine::Off, &first).opening_repeats_a_caption());
}
