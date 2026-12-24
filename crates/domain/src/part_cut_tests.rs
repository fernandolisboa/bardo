//! Narrated parts in a highlight's cut (#715): an opening, a closing and
//! both, over a silent piece, with their captions, taken in, read again and
//! taken out.

use std::time::{Duration, SystemTime};

use crate::highlight_piece::tests::word;
use crate::timeline::tests::{asset, ms};
use crate::*;

/// A piece of 80 s with 20 s to spare before its highlight of 40 s.
fn piece() -> HighlightPiece {
    let words = "So that was it. They told me nobody would ever read a damn word of it, and I \
                 kept writing every single night until the phone rang."
        .split_whitespace()
        .enumerate()
        .map(|(index, text)| {
            let start = 20_000 + 1_400 * index as u64;
            word(text, start, start + 900)
        })
        .collect();
    HighlightPiece {
        id: HighlightPieceId::new(),
        project: VideoProjectId::new(),
        owner: ProfileId::new(),
        picture: "piece-1.mp4".into(),
        voice: "piece-1.flac".into(),
        from: ms(0),
        length: ms(80_000),
        stretch: SourceRange {
            start: ms(20_000),
            end: ms(60_000),
        },
        words,
        strongest: Some(SourceRange {
            start: ms(40_000),
            end: ms(43_000),
        }),
        strong: Vec::new(),
        sounds: Vec::new(),
        made_at: SystemTime::UNIX_EPOCH,
        dub: None,
    }
}

/// A part read in `length` ms, a word every 400 ms.
fn read(piece: &HighlightPiece, place: PartPlace, text: &str, length: u64) -> NarratedPart {
    let words = text
        .split_whitespace()
        .enumerate()
        .map(|(index, text)| {
            let start = 100 + 400 * index as u64;
            word(text, start, start + 300)
        })
        .collect();
    NarratedPart {
        text: text.into(),
        read: Some(ReadPart {
            file: NarratedPart::new_file(place),
            text: text.into(),
            narrator: "Marina".into(),
            voice: VoiceRef::new(Provider::ElevenLabs, "v1", "Marina").unwrap(),
            model: "eleven_v4".into(),
            realistic: true,
            length: ms(length),
            words,
            read_at: SystemTime::UNIX_EPOCH,
        }),
        ..NarratedPart::new(piece.project, piece.owner, place)
    }
}

fn opening(piece: &HighlightPiece) -> NarratedPart {
    read(
        piece,
        PartPlace::Opening,
        "Who reads the first book of someone nobody knows?",
        4_310,
    )
}

fn closing(piece: &HighlightPiece) -> NarratedPart {
    read(
        piece,
        PartPlace::Closing,
        "For us, that call is the whole story.",
        3_600,
    )
}

/// An opening and a closing.
pub(crate) fn both(piece: &HighlightPiece) -> Vec<NarratedPart> {
    vec![opening(piece), closing(piece)]
}

fn cut(piece: &HighlightPiece, parts: &[NarratedPart]) -> Timeline {
    Timeline::highlight_cut(piece, AspectRatio::Vertical).with_parts(parts)
}

fn saved(timeline: &Timeline, piece: &HighlightPiece) -> SavedTimeline {
    timeline.to_saved(
        piece.project,
        piece.owner,
        CutBasis::Highlight { piece: piece.id },
        SystemTime::UNIX_EPOCH,
    )
}

fn file(part: &NarratedPart) -> &str {
    &part.read.as_ref().unwrap().file
}

/// What is heard at `at`: the file and the moment of it.
fn heard(timeline: &Timeline, at: Duration) -> Vec<(String, Duration)> {
    timeline
        .played_narration()
        .iter()
        .filter(|item| item.at <= at && at < item.end())
        .map(|item| (item.file.clone(), item.start + (at - item.at)))
        .collect()
}

/// The captions shown, with when each starts.
fn shown(timeline: &Timeline) -> Vec<(Duration, String)> {
    timeline
        .caption_spans()
        .iter()
        .filter_map(|span| Some((span.at, timeline.shown_caption(span)?.text)))
        .collect()
}

#[test]
fn an_opening_plays_before_the_stretch_with_the_source_silent_under_it() {
    let piece = piece();
    let part = opening(&piece);
    let plain = cut(&piece, &[]);
    let timeline = cut(&piece, std::slice::from_ref(&part));
    let [first, stretch] = timeline.video() else {
        panic!("{:?}", timeline.video());
    };
    assert_eq!(first.narrated(), Some(PartPlace::Opening));
    // As long as its reading and a breath, on whole frames.
    assert!(first.duration > ms(4_310) && first.duration < ms(4_650));
    assert_eq!(frame_time(nearest_frame(first.duration)), first.duration);
    assert_eq!(stretch.at, first.duration);
    assert_eq!(stretch.duration, plain.duration());
    // It holds the frame the highlight starts on.
    assert_eq!(first.start, stretch.start);
    assert!(timeline.holds_still(0) && !timeline.holds_still(1));

    // Only the narrator is heard under it, and only the source after it.
    for at in [10, 1_000, 4_000] {
        assert_eq!(heard(&timeline, ms(at)), [(file(&part).into(), ms(at))]);
    }
    assert!(heard(&timeline, ms(4_400)).is_empty(), "a breath");
    let later = first.duration + ms(5_000);
    assert_eq!(
        heard(&timeline, later),
        [("piece-1.flac".into(), ms(25_000))]
    );
    // Every file it plays is there to be found.
    assert_eq!(
        timeline.files(),
        ["piece-1.mp4", file(&part), "piece-1.flac"]
    );

    // Its captions come first, and the highlight's after it as they were.
    let captions = shown(&timeline);
    assert_eq!(captions[0].0, ms(100));
    assert_eq!(captions[0].1, "Who reads the first book of");
    let own = shown(&plain);
    let rest: Vec<_> = captions
        .iter()
        .filter(|(at, _)| *at >= first.duration)
        .map(|(at, text)| (*at - first.duration, text.clone()))
        .collect();
    assert_eq!(rest, own);
    // Its words light up as they are said.
    let span = timeline.caption_spans()[0];
    assert_eq!(timeline.caption_word_starts(&span)[..2], [ms(100), ms(500)]);
}

#[test]
fn a_closing_follows_the_stretch_and_the_two_go_together() {
    let piece = piece();
    let (first, last) = (opening(&piece), closing(&piece));
    let plain = cut(&piece, &[]);
    let timeline = cut(&piece, std::slice::from_ref(&last));
    let item = &timeline.video()[1];
    assert_eq!(item.at, plain.duration());
    // The last frame the highlight showed.
    assert!(item.start < ms(60_000) && item.start + min_length() * 2 > ms(60_000));
    assert_eq!(
        heard(&timeline, item.at + ms(500)),
        [(file(&last).into(), ms(500))]
    );

    let both = cut(&piece, &[first, last.clone()]);
    let places: Vec<_> = both.video().iter().map(VideoItem::narrated).collect();
    assert_eq!(
        places,
        [Some(PartPlace::Opening), None, Some(PartPlace::Closing)]
    );
    let captions = shown(&both);
    assert!(captions.first().unwrap().1.starts_with("Who reads"));
    assert_eq!(captions.last().unwrap().1, "story.");
    assert!(captions.windows(2).all(|pair| pair[0].0 < pair[1].0));
    // The music goes down under every word, the narrator's too.
    let words: Vec<_> = both
        .speech(both.captions().spoken.iter().copied())
        .into_iter()
        .collect();
    assert_eq!(words.first().unwrap().0, ms(100));
    assert!(words.last().unwrap().1 > both.video()[2].at + ms(3_000));
    let end = both.video_end();
    let carded = both.with_touches(Touches {
        end_card: true,
        ..Touches::default()
    });
    assert_eq!(carded.end_card_span(), Some((end, END_CARD_TIME)));
}

#[test]
fn muted_it_plays_right_up_to_the_stretch_and_on_from_it() {
    let piece = piece();
    let muted = |part: NarratedPart| NarratedPart {
        backdrop: PartBackdrop::Muted,
        ..part
    };
    let timeline = cut(&piece, &[muted(opening(&piece)), muted(closing(&piece))]);
    let video = timeline.video();
    assert_eq!(video[0].start + video[0].duration, video[1].start);
    assert_eq!(video[1].start + video[1].duration, video[2].start);
    assert!(!timeline.holds_still(0) && !timeline.is_blurred(0));
    assert!(
        heard(&timeline, ms(500))
            .iter()
            .all(|(file, _)| file.starts_with("narrated"))
    );
    // The two never join into one clip.
    let mut joined = timeline.clone();
    let join = Edit::Join {
        track: Track::Video,
        index: 0,
    };
    assert_eq!(joined.apply(&join), Err(EditError::CannotJoin));

    // With nothing before the highlight, it plays its own first seconds.
    let mut early = piece.clone();
    early.stretch.start = ms(1_000);
    let timeline = cut(&early, &[muted(opening(&early))]);
    assert_eq!(timeline.video()[0].start, Duration::ZERO);

    let blurred = NarratedPart {
        backdrop: PartBackdrop::Blurred,
        ..opening(&piece)
    };
    let timeline = cut(&piece, &[blurred]);
    assert!(timeline.holds_still(0) && timeline.is_blurred(0) && !timeline.is_blurred(1));
}

#[test]
fn it_moves_whole_and_follows_the_clip_beside_it() {
    let piece = piece();
    let mut timeline = cut(&piece, &[opening(&piece)]);
    let first = timeline.clone();
    let video = |index| ItemRef::video(index);
    assert_eq!(
        timeline.trim_limits(video(0), Edge::End),
        Ok((Shift::ZERO, Shift::ZERO))
    );
    for track in [Track::Video, Track::Narration] {
        let split = Edit::Split {
            track,
            index: 0,
            at: ms(2_000),
        };
        assert_eq!(timeline.apply(&split), Err(EditError::OutsideItem));
        let trim = Edit::Trim {
            track,
            index: 0,
            edge: Edge::End,
            by: Shift::earlier(ms(1_000)),
        };
        assert_eq!(timeline.apply(&trim), Err(EditError::NoChange));
    }
    assert_eq!(timeline, first);
    // The clip after it starts later: so does the frame it holds.
    timeline
        .apply(&Edit::Trim {
            track: Track::Video,
            index: 1,
            edge: Edge::Start,
            by: Shift::later(ms(2_000)),
        })
        .unwrap();
    assert_eq!(timeline.video()[0].start, ms(22_000));
    // It is said once.
    let again = Edit::Insert {
        track: Track::Video,
        index: 0,
        item: Item::Video(timeline.video()[0].clone()),
    };
    assert_eq!(timeline.apply(&again), Err(EditError::Overlaps));
    // Captions stay in the voice they are of.
    let lines = timeline.captions().lines();
    let last = lines
        .iter()
        .rposition(|line| line.end <= piece.length)
        .unwrap();
    let (_, later) = timeline
        .trim_limits(ItemRef::caption(last), Edge::End)
        .unwrap();
    assert_eq!(
        later.move_time(lines[last].end),
        Some(piece.length),
        "not into the opening's"
    );
    let (earlier, _) = timeline
        .trim_limits(ItemRef::caption(last + 1), Edge::Start)
        .unwrap();
    assert_eq!(earlier, Shift::earlier(ms(100)));
}

#[test]
fn taken_out_it_leaves_the_highlight_as_it_was() {
    let piece = piece();
    let sting = asset(MediaKind::Audio, "sting.mp3", 2_000);
    for bed in [
        asset(MediaKind::Audio, "bed.mp3", 90_000),
        asset(MediaKind::Audio, "loop.mp3", 12_000),
    ] {
        let mut plain = cut(&piece, &[]).lay_soundtrack(None, Some(&bed)).unwrap();
        let (edit, _) = plain.place(&sting, Track::Sfx, ms(8_000)).unwrap();
        plain.apply(&edit).unwrap();

        let parts = [opening(&piece), closing(&piece)];
        let media = [bed.clone(), sting.clone()];
        let mut timeline =
            Timeline::restore_highlight(&saved(&plain, &piece), &piece, &parts, &media).unwrap();
        let by = timeline.video()[0].duration;
        // The sting stays on the moment it was put on.
        assert_eq!(timeline.sfx()[0].at, ms(8_000) + by);
        // The soundtrack plays under all of it.
        let music = timeline.music();
        assert_eq!(music[0].at, Duration::ZERO);
        assert_eq!(music.last().unwrap().end(), timeline.duration());
        assert!(music.windows(2).all(|pair| pair[0].end() == pair[1].at));
        assert!(!music.last().unwrap().fade_out.is_zero());
        let whole = timeline.clone();

        // Whichever way it goes, one undo brings it back.
        let mut history = History::default();
        let delete = Edit::Delete {
            track: Track::Narration,
            index: 0,
        };
        history.apply(&mut timeline, &delete).unwrap();
        assert!(!timeline.plays_part(PartPlace::Opening));
        let out = timeline.part_out(PartPlace::Closing).unwrap();
        history.apply(&mut timeline, &out).unwrap();
        assert_eq!(timeline.video(), plain.video());
        assert_eq!(timeline.music(), plain.music());
        assert_eq!(timeline.sfx(), plain.sfx());
        assert_eq!(timeline.narration(), plain.narration());
        assert_eq!(shown(&timeline), shown(&plain));
        assert_eq!(timeline.part_out(PartPlace::Closing), None);

        // Out, it stays out when the cut is opened again.
        let kept = saved(&timeline, &piece);
        let mut again = Timeline::restore_highlight(&kept, &piece, &parts, &media).unwrap();
        assert_eq!(again.video(), plain.video());
        // And goes back where it was, for nothing.
        for place in PartPlace::ALL {
            let back = again.part_back(place).unwrap();
            again.apply(&back).unwrap();
            assert_eq!(again.part_back(place), None);
        }
        assert_eq!(again, whole);

        history.undo(&mut timeline).unwrap();
        history.undo(&mut timeline).unwrap();
        assert_eq!(timeline, whole);
    }
}

#[test]
fn read_again_it_takes_its_place_with_its_new_words() {
    let piece = piece();
    let first = opening(&piece);
    let mut timeline = cut(&piece, std::slice::from_ref(&first));
    timeline
        .apply(&Edit::SetFraming {
            index: 0,
            framing: Framing::Blur,
        })
        .unwrap();
    let line = |timeline: &Timeline| timeline.caption_spans()[0].index;
    let index = line(&timeline);
    timeline
        .apply(&Edit::SetCaptionText {
            index,
            text: "Who reads a first book".into(),
        })
        .unwrap();
    let kept = saved(&timeline, &piece);
    // The same reading keeps what was changed over it.
    let same =
        Timeline::restore_highlight(&kept, &piece, std::slice::from_ref(&first), &[]).unwrap();
    assert_eq!(same, timeline);
    assert_eq!(shown(&same)[0].1, "Who reads a first book");

    let second = read(
        &piece,
        PartPlace::Opening,
        "Nobody reads a first book.",
        2_200,
    );
    let again =
        Timeline::restore_highlight(&kept, &piece, std::slice::from_ref(&second), &[]).unwrap();
    assert_eq!(again.video().len(), 2);
    assert_eq!(again.video()[0].framing, Framing::Blur);
    assert!(again.video()[0].duration < timeline.video()[0].duration);
    assert_eq!(shown(&again)[0].1, "Nobody reads a first book.");
    assert_eq!(heard(&again, ms(500)), [(file(&second).into(), ms(500))]);
    // Read again after it was taken out, it is back in.
    let out = timeline.part_out(PartPlace::Opening).unwrap();
    timeline.apply(&out).unwrap();
    let kept = saved(&timeline, &piece);
    let again =
        Timeline::restore_highlight(&kept, &piece, std::slice::from_ref(&second), &[]).unwrap();
    assert!(again.plays_part(PartPlace::Opening));

    // A part that is no more leaves nothing behind.
    let gone = Timeline::restore_highlight(&saved(&again, &piece), &piece, &[], &[]).unwrap();
    assert_eq!(gone, cut(&piece, &[]));
}

#[test]
fn text_and_rhythm_go_around_it() {
    let piece = piece();
    let parts = [
        read(&piece, PartPlace::Opening, "That damn book.", 1_400),
        closing(&piece),
    ];
    let timeline = cut(&piece, &parts);
    assert!(timeline.can_open_on_strongest());
    let touched = timeline.clone().with_touches(Touches {
        strongest: true,
        pauses: true,
        masked: Some(vec!["damn".into()]),
        ..Touches::default()
    });
    let video = touched.video();
    assert_eq!(video[0].narrated(), Some(PartPlace::Opening));
    // The strongest line comes after the opening, and before the rest.
    assert!(video[1].start > ms(39_000) && touched.touches().strongest);
    assert_eq!(video.last().unwrap().narrated(), Some(PartPlace::Closing));
    // A masked word is covered whoever says it.
    assert_eq!(shown(&touched)[0].1, "That d*** book.");
    let covers = touched.covers();
    assert!(covers[0].0 < ms(600) && covers.len() == 2, "{covers:?}");
    assert!(heard(&touched, ms(650)).is_empty());
    // All off again, it is the cut it was.
    let plain = touched.with_touches(Touches::default());
    assert_eq!(plain.video(), timeline.video());
}

#[test]
fn a_part_over_one_frame_stands_still_for_the_pacing_check() {
    let piece = piece();
    let limit = Duration::from_secs(4);
    let still = |part: NarratedPart| {
        let timeline = cut(&piece, &[part]);
        let part = timeline.video()[0].duration;
        (timeline.still_stretches(limit, |_| None), part)
    };
    let (stretches, length) = still(opening(&piece));
    assert_eq!(
        stretches,
        [StillStretch {
            at: Duration::ZERO,
            length,
        }]
    );
    // With the source playing on, silent, it moves.
    let muted = NarratedPart {
        backdrop: PartBackdrop::Muted,
        ..opening(&piece)
    };
    assert_eq!(still(muted).0, []);
}
