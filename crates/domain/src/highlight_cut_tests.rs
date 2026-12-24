//! A highlight's cut (#708): its picture and voice tied through every edit,
//! its captions from its own words, and what is saved of it.

use std::time::{Duration, SystemTime};

use crate::highlight_piece::tests::word;
use crate::timeline::tests::{asset, ms, narration, plan, scene};
use crate::*;

const PIECE: u64 = 71_713;

/// A piece of 71.713 s cut 21.713 s before its highlight of 30 s.
fn piece() -> HighlightPiece {
    let mut words = Vec::new();
    for (index, text) in "So that was it. They told me nobody would ever read a word of it, \
                          and I kept writing. Every night. What happened next I did not expect."
        .split_whitespace()
        .enumerate()
    {
        let start = 20_713 + 1_400 * index as u64;
        words.push(word(text, start, start + 900));
    }
    HighlightPiece {
        id: HighlightPieceId::new(),
        project: VideoProjectId::new(),
        owner: ProfileId::new(),
        picture: "piece-1.mp4".into(),
        voice: "piece-1.flac".into(),
        from: ms(8_287),
        length: ms(PIECE),
        stretch: SourceRange {
            start: ms(21_713),
            end: ms(51_713),
        },
        words,
        strongest: None,
        strong: Vec::new(),
        sounds: Vec::new(),
        made_at: SystemTime::UNIX_EPOCH,
        dub: None,
    }
}

fn cut() -> Timeline {
    Timeline::highlight_cut(&piece(), AspectRatio::Vertical)
}

fn frames(count: u64) -> Shift {
    Shift::later(frame_time(count))
}

fn split(track: Track, index: usize, at: Duration) -> Edit {
    Edit::Split { track, index, at }
}

/// What the picture and the voice play, as the render places them: each
/// clip in whole frames after the one before, each voice where it is put.
/// Every frame of the piece must have the voice of its moment to within a
/// frame, and every other must be silent.
pub(crate) fn assert_together(timeline: &Timeline, length: Duration) {
    let heard = timeline.played_narration();
    for (index, item) in timeline.narration().iter().enumerate() {
        let shown = &timeline.video()[timeline.pictured_by(index).unwrap()];
        if shown.is_piece() {
            assert_eq!((shown.at, shown.start), (item.at, item.start));
        }
    }
    let mut frame = 0;
    for item in timeline.video() {
        let count = nearest_frame(item.duration);
        for offset in 0..count {
            // Halfway through the frame: clear of the crossovers.
            let at = frame_time(frame + offset) + min_length() / 2;
            let voices: Vec<Duration> = heard
                .iter()
                .filter(|voice| voice.at <= at && at < voice.end())
                .map(|voice| voice.start + (at - voice.at))
                .collect();
            if item.narrated().is_some() {
                let part = heard
                    .iter()
                    .filter(|voice| voice.at <= at && at < voice.end())
                    .all(|voice| voice.file.starts_with("narrated-"));
                assert!(part && voices.len() <= 1, "the source heard at {at:?}");
            } else if item.is_piece() {
                let shown = item.start + frame_time(offset) + min_length() / 2;
                // The very last frame of the piece may be cut short.
                if shown + min_length() > length && voices.is_empty() {
                    continue;
                }
                assert_eq!(voices.len(), 1, "{at:?} of {timeline:#?}");
                assert!(
                    voices[0].abs_diff(shown) <= min_length(),
                    "{:?} heard over {shown:?}",
                    voices[0]
                );
            } else {
                assert!(voices.is_empty(), "heard over {:?}", item.picture);
            }
        }
        frame += count;
    }
}

#[test]
fn the_first_cut_plays_the_highlight_with_its_own_voice() {
    let timeline = cut();
    assert!(timeline.is_tied());
    let [item] = timeline.video() else {
        panic!("{:?}", timeline.video());
    };
    assert_eq!((item.start, item.duration), (ms(21_713), ms(30_000)));
    assert_eq!(item.source.file(), Some("piece-1.mp4"));
    assert!(item.is_piece() && item.scene().is_none());
    let [voice] = timeline.narration() else {
        panic!("{:?}", timeline.narration());
    };
    assert_eq!(voice.file, "piece-1.flac");
    assert_eq!((voice.start, voice.duration), (ms(21_713), ms(30_000)));
    assert_eq!(timeline.duration(), ms(30_000));
    assert_eq!(timeline.files(), ["piece-1.mp4", "piece-1.flac"]);
    assert_together(&timeline, ms(PIECE));

    // A stretch that goes past what the piece came out with stops there,
    // on a whole frame.
    let mut short = piece();
    short.stretch.end = ms(90_000);
    let timeline = Timeline::highlight_cut(&short, AspectRatio::Vertical);
    assert_eq!(timeline.duration(), ms(50_000));
}

#[test]
fn what_is_done_to_a_stretch_is_done_to_its_voice() {
    for track in [Track::Video, Track::Narration] {
        let mut timeline = cut();
        timeline.apply(&split(track, 0, ms(10_000))).unwrap();
        timeline.apply(&split(track, 1, ms(12_000))).unwrap();
        // The middle goes: the voice closes up with the picture.
        timeline.apply(&Edit::Delete { track, index: 1 }).unwrap();
        let voice = timeline.narration();
        assert_eq!(voice.len(), 2);
        assert_eq!((voice[1].at, voice[1].start), (ms(10_000), ms(33_713)));
        assert_eq!(timeline.duration(), ms(28_000));
        // The end first, then the start.
        timeline.apply(&Edit::Reorder { from: 1, to: 0 }).unwrap();
        assert_eq!(timeline.narration()[0].start, ms(33_713));
        assert_eq!(timeline.narration()[1].at, ms(18_000));
        timeline
            .apply(&Edit::Trim {
                track,
                index: 1,
                edge: Edge::Start,
                by: frames(30),
            })
            .unwrap();
        assert_eq!(timeline.narration()[1].start, ms(22_713));
        assert_eq!(timeline.duration(), ms(27_000));
        assert_together(&timeline, ms(PIECE));
    }
}

#[test]
fn the_voice_alone_is_never_moved_faded_or_put() {
    let mut timeline = cut();
    let before = timeline.clone();
    let track = Track::Narration;
    let item = Item::Audio(timeline.narration()[0].clone());
    for edit in [
        Edit::Move {
            track,
            index: 0,
            to: ms(1_000),
        },
        Edit::SetFades {
            track,
            index: 0,
            fade_in: ms(500),
            fade_out: ms(500),
        },
        Edit::Insert {
            track,
            index: 1,
            item,
        },
    ] {
        assert_eq!(timeline.apply(&edit), Err(EditError::WrongTrack));
    }
    let voice = ItemRef::narration(0);
    assert_eq!(timeline.move_limits(voice), Err(EditError::WrongTrack));
    assert_eq!(
        timeline.trim_limits(voice, Edge::End),
        timeline.trim_limits(ItemRef::video(0), Edge::End)
    );
    assert_eq!(timeline, before);
}

#[test]
fn either_end_is_lengthened_into_the_spare_seconds_and_no_further() {
    let mut timeline = cut();
    for (edge, by) in [(Edge::Start, -frames(9_000)), (Edge::End, frames(9_000))] {
        timeline
            .apply(&Edit::Trim {
                track: Track::Video,
                index: 0,
                edge,
                by,
            })
            .unwrap();
    }
    let item = &timeline.video()[0];
    // Whole frames of what there is: less than one is left on each side.
    assert!(item.start < min_length(), "{item:?}");
    let left = ms(PIECE) - (item.start + item.duration);
    assert!(left < min_length() * 2, "{left:?}");
    assert_eq!(frame_time(nearest_frame(item.duration)), item.duration);
    assert_together(&timeline, ms(PIECE));
}

#[test]
fn the_voice_waits_for_imported_media() {
    let mut timeline = cut();
    let walk = asset(MediaKind::Video, "media-walk.mov", 4_010);
    timeline.apply(&split(Track::Video, 0, ms(10_000))).unwrap();
    let (edit, at) = timeline.place(&walk, Track::Video, ms(10_000)).unwrap();
    assert_eq!(at, ItemRef::video(1));
    timeline.apply(&edit).unwrap();
    let voice = timeline.narration();
    assert_eq!(voice[0].end(), ms(10_000));
    assert_eq!(voice[1].at, ms(14_000));
    assert_eq!(timeline.pictured_by(1), Some(2));
    assert_eq!(timeline.pictured_by(2), None);
    assert_together(&timeline, ms(PIECE));
    // A cut in the voice after it is one in the stretch it belongs to.
    timeline
        .apply(&split(Track::Narration, 1, ms(20_000)))
        .unwrap();
    assert_eq!(timeline.video().len(), 4);
    assert_eq!(timeline.video()[3].at, ms(20_000));
}

#[test]
fn imported_media_ends_where_its_file_does() {
    // Nothing is said over it: there is no reason to hold its last frame.
    let mut timeline = cut();
    let walk = asset(MediaKind::Video, "media-walk.mov", 4_010);
    let (edit, _) = timeline.place(&walk, Track::Video, ms(0)).unwrap();
    timeline.apply(&edit).unwrap();
    let longer = Edit::Trim {
        track: Track::Video,
        index: 0,
        edge: Edge::End,
        by: frames(30),
    };
    assert_eq!(timeline.apply(&longer), Err(EditError::NoChange));
}

#[test]
fn the_voice_crosses_over_where_stretches_meet() {
    let mut timeline = cut();
    timeline.apply(&split(Track::Video, 0, ms(10_000))).unwrap();
    let whole = timeline.played_narration();
    // Two halves of a split play on: there is nothing to cross.
    assert_eq!(whole.len(), 1);
    assert_eq!(whole[0].duration, ms(30_000));
    assert_eq!(whole[0].fades(), (ms(5), ms(5)));

    timeline.apply(&split(Track::Video, 1, ms(12_000))).unwrap();
    timeline
        .apply(&Edit::Delete {
            track: Track::Video,
            index: 1,
        })
        .unwrap();
    let heard = timeline.played_narration();
    assert_eq!(heard.len(), 2);
    assert_eq!(heard[0].end(), ms(10_005));
    assert_eq!((heard[1].at, heard[1].start), (ms(9_995), ms(33_708)));
    assert_eq!((heard[0].fade_out, heard[1].fade_in), (ms(10), ms(10)));
    // The track itself stays whole: what is shown and saved does not
    // overlap.
    assert_eq!(timeline.narration()[1].at, ms(10_000));
    assert_eq!(timeline.duration(), ms(28_000));

    // A narrated cut plays what its track says.
    let narrated = Timeline::rough_cut(
        &plan(vec![scene(0, 2_000)]),
        &narration(2_000),
        AspectRatio::Vertical,
    );
    assert_eq!(narrated.played_narration(), narrated.narration());
}

#[test]
fn captions_come_from_the_words_and_never_mix_the_spare_ones_in() {
    let timeline = cut();
    let lines = timeline.captions().lines();
    // The first word before the highlight and the first of it are said in
    // one breath, and still are two captions.
    assert_eq!(lines[0].text, "So");
    assert!(lines[1].text.starts_with("that was"), "{lines:?}");
    let spans = timeline.caption_spans();
    assert_eq!(spans[0].index, 1);
    assert!(spans.iter().all(|span| span.end() <= timeline.duration()));

    // Lengthened, the cut finds the caption that was waiting there.
    let mut longer = timeline.clone();
    longer
        .apply(&Edit::Trim {
            track: Track::Video,
            index: 0,
            edge: Edge::Start,
            by: -frames(60),
        })
        .unwrap();
    assert_eq!(longer.caption_spans()[0].index, 0);

    // Words light up, cuts snap and music ducks where they are said.
    let piece = piece();
    let first = piece.words[1].start;
    assert_eq!(timeline.on_narration(first), Some(first - ms(21_713)));
    let spoken = timeline.speech(piece.word_times());
    assert!(spoken.iter().all(|(start, end)| start < end));
    // The last word is cut short: it has a start here, and no end.
    assert_eq!(
        timeline.word_boundaries(piece.word_times()).len(),
        spoken.len() * 2 - 1
    );
    assert!(timeline.ducking(piece.word_times()).is_some());
}

#[test]
fn a_stretch_of_a_piece_goes_on_a_cut_of_that_piece_alone() {
    let stretch = cut().video()[0].clone();
    let mut narrated = Timeline::rough_cut(
        &plan(vec![scene(0, 2_000)]),
        &narration(2_000),
        AspectRatio::Vertical,
    );
    let insert = |item: &VideoItem| Edit::Insert {
        track: Track::Video,
        index: 0,
        item: Item::Video(item.clone()),
    };
    assert_eq!(
        narrated.apply(&insert(&stretch)),
        Err(EditError::OutsideItem)
    );
    let mut past = stretch.clone();
    past.start = ms(PIECE - 1_000);
    assert_eq!(cut().apply(&insert(&past)), Err(EditError::OutsideItem));
    assert_eq!(
        cut().apply(&Edit::Replace {
            index: 0,
            count: 1,
            items: vec![past],
        }),
        Err(EditError::OutsideItem)
    );
    assert!(cut().apply(&insert(&stretch)).is_ok());
}

#[test]
fn a_saved_cut_opens_on_its_piece_with_the_voice_it_has_now() {
    let piece = piece();
    let mut timeline = Timeline::highlight_cut(&piece, AspectRatio::Vertical);
    let media = [
        asset(MediaKind::Video, "media-walk.mov", 4_010),
        asset(MediaKind::Audio, "bed.mp3", 60_000),
    ];
    timeline.apply(&split(Track::Video, 0, ms(10_000))).unwrap();
    for (asset, track) in [(&media[0], Track::Video), (&media[1], Track::Music)] {
        let (edit, _) = timeline.place(asset, track, ms(10_000)).unwrap();
        timeline.apply(&edit).unwrap();
    }
    timeline
        .apply(&Edit::SetCaptionText {
            index: 1,
            text: "That was the thing".into(),
        })
        .unwrap();
    let basis = CutBasis::Highlight { piece: piece.id };
    let saved = timeline.to_saved(piece.project, piece.owner, basis, SystemTime::UNIX_EPOCH);
    assert!(saved.narration_items.is_empty());
    assert_eq!(saved.basis.scene_plan(), None);
    assert_eq!(saved.video[0].picture, Picture::Piece);
    let restored = Timeline::restore_highlight(&saved, &piece, &[], &media).unwrap();
    assert_eq!(restored, timeline);

    // A cleaned voice takes the place of the one it was cleaned from.
    let mut cleaned = piece.clone();
    cleaned.voice = "piece-1-clean.flac".into();
    let restored = Timeline::restore_highlight(&saved, &cleaned, &[], &media).unwrap();
    assert_eq!(restored.video(), timeline.video());
    assert_eq!(restored.narration()[0].file, "piece-1-clean.flac");

    // Another piece, missing media, a stretch the piece does not have.
    let mut other = piece.clone();
    other.id = HighlightPieceId::new();
    assert_eq!(
        Timeline::restore_highlight(&saved, &other, &[], &media),
        None
    );
    assert_eq!(Timeline::restore_highlight(&saved, &piece, &[], &[]), None);
    let mut shorter = piece.clone();
    shorter.length = ms(40_000);
    assert_eq!(
        Timeline::restore_highlight(&saved, &shorter, &[], &media),
        None
    );

    // Neither kind of cut opens as the other.
    let scenes = plan(vec![scene(0, 2_000)]);
    let said = narration(2_000);
    assert_eq!(Timeline::restore(&saved, &scenes, &said, &media), None);
    let mut narrated = Timeline::rough_cut(&scenes, &said, AspectRatio::Vertical).to_saved(
        piece.project,
        piece.owner,
        CutBasis::Plan {
            scene_plan: scenes.id,
            narration: said.id,
        },
        SystemTime::UNIX_EPOCH,
    );
    assert_eq!(
        Timeline::restore_highlight(&narrated, &piece, &[], &media),
        None
    );
    narrated.video[0].picture = Picture::Piece;
    assert_eq!(Timeline::restore(&narrated, &scenes, &said, &media), None);
}

#[test]
fn a_highlight_follows_who_speaks_and_each_shot_takes_a_pick_that_undoes() {
    let piece = piece();
    let mut timeline = Timeline::highlight_cut(&piece, AspectRatio::Vertical);
    assert_eq!(timeline.video()[0].framing, Framing::Follow);
    // A 16:9 frame shows the picture whole, as it does any other.
    assert_eq!(
        timeline.video()[0].framing_in(AspectRatio::Landscape),
        Framing::Fit
    );
    let first = timeline.clone();
    let pick = |shot, window| Edit::SetShotWindow {
        shot: ms(shot),
        window,
    };
    let face = ShotWindow::Face(1);
    let undo = timeline.apply(&pick(2, Some(face))).unwrap();
    assert_eq!(timeline.windows().get(&ms(2)), Some(&face));
    assert_ne!(timeline, first);
    assert_eq!(
        timeline.apply(&pick(2, Some(face))),
        Err(EditError::NoChange)
    );
    let back = timeline
        .apply(&pick(2, Some(ShotWindow::CENTERED)))
        .unwrap();
    timeline.apply(&back).unwrap();
    assert_eq!(timeline.windows().get(&ms(2)), Some(&face));
    // Cutting the stretch in two leaves the shot's pick to both halves, and
    // it is saved with the cut.
    timeline.apply(&split(Track::Video, 0, ms(10_000))).unwrap();
    let basis = CutBasis::Highlight { piece: piece.id };
    let saved = timeline.to_saved(piece.project, piece.owner, basis, SystemTime::UNIX_EPOCH);
    let restored = Timeline::restore_highlight(&saved, &piece, &[], &[]).unwrap();
    assert_eq!(restored, timeline);
    assert_eq!(restored.windows(), timeline.windows());
    timeline
        .apply(&Edit::Join {
            track: Track::Video,
            index: 0,
        })
        .unwrap();
    timeline.apply(&undo).unwrap();
    assert_eq!(timeline, first);
    assert_eq!(timeline.apply(&pick(2, None)), Err(EditError::NoChange));

    // A cut of scenes has no shots to pick a window for.
    let scenes = plan(vec![scene(0, 2_000)]);
    let mut narrated = Timeline::rough_cut(&scenes, &narration(2_000), AspectRatio::Vertical);
    assert_eq!(
        narrated.apply(&pick(0, Some(face))),
        Err(EditError::NoSuchItem)
    );
}

/// A small generator of its own (xorshift64*), so a failure is the same
/// failure again.
struct Dice(u64);

impl Dice {
    fn below(&mut self, limit: u64) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) % limit.max(1)
    }

    fn time(&mut self, limit: Duration) -> Duration {
        Duration::from_nanos(self.below(limit.as_nanos() as u64))
    }

    /// Any edit the editor could ask for, most of them sound, at times
    /// that are on no frame.
    fn edit(&mut self, timeline: &Timeline, media: &[MediaAsset]) -> Edit {
        let track = if self.below(3) == 0 {
            Track::Narration
        } else {
            Track::Video
        };
        let count = match track {
            Track::Narration => timeline.narration().len(),
            _ => timeline.video().len(),
        } as u64;
        let index = self.below(count + 1) as usize;
        match self.below(9) {
            0 | 1 => {
                let (at, duration) = timeline
                    .span(ItemRef { track, index })
                    .unwrap_or((Duration::ZERO, ms(1_000)));
                split(track, index, at + self.time(duration))
            }
            2..=4 => {
                let by = self.time(ms(9_000));
                Edit::Trim {
                    track,
                    index,
                    edge: [Edge::Start, Edge::End][self.below(2) as usize],
                    by: if self.below(2) == 0 {
                        Shift::later(by)
                    } else {
                        Shift::earlier(by)
                    },
                }
            }
            5 => Edit::Reorder {
                from: self.below(count) as usize,
                to: self.below(count) as usize,
            },
            6 if timeline.video().len() > 1 => Edit::Delete { track, index },
            7 => {
                let (asset, track) = match self.below(2) {
                    0 => (&media[0], Track::Video),
                    _ => (&media[1], Track::Music),
                };
                let at = self.time(timeline.duration());
                match timeline.place(asset, track, at) {
                    Ok((edit, _)) => edit,
                    Err(_) => Edit::Reorder { from: 0, to: 0 },
                }
            }
            8 if timeline.video().len() > 1 => Edit::SetTransition {
                index,
                transition: Some(Transition::new(TransitionKind::Crossfade, 15)),
            },
            _ => Edit::ShowCaptions(!timeline.captions().shown()),
        }
    }
}

#[test]
fn picture_and_voice_stay_together_through_any_edits_and_undos() {
    let piece = piece();
    let media = [
        asset(MediaKind::Video, "media-walk.mov", 2_345),
        asset(MediaKind::Audio, "bed.mp3", 60_000),
    ];
    for seed in 1..=120 {
        let mut dice = Dice(0x9E37_79B9_7F4A_7C15_u64.wrapping_mul(seed));
        // Half of them with what a narrator says around the highlight.
        let parts = if seed % 2 == 0 {
            Vec::new()
        } else {
            crate::part_cut_tests::both(&piece)
        };
        let mut timeline =
            Timeline::highlight_cut(&piece, AspectRatio::Vertical).with_parts(&parts);
        let mut history = History::default();
        let first = timeline.clone();
        let mut states = vec![first.clone()];
        for _ in 0..60 {
            match dice.below(5) {
                0 if states.len() > 1 => {
                    assert!(history.undo(&mut timeline).unwrap(), "seed {seed}");
                    let undone = states.pop().unwrap();
                    assert_eq!(&timeline, states.last().unwrap(), "seed {seed}");
                    // Half the time it is made again.
                    if dice.below(2) == 0 {
                        assert!(history.redo(&mut timeline).unwrap(), "seed {seed}");
                        assert_eq!(timeline, undone, "seed {seed}");
                        states.push(undone);
                    }
                }
                _ => {
                    let before = timeline.clone();
                    let edit = dice.edit(&timeline, &media);
                    match history.apply(&mut timeline, &edit) {
                        Ok(()) => states.push(timeline.clone()),
                        Err(_) => assert_eq!(timeline, before, "seed {seed}: {edit:?}"),
                    }
                }
            }
            assert_together(&timeline, ms(PIECE));
        }
        // What is left saves and opens as it is.
        let basis = CutBasis::Highlight { piece: piece.id };
        let saved = timeline.to_saved(piece.project, piece.owner, basis, SystemTime::UNIX_EPOCH);
        assert_eq!(
            Timeline::restore_highlight(&saved, &piece, &parts, &media).as_ref(),
            Some(&timeline),
            "seed {seed}"
        );
        // And undone to the start, it is the first cut again.
        while states.pop().is_some() {
            assert_eq!(history.undo(&mut timeline), Ok(!states.is_empty()));
            assert_eq!(Some(&timeline), states.last().or(Some(&first)));
        }
    }
}

#[test]
fn a_soundtrack_plays_under_the_whole_cut_and_comes_out_as_it_went_in() {
    let cut = cut();
    let end = cut.duration();
    let long = asset(MediaKind::Audio, "long.mp3", 90_000);
    let under = cut.lay_soundtrack(None, Some(&long)).unwrap();
    assert_eq!(under.music().len(), 1);
    assert_eq!(under.music()[0].duration, end);
    assert!(under.music()[0].fade_out > Duration::ZERO);
    assert_eq!(under.duration(), end);
    assert!(under.mix().ducking.on, "the voice stays above it");

    // A short one plays again until the cut is over.
    let short = asset(MediaKind::Audio, "short.mp3", 12_000);
    let again = under
        .lay_soundtrack(Some("long.mp3"), Some(&short))
        .unwrap();
    let plays: Vec<_> = again
        .music()
        .iter()
        .map(|item| (item.at, item.duration))
        .collect();
    assert_eq!(
        plays,
        [
            (ms(0), ms(12_000)),
            (ms(12_000), ms(12_000)),
            (ms(24_000), end - ms(24_000))
        ]
    );
    assert_eq!(again.duration(), end);
    assert_eq!(again.lay_soundtrack(None, Some(&short)).unwrap(), again);
    assert_eq!(again.lay_soundtrack(Some("short.mp3"), None).unwrap(), cut);
    // The picture and the voice are as they were.
    assert_eq!(again.video(), cut.video());
    assert_eq!(again.narration(), cut.narration());

    // Beside music of the user's it plays where there is room, once.
    let own = asset(MediaKind::Audio, "own.mp3", 5_000);
    let (edit, _) = cut.place(&own, Track::Music, ms(10_000)).unwrap();
    let mut placed = cut.clone();
    placed.apply(&edit).unwrap();
    let both = placed.lay_soundtrack(None, Some(&long)).unwrap();
    assert_eq!(both.music().len(), 2);
    assert_eq!(both.lay_soundtrack(Some("long.mp3"), None).unwrap(), placed);
}

#[test]
fn another_voice_moves_no_cut_and_no_caption() {
    let piece = piece();
    let other = HighlightPiece {
        voice: piece.voice_file(PieceVoiceId::new()),
        ..piece.clone()
    };
    assert_eq!(other.first_voice(), piece.voice);
    assert!(other.voice.starts_with("piece-1-voice-"));
    let mut cut = Timeline::highlight_cut(&piece, AspectRatio::Vertical);
    cut.apply(&split(Track::Video, 0, ms(4_000))).unwrap();
    cut.apply(&Edit::Delete {
        track: Track::Video,
        index: 0,
    })
    .unwrap();
    let saved = cut.to_saved(
        piece.project,
        piece.owner,
        CutBasis::Highlight { piece: piece.id },
        SystemTime::UNIX_EPOCH,
    );
    let there = Timeline::restore_highlight(&saved, &other, &[], &[]).unwrap();
    assert_eq!(there.video(), cut.video());
    assert_eq!(there.caption_spans(), cut.caption_spans());
    let times = |cut: &Timeline| -> Vec<_> {
        cut.narration()
            .iter()
            .map(|item| (item.at, item.start, item.duration))
            .collect()
    };
    assert_eq!(times(&there), times(&cut));
    assert!(
        there
            .narration()
            .iter()
            .all(|item| item.file == other.voice)
    );
    let played = there.piece_played();
    assert_eq!(played.len(), 1);
    assert_eq!(played[0].start, piece.stretch.start + ms(4_000));
}
