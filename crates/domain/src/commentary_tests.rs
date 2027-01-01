//! Commentary excerpts (#479) on built cuts: placing them, what an edit of
//! one does to every track, taking them off, putting them back, and what is
//! measured of them.

use std::time::{Duration, SystemTime};

use crate::timeline::tests::{asset, image, ms, narration, plan, scene};
use crate::{
    AspectRatio, Basis, CommentaryExcerpt, CommentaryExcerptId, Decibels, Declaration, Edge, Edit,
    EditError, ExcerptFootage, ExcerptLimit, ExcerptLimits, ExcerptMix, ExcerptSound,
    ExcerptWarning, History, Item, ItemRef, MediaAsset, MediaAssetId, MediaKind, MediaRights,
    Narration, PerformedPlace, Picture, Placing, ScenePlan, Shift, ShownExcerpts, ShownPercent,
    SourceRange, TiedSentence, Timeline, Track, WordTiming, WordTimings, frame_at, frame_time,
    min_length, moved_tie, nearest_frame, sentences, spoken_sentences,
};

const FILM: &str = "film.mp4";
const TEXT: &str = "One two. Three four. Five six. Seven eight.";

/// Four sentences of two seconds each, the last 0.2 s of each silent, over
/// four stills.
fn cut() -> (ScenePlan, Narration, Timeline) {
    cut_said_from(0)
}

/// [`cut`] with every word said `late` ms later.
fn cut_said_from(late: u64) -> (ScenePlan, Narration, Timeline) {
    let scenes = (0..4)
        .map(|n| {
            let mut scene = scene(n * 2_000, (n + 1) * 2_000);
            scene.image = Some(image(&format!("{n}.png")));
            scene
        })
        .collect();
    let plan = plan(scenes);
    let mut narration = narration(8_000);
    narration.text = crate::ScriptText::new(TEXT).unwrap();
    let mut from = 0;
    let words = TEXT
        .split_whitespace()
        .enumerate()
        .map(|(index, word)| {
            let start = TEXT[from..].find(word).unwrap() + from;
            from = start + word.len();
            let said = index as u64 / 2 * 2_000 + index as u64 % 2 * 900 + late;
            WordTiming {
                text: start..from,
                start: ms(said),
                end: ms(said + 905),
            }
        })
        .collect();
    narration.words = WordTimings::restore(TEXT, words).unwrap();
    let timeline = Timeline::rough_cut(&plan, &narration, AspectRatio::Landscape)
        .with_commentary(vec![FILM.into()]);
    (plan, narration, timeline)
}

fn film() -> MediaAsset {
    asset(MediaKind::Video, FILM, 100_000)
}

fn footage(stretches: &[(u64, u64)]) -> ExcerptFootage {
    ExcerptFootage {
        id: CommentaryExcerptId::new(),
        file: FILM.into(),
        length: ms(100_000),
        stretches: stretches
            .iter()
            .map(|&(start, end)| SourceRange {
                start: ms(start),
                end: ms(end),
            })
            .collect(),
        sound: ExcerptSound::default(),
    }
}

fn ends(narration: &Narration) -> Vec<Duration> {
    sentences(narration).iter().map(|said| said.end).collect()
}

/// `edit` made, checked to undo and redo exactly.
fn made(before: &Timeline, edit: &Edit) -> Timeline {
    let mut timeline = before.clone();
    let mut history = History::default();
    history.apply(&mut timeline, edit).unwrap();
    let after = timeline.clone();
    history.undo(&mut timeline).unwrap();
    assert_eq!(&timeline, before, "undone: {edit:?}");
    history.redo(&mut timeline).unwrap();
    assert_eq!(timeline, after, "redone: {edit:?}");
    after
}

fn place(
    timeline: &Timeline,
    narration: &Narration,
    excerpt: &ExcerptFootage,
    placing: Placing,
    at: u64,
) -> (Timeline, usize) {
    let (edit, placed) = timeline
        .place_excerpt(excerpt, placing, ms(at), &ends(narration))
        .unwrap();
    (made(timeline, &edit), placed.index)
}

fn audio(timeline: &mut Timeline, track: Track, items: &[(&str, u64, u64)]) {
    for &(file, at, length) in items {
        let (edit, _) = timeline
            .place(&asset(MediaKind::Audio, file, length), track, ms(at))
            .unwrap();
        timeline.apply(&edit).unwrap();
    }
}

/// The items of `track` as (start, length), in frames.
fn frames(timeline: &Timeline, track: Track) -> Vec<(u64, u64)> {
    let count = match track.lane() {
        Some(lane) => timeline.audio(lane).len(),
        None => timeline.video().len(),
    };
    (0..count)
        .map(|index| {
            let (at, length) = timeline.span(ItemRef { track, index }).unwrap();
            let start = nearest_frame(at);
            (start, nearest_frame(at + length) - start)
        })
        .collect()
}

#[test]
fn over_the_voice_it_covers_the_pictures_and_nothing_else_moves() {
    let (_, narration, mut before) = cut();
    audio(&mut before, Track::Music, &[("m.mp3", 0, 8_000)]);
    let excerpt = footage(&[(10_000, 13_000)]);
    let (after, index) = place(&before, &narration, &excerpt, Placing::OverVoice, 1_000);
    assert_eq!(index, 1);
    assert_eq!(
        frames(&after, Track::Video),
        [(0, 30), (30, 90), (120, 60), (180, 60)]
    );
    assert_eq!(after.narration(), before.narration());
    assert_eq!(after.music(), before.music());
    assert_eq!(after.excerpt_at(1), Some(excerpt.id));
    assert_eq!(after.excerpts(), [excerpt.id]);
    // A trim over the voice is any clip's.
    let trimmed = made(
        &after,
        &Edit::Trim {
            track: Track::Video,
            index: 1,
            edge: Edge::End,
            by: Shift::earlier(ms(1_000)),
        },
    );
    assert_eq!(trimmed.narration(), before.narration());
    assert_eq!(trimmed.duration(), ms(8_000));
    assert_eq!(frames(&trimmed, Track::Video)[2], (90, 60));
}

#[test]
fn in_a_pause_the_voice_stops_at_the_nearest_end_of_a_sentence() {
    let (_, narration, mut before) = cut();
    audio(&mut before, Track::Music, &[("m.mp3", 0, 8_000)]);
    audio(
        &mut before,
        Track::Sfx,
        &[("a.wav", 500, 500), ("b.wav", 3_000, 500)],
    );
    let excerpt = footage(&[(10_000, 13_000)]);
    let (after, index) = place(&before, &narration, &excerpt, Placing::InPause, 2_600);
    // The first sentence ends at 1.805 s: frame 54.
    assert_eq!(index, 1);
    assert_eq!(
        frames(&after, Track::Video),
        [(0, 54), (54, 90), (144, 6), (150, 60), (210, 60), (270, 60)]
    );
    assert_eq!(frames(&after, Track::Narration), [(0, 54), (144, 186)]);
    // The music plays across; the effects after it follow.
    assert_eq!(after.music(), before.music());
    assert_eq!(frames(&after, Track::Sfx), [(15, 15), (180, 15)]);
    // Every sentence is said over the picture it was.
    let (was, now) = (
        spoken_sentences(&before, &narration),
        spoken_sentences(&after, &narration),
    );
    assert_eq!(now.len(), was.len());
    assert_eq!(now[1].at, was[1].at + ms(3_000));
    // Nearer the start of the cut, it goes there.
    let (first, index) = place(&before, &narration, &excerpt, Placing::InPause, 300);
    assert_eq!(index, 0);
    assert_eq!(frames(&first, Track::Narration), [(90, 240)]);
}

#[test]
fn a_second_excerpt_goes_after_the_one_in_the_pause() {
    let (_, narration, before) = cut();
    let (first, second) = (footage(&[(0, 3_000)]), footage(&[(20_000, 22_000)]));
    let (one, _) = place(&before, &narration, &first, Placing::InPause, 1_800);
    let (two, index) = place(&one, &narration, &second, Placing::InPause, 4_800);
    assert_eq!(index, 2);
    assert_eq!(frames(&two, Track::Narration), [(0, 54), (204, 186)]);
    assert_eq!(two.excerpts(), [first.id, second.id]);
}

#[test]
fn with_no_voice_under_it_a_trim_moves_every_track() {
    let (_, narration, mut before) = cut();
    audio(&mut before, Track::Music, &[("m.mp3", 0, 8_000)]);
    let excerpt = footage(&[(10_000, 13_000)]);
    let (mut placed, index) = place(&before, &narration, &excerpt, Placing::InPause, 1_800);
    audio(
        &mut placed,
        Track::Sfx,
        &[("in.wav", 4_000, 500), ("after.wav", 5_000, 500)],
    );
    let trim = |edge, by| Edit::Trim {
        track: Track::Video,
        index,
        edge,
        by,
    };
    // Its last second and a half goes: an effect in it goes to where that
    // began, one after it follows the voice.
    let shorter = made(&placed, &trim(Edge::End, Shift::earlier(ms(1_500))));
    assert_eq!(frames(&shorter, Track::Narration), [(0, 54), (99, 186)]);
    assert_eq!(frames(&shorter, Track::Sfx), [(99, 6), (105, 15)]);
    assert_eq!(shorter.music(), placed.music());
    let longer = made(&placed, &trim(Edge::End, Shift::later(ms(1_000))));
    assert_eq!(frames(&longer, Track::Narration), [(0, 54), (174, 186)]);
    assert_eq!(frames(&longer, Track::Sfx), [(120, 15), (180, 15)]);
    let later = made(&placed, &trim(Edge::Start, Shift::later(ms(1_000))));
    assert_eq!(frames(&later, Track::Narration), [(0, 54), (114, 186)]);
    assert_eq!(frames(&later, Track::Sfx), [(90, 15), (120, 15)]);
    let earlier = made(&placed, &trim(Edge::Start, Shift::earlier(ms(1_000))));
    assert_eq!(frames(&earlier, Track::Narration), [(0, 54), (174, 186)]);
    assert_eq!(earlier.video()[index].start, ms(9_000));
}

#[test]
fn deleting_one_in_a_pause_closes_the_pause() {
    let (plan, narration, mut before) = cut();
    audio(
        &mut before,
        Track::Sfx,
        &[("a.wav", 500, 500), ("b.wav", 3_000, 500)],
    );
    let excerpt = footage(&[(10_000, 13_000)]);
    let (placed, index) = place(&before, &narration, &excerpt, Placing::InPause, 1_800);
    let gone = made(
        &placed,
        &Edit::Delete {
            track: Track::Video,
            index,
        },
    );
    assert_eq!(
        gone,
        made(&placed, &placed.take_off(excerpt.id, &plan).unwrap())
    );
    assert_eq!(gone.sfx(), before.sfx());
    assert_eq!(gone.duration(), before.duration());
    let starts = |cut: &Timeline| -> Vec<Duration> {
        spoken_sentences(cut, &narration)
            .iter()
            .map(|sentence| sentence.at)
            .collect()
    };
    assert_eq!(starts(&gone), starts(&before));
    // On another basis it is a clip like the others.
    let ordinary = placed.clone().with_commentary(Vec::new());
    let deleted = made(
        &ordinary,
        &Edit::Delete {
            track: Track::Video,
            index,
        },
    );
    assert_eq!(deleted.narration(), placed.narration());
}

#[test]
fn a_split_names_the_same_excerpt_and_only_its_halves_join() {
    let (_, narration, before) = cut();
    let excerpt = footage(&[(10_000, 13_000)]);
    let (placed, index) = place(&before, &narration, &excerpt, Placing::OverVoice, 1_000);
    let split = made(
        &placed,
        &Edit::Split {
            track: Track::Video,
            index,
            at: ms(2_000),
        },
    );
    assert_eq!(split.excerpt_at(index + 1), Some(excerpt.id));
    assert_eq!(split.excerpt_stretches(excerpt.id), excerpt.stretches);
    let mut other = split.clone();
    other.video[index + 1].excerpt = Some(CommentaryExcerptId::new());
    let join = Edit::Join {
        track: Track::Video,
        index,
    };
    assert!(other.apply(&join).is_err());
    assert_eq!(made(&split, &join), placed);
}

#[test]
fn taken_off_over_the_voice_its_time_goes_to_the_picture_beside_it() {
    let (plan, narration, before) = cut();
    let excerpt = footage(&[(10_000, 13_000)]);
    let (placed, _) = place(&before, &narration, &excerpt, Placing::OverVoice, 1_000);
    let off = made(&placed, &placed.take_off(excerpt.id, &plan).unwrap());
    assert_eq!(frames(&off, Track::Video), [(0, 120), (120, 60), (180, 60)]);
    assert_eq!(off.narration(), before.narration());
    // With nothing before it, the one after starts earlier.
    let (placed, _) = place(&before, &narration, &excerpt, Placing::OverVoice, 0);
    let off = made(&placed, &placed.take_off(excerpt.id, &plan).unwrap());
    assert_eq!(frames(&off, Track::Video), [(0, 120), (120, 60), (180, 60)]);
    assert_eq!(off.video()[0].scene(), Some(1));
    // Over all of it, the scenes the voice speaks come back.
    let whole = footage(&[(0, 8_000)]);
    let (placed, _) = place(&before, &narration, &whole, Placing::OverVoice, 0);
    let off = made(&placed, &placed.take_off(whole.id, &plan).unwrap());
    assert_eq!(off.video(), before.video());
}

#[test]
fn its_time_never_goes_to_another_excerpt_or_a_performed_clip() {
    let (plan, narration, before) = cut();
    let place_of = PerformedPlace {
        file: "take.mp4".into(),
        length: ms(2_000),
        start: ms(0),
        end: ms(2_000),
        framing: crate::Framing::default(),
    };
    let mut before = before.with_performed(vec![place_of.clone()]);
    let (edit, _) = before.put_performed(&place_of).unwrap();
    before.apply(&edit).unwrap();
    let (one, two) = (footage(&[(0, 3_000)]), footage(&[(50_000, 53_000)]));
    let (cut, _) = place(&before, &narration, &one, Placing::OverVoice, 2_000);
    let (cut, _) = place(&cut, &narration, &two, Placing::OverVoice, 5_000);
    let off = made(&cut, &cut.take_off(one.id, &plan).unwrap());
    assert_eq!(
        off.video()
            .iter()
            .map(|item| item.picture.clone())
            .collect::<Vec<_>>(),
        [
            Picture::Footage("take.mp4".into()),
            Picture::Scene(1),
            Picture::Scene(2),
            Picture::Footage(FILM.into()),
        ]
    );
    assert_eq!(
        frames(&off, Track::Video),
        [(0, 60), (60, 60), (120, 30), (150, 90)]
    );
}

#[test]
fn every_piece_of_it_comes_off_in_one_edit() {
    let (plan, narration, before) = cut();
    let excerpt = footage(&[(10_000, 13_000)]);
    let (mut cut, index) = place(&before, &narration, &excerpt, Placing::InPause, 1_800);
    cut.apply(&Edit::Split {
        track: Track::Video,
        index,
        at: ms(3_000),
    })
    .unwrap();
    // One half goes over the voice at the end.
    cut.apply(&Edit::Reorder { from: index, to: 5 }).unwrap();
    let off = made(&cut, &cut.take_off(excerpt.id, &plan).unwrap());
    assert!(off.excerpts().is_empty());
    assert!(cut.take_off(CommentaryExcerptId::new(), &plan).is_err());
}

#[test]
fn put_back_goes_where_its_first_sentence_is() {
    let (_, narration, before) = cut();
    let said = spoken_sentences(&before, &narration);
    let (one, two, three) = (
        footage(&[(0, 1_000), (5_000, 6_000)]),
        footage(&[(20_000, 21_000)]),
        footage(&[(30_000, 31_000)]),
    );
    let third = sentences(&narration)[2].start;
    let (edit, placed) = before
        .put_excerpts_back(&[
            (one.clone(), Placing::InPause, third),
            (two.clone(), Placing::InPause, third),
            (three.clone(), Placing::OverVoice, third),
        ])
        .unwrap();
    let after = made(&before, &edit);
    assert_eq!(placed.index, 2);
    // Before the sentence, one after another; the one over the voice goes
    // where it is heard.
    assert_eq!(after.excerpts(), [one.id, two.id, three.id]);
    assert_eq!(
        frames(&after, Track::Narration),
        [(0, 120), (210, 120)],
        "three seconds of pause"
    );
    assert_eq!(after.excerpt_stretches(one.id), one.stretches);
    let now = spoken_sentences(&after, &narration);
    assert_eq!(now[2].at, said[2].at + ms(3_000));
    let over = after.excerpts().len() + 1;
    assert_eq!(nearest_frame(after.video()[over + 1].at), 210);
    // The film the cut does not speak of any more goes nowhere.
    let mut silent = before.clone();
    silent
        .apply(&Edit::Delete {
            track: Track::Narration,
            index: 0,
        })
        .unwrap();
    assert!(
        silent
            .put_excerpts_back(&[(one, Placing::InPause, third)])
            .is_err()
    );
}

/// A sentence that starts between two frames may leave a sliver of its first
/// word before the excerpt: it still starts after it.
#[test]
fn a_sliver_of_a_word_is_not_where_a_sentence_starts() {
    let (_, narration, before) = cut_said_from(20);
    let start = sentences(&narration)[1].start;
    assert!(frame_time(nearest_frame(start)) > start);
    let excerpt = footage(&[(0, 3_000)]);
    let (edit, _) = before
        .put_excerpts_back(&[(excerpt, Placing::InPause, start)])
        .unwrap();
    let after = made(&before, &edit);
    let said = spoken_sentences(&after, &narration);
    assert!(said[1].at > ms(5_000), "{:?}", said[1].at);
}

#[test]
fn clips_of_the_file_that_name_none_get_one_each() {
    let (_, narration, before) = cut();
    let mut plain = before.clone().with_commentary(Vec::new());
    let stretch = |start, end| SourceRange {
        start: ms(start),
        end: ms(end),
    };
    for (from, at) in [(10_000, 2_000), (30_000, 0)] {
        let (edit, _) = plain
            .place_stretch(&film(), stretch(from, from + 1_000), ms(at))
            .unwrap();
        plain.apply(&edit).unwrap();
    }
    let mut named = Vec::new();
    let mut cut = plain.clone().with_commentary(vec![FILM.into()]);
    assert!(cut.excerpts().is_empty());
    assert!(cut.name_excerpts(FILM, |stretch, placing| {
        let id = CommentaryExcerptId::new();
        named.push((id, stretch, placing));
        id
    }));
    assert_eq!(cut.excerpts(), [named[0].0, named[1].0]);
    assert_eq!(named[0].1, stretch(30_000, 31_000));
    assert!(
        named
            .iter()
            .all(|(_, _, placing)| *placing == Placing::OverVoice)
    );
    assert!(!cut.name_excerpts(FILM, |_, _| unreachable!()));
    assert_eq!(spoken_sentences(&cut, &narration).len(), 4);
}

/// Numbers that look random and are the same every run.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % sides
    }
}

/// What the cut shows and says at each frame: the picture under every frame
/// of narration.
fn said_over(timeline: &Timeline, skip: &[CommentaryExcerptId]) -> Vec<(u64, Picture)> {
    timeline
        .video()
        .iter()
        .filter(|item| item.excerpt.is_none_or(|id| !skip.contains(&id)))
        .flat_map(|item| {
            let (from, to) = (nearest_frame(item.at), nearest_frame(item.end()));
            (from..to).filter_map(|frame| {
                let voice = timeline.narration().iter().find(|voice| {
                    nearest_frame(voice.at) <= frame && frame < nearest_frame(voice.end())
                })?;
                let said = voice.start + frame_time(frame).saturating_sub(voice.at);
                Some((nearest_frame(said), item.picture.clone()))
            })
        })
        .collect()
}

fn sound(timeline: &Timeline) {
    for track in [Track::Narration, Track::Music, Track::Sfx] {
        let items = timeline.audio(track.lane().unwrap());
        for item in items {
            assert!(item.duration >= min_length());
            assert!(item.start + item.duration <= item.length + ms(1));
        }
        for pair in items.windows(2) {
            assert!(pair[0].end() <= pair[1].at, "{track:?} overlaps");
        }
    }
    assert!(
        timeline
            .video()
            .iter()
            .all(|item| item.duration + Duration::from_micros(1) >= min_length())
    );
}

/// Placing, splitting, trimming and taking off excerpts in a pause, in any
/// order, never parts a word from its picture, and undoes exactly.
#[test]
fn no_edit_of_an_excerpt_in_a_pause_parts_the_voice_from_its_pictures() {
    for seed in 1..=300 {
        let mut dice = Dice(u64::wrapping_mul(seed, 0x9E37_79B9_7F4A_7C15));
        let (plan, narration, mut timeline) = cut();
        audio(
            &mut timeline,
            Track::Music,
            &[("m1.mp3", dice.roll(900), 2_500), ("m2.mp3", 4_100, 3_000)],
        );
        audio(
            &mut timeline,
            Track::Sfx,
            &[("a.wav", 700 + dice.roll(900), 400), ("b.wav", 5_000, 400)],
        );
        let start = timeline.clone();
        let was = said_over(&start, &[]);
        let mut history = History::default();
        let mut placed: Vec<CommentaryExcerptId> = Vec::new();
        let mut snapshots = vec![timeline.clone()];
        for _ in 0..12 {
            let clips: Vec<usize> = (0..timeline.video().len())
                .filter(|&index| timeline.excerpt_at(index).is_some())
                .collect();
            let edit = match (dice.roll(5), clips.is_empty()) {
                (0, _) | (_, true) => {
                    let from = dice.roll(80_000);
                    let excerpt = footage(&[(from, from + 100 + dice.roll(4_000))]);
                    placed.push(excerpt.id);
                    let at = ms(dice.roll(timeline.duration().as_millis() as u64));
                    timeline
                        .place_excerpt(&excerpt, Placing::InPause, at, &ends(&narration))
                        .unwrap()
                        .0
                }
                (kind, false) => {
                    let index = clips[dice.roll(clips.len() as u64) as usize];
                    let item = &timeline.video()[index];
                    let length = frame_at(item.duration).max(2);
                    let by = frame_time(1 + dice.roll(length));
                    let by = if dice.roll(2) == 0 {
                        Shift::later(by)
                    } else {
                        Shift::earlier(by)
                    };
                    let track = Track::Video;
                    match kind {
                        1 => Edit::Split {
                            track,
                            index,
                            at: item.at + frame_time(1 + dice.roll(length - 1)),
                        },
                        2 => Edit::Trim {
                            track,
                            index,
                            edge: if dice.roll(2) == 0 {
                                Edge::Start
                            } else {
                                Edge::End
                            },
                            by,
                        },
                        3 => Edit::Delete { track, index },
                        _ => {
                            let id = timeline.excerpt_at(index).unwrap();
                            timeline.take_off(id, &plan).unwrap()
                        }
                    }
                }
            };
            if history.apply(&mut timeline, &edit).is_ok() {
                snapshots.push(timeline.clone());
            }
            sound(&timeline);
            assert_eq!(said_over(&timeline, &placed), was, "seed {seed}: {edit:?}");
        }
        // Undone to the start, each step is exactly the cut there was.
        let after = snapshots.pop().unwrap();
        while let Some(before) = snapshots.pop() {
            assert!(history.undo(&mut timeline).unwrap());
            assert_eq!(timeline, before, "seed {seed}");
        }
        assert_eq!(timeline, start);
        while history.redo(&mut timeline).unwrap() {}
        assert_eq!(timeline, after, "seed {seed}");
    }
}

fn aloud(stretches: &[(u64, u64)]) -> ExcerptFootage {
    ExcerptFootage {
        sound: ExcerptSound::placed(Placing::InPause),
        ..footage(stretches)
    }
}

fn sounding(timeline: Timeline) -> Timeline {
    timeline.with_sounding(vec![FILM.into()])
}

/// What is heard follows what is shown, frame by frame.
fn sound_follows_the_picture(timeline: &Timeline) {
    let heard = timeline.excerpt_sounds();
    for pair in heard.windows(2) {
        assert!(pair[0].end() <= pair[1].at + ms(1), "one at a time");
    }
    for item in timeline.video() {
        for frame in nearest_frame(item.at)..nearest_frame(item.end()) {
            let middle = frame_time(frame) + frame_time(1) / 2;
            let shown = item.start + middle.saturating_sub(item.at);
            let plays = item.excerpt.is_some() && item.sound.on && shown < ms(100_000);
            let sound = (heard.iter()).find(|sound| sound.at <= middle && middle < sound.end());
            assert_eq!(sound.is_some(), plays, "frame {frame}");
            if let Some(sound) = sound {
                let played = sound.start + middle.saturating_sub(sound.at);
                assert!(played.abs_diff(shown) < frame_time(1), "frame {frame}");
                assert_eq!(sound.gain, item.sound.gain);
                assert!(sound.fade * 2 <= sound.duration);
            }
        }
    }
}

/// Whatever is done to the clips of excerpts, and undone, their sound is
/// that of the pictures there.
#[test]
fn an_excerpts_sound_follows_its_picture_through_any_edits() {
    for seed in 1..=300 {
        let mut dice = Dice(u64::wrapping_mul(seed, 0x9E37_79B9_7F4A_7C15));
        let (plan, narration, timeline) = cut();
        let mut timeline = sounding(timeline);
        let mut history = History::default();
        for _ in 0..14 {
            let clips: Vec<usize> = (0..timeline.video().len())
                .filter(|&index| timeline.excerpt_at(index).is_some())
                .collect();
            let track = Track::Video;
            let edit = if clips.is_empty() || dice.roll(4) == 0 {
                // Some of them run to the end of the file.
                let from = dice.roll(99_000);
                let placing = [Placing::InPause, Placing::OverVoice][dice.roll(2) as usize];
                let excerpt = ExcerptFootage {
                    sound: ExcerptSound {
                        on: dice.roll(4) > 0,
                        gain: Decibels::ZERO,
                    },
                    ..footage(&[(from, from + 200 + dice.roll(4_000))])
                };
                let at = ms(dice.roll(timeline.duration().as_millis() as u64));
                match timeline.place_excerpt(&excerpt, placing, at, &ends(&narration)) {
                    Ok((edit, _)) => edit,
                    Err(_) => continue,
                }
            } else {
                let index = clips[dice.roll(clips.len() as u64) as usize];
                let id = timeline.excerpt_at(index).unwrap();
                let item = &timeline.video()[index];
                let length = frame_at(item.duration).max(2);
                let by = frame_time(1 + dice.roll(length));
                match dice.roll(7) {
                    0 => Edit::Split {
                        track,
                        index,
                        at: item.at + frame_time(1 + dice.roll(length - 1)),
                    },
                    1 => Edit::Trim {
                        track,
                        index,
                        edge: [Edge::Start, Edge::End][dice.roll(2) as usize],
                        by: if dice.roll(2) == 0 {
                            Shift::later(by)
                        } else {
                            Shift::earlier(by)
                        },
                    },
                    2 => Edit::Delete { track, index },
                    3 => match timeline.take_off(id, &plan) {
                        Ok(edit) => edit,
                        Err(_) => continue,
                    },
                    4 => Edit::Reorder {
                        from: index,
                        to: dice.roll(timeline.video().len() as u64) as usize,
                    },
                    5 => {
                        history.undo(&mut timeline).unwrap();
                        sound_follows_the_picture(&timeline);
                        continue;
                    }
                    _ => Edit::SetExcerptSound {
                        excerpt: id,
                        sound: ExcerptSound {
                            on: dice.roll(3) > 0,
                            gain: Decibels::from_tenths(-10 * dice.roll(3) as i16),
                        },
                    },
                }
            };
            let _ = history.apply(&mut timeline, &edit);
            sound_follows_the_picture(&timeline);
        }
        while history.undo(&mut timeline).unwrap() {
            sound_follows_the_picture(&timeline);
        }
        while history.redo(&mut timeline).unwrap() {
            sound_follows_the_picture(&timeline);
        }
    }
}

#[test]
fn a_split_or_a_join_is_not_heard() {
    let (_, narration, before) = cut();
    let (before, index) = place(
        &sounding(before),
        &narration,
        &aloud(&[(10_000, 13_000)]),
        Placing::InPause,
        2_000,
    );
    let heard = before.excerpt_sounds();
    assert_eq!(heard.len(), 1);
    assert_eq!((heard[0].start, heard[0].duration), (ms(10_000), ms(3_000)));
    assert_eq!(heard[0].fade, ms(5));
    let track = Track::Video;
    let at = before.video()[index].at + ms(1_000);
    let split = made(&before, &Edit::Split { track, index, at });
    assert_eq!(split.video().len(), before.video().len() + 1);
    assert_eq!(split.excerpt_sounds(), heard);
}

#[test]
fn an_excerpts_sound_is_set_on_all_its_clips() {
    let (_, narration, before) = cut();
    let excerpt = footage(&[(10_000, 11_000), (20_000, 21_000)]);
    let (before, index) = place(
        &sounding(before),
        &narration,
        &excerpt,
        Placing::OverVoice,
        1_000,
    );
    assert_eq!(before.excerpt_sounds(), []);
    assert!(!before.is_heard(index));
    let sound = ExcerptSound {
        on: true,
        gain: Decibels::from_tenths(990),
    };
    let set = Edit::SetExcerptSound {
        excerpt: excerpt.id,
        sound,
    };
    let after = made(&before, &set);
    assert_eq!(after.excerpt_sounds().len(), 2);
    assert!(after.is_heard(index) && after.is_heard(index + 1));
    let kept = after.excerpt_sound(excerpt.id).unwrap();
    assert_eq!(kept.gain, crate::GAIN_RANGE.1);
    let mut again = after.clone();
    assert_eq!(again.apply(&set), Err(EditError::NoChange));
    let other = Edit::SetExcerptSound {
        excerpt: CommentaryExcerptId::new(),
        sound,
    };
    assert_eq!(again.apply(&other), Err(EditError::NoSuchItem));

    // A file with no sound, or not known to have any, plays none.
    let silent = after.clone().with_sounding(Vec::new());
    assert_eq!(silent.excerpt_sounds(), []);
    assert_eq!(silent, after, "it is no part of the cut");
}

#[test]
fn the_mix_mutes_every_excerpt_and_the_music_ducks_under_those_heard() {
    let (_, narration, before) = cut();
    let words = || (narration.words.as_slice().iter()).map(|word| (word.start, word.end));
    let (cut, index) = place(
        &sounding(before),
        &narration,
        &aloud(&[(10_000, 13_000)]),
        Placing::InPause,
        2_000,
    );
    let item = &cut.video()[index];
    let middle = item.at + item.duration / 2;
    let gain = |cut: &Timeline| cut.ducking(words()).unwrap().gain_at(middle);
    let mut quiet = cut.clone();
    quiet.mix.ducking.on = true;
    assert!(gain(&quiet) < -3.0);
    assert!(quiet.is_heard(index));

    let muted = made(
        &quiet,
        &Edit::SetExcerptMix(ExcerptMix {
            muted: true,
            gain: Decibels::from_tenths(-60),
        }),
    );
    assert!(!muted.is_heard(index));
    assert!(gain(&muted).abs() < 1e-3);

    // Soloing a lane silences them too, and the music still ducks as the
    // mix will.
    let mut soloed = quiet.clone();
    let lane = crate::AudioLane::Music;
    let mix = crate::LaneMix {
        solo: true,
        ..quiet.mix().lane(lane)
    };
    soloed.apply(&Edit::SetLane { lane, mix }).unwrap();
    assert!(!soloed.is_heard(index));
    assert_eq!(gain(&soloed), gain(&quiet));
}

#[test]
fn an_excerpt_in_a_pause_starts_with_its_sound_on() {
    let film = film();
    let picked = |placing| {
        CommentaryExcerpt::picked(
            film.project,
            film.id,
            SourceRange {
                start: ms(0),
                end: ms(1_000),
            },
            placing,
            SystemTime::UNIX_EPOCH,
        )
    };
    assert!(picked(Placing::InPause).sound.on);
    assert!(!picked(Placing::OverVoice).sound.on);
}

fn declared(asset: &MediaAsset, work: &str) -> Declaration {
    Declaration {
        asset: asset.id,
        project: asset.project,
        basis: Basis::Commentary { work: work.into() },
        credit_line: work.into(),
        notice: String::new(),
        declared_at: SystemTime::UNIX_EPOCH,
    }
}

fn kept(excerpt: &ExcerptFootage, asset: &MediaAsset) -> CommentaryExcerpt {
    let mut kept = CommentaryExcerpt::picked(
        asset.project,
        asset.id,
        excerpt.stretches[0],
        Placing::OverVoice,
        SystemTime::UNIX_EPOCH,
    );
    kept.id = excerpt.id;
    kept
}

#[test]
fn the_measures_count_what_plays() {
    let (_, narration, before) = cut();
    let film = film();
    let rights = MediaRights {
        declarations: vec![declared(&film, "Nosferatu, 1922")],
        ..MediaRights::default()
    };
    let shown = |timeline: &Timeline, excerpts: &[CommentaryExcerpt]| {
        ShownExcerpts::of(
            timeline,
            &narration,
            excerpts,
            std::slice::from_ref(&film),
            &rights,
        )
    };
    assert_eq!(shown(&before, &[]), None);
    let (one, two) = (
        footage(&[(10_000, 13_000)]),
        // A second of the first again, and held past the file's end.
        footage(&[(12_000, 14_000), (99_000, 100_000)]),
    );
    let (cut, _) = place(&before, &narration, &one, Placing::InPause, 1_800);
    let (mut cut, index) = place(&cut, &narration, &two, Placing::OverVoice, 6_000);
    cut.apply(&Edit::Trim {
        track: Track::Video,
        index: index + 1,
        edge: Edge::End,
        by: Shift::later(ms(1_000)),
    })
    .unwrap();
    let mut excerpts = [kept(&one, &film), kept(&two, &film)];
    let kept = shown(&cut, &excerpts).unwrap();
    let measures = kept.measures();
    assert_eq!((measures.count, measures.works), (2, 1));
    assert_eq!(measures.time, ms(7_000));
    // 10 to 14 s and the last second, of 100 s.
    assert_eq!(measures.files[0].share.whole(), Some(5));
    assert_eq!(kept.picture, cut.duration());
    // Within ten seconds of an excerpt all along: every sentence, and the
    // breaths between those the pause does not part.
    assert_eq!(kept.commentary, ms(7_805));
    assert_eq!(kept.sentences.len(), 4);
    assert_eq!(
        ShownExcerpts::from_json(&kept.to_json()),
        Some(kept.clone())
    );

    // What was left unsaid, and what passes the limits.
    let limits = ExcerptLimits::default();
    let readings = kept.readings(&excerpts, Some(narration.id));
    assert_eq!(
        kept.warnings(&readings, &limits),
        [
            ExcerptWarning::NoSentence(one.id),
            ExcerptWarning::NoPurpose(one.id),
            ExcerptWarning::NoSentence(two.id),
            ExcerptWarning::NoPurpose(two.id),
        ]
    );
    let tight = limits
        .with(ExcerptLimit::Length, Some(5))
        .with(ExcerptLimit::Share, Some(5))
        .with(ExcerptLimit::Commentary, Some(200));
    let warnings = kept.warnings(&readings, &tight);
    // 4 s is not over 5 s, and 5% is not over 5%.
    assert!(matches!(
        warnings[..],
        [_, _, _, _, ExcerptWarning::LowCommentary { limit: 200, .. }]
    ));
    excerpts[0].ties = vec![kept.sentences[1].tie()];
    excerpts[0].purpose = crate::Purpose::new(None, "the shadow").unwrap();
    excerpts[1].ties = vec![crate::TiedSentence {
        text: "Nine ten.".into(),
        place: 3,
    }];
    let readings = kept.readings(&excerpts, Some(narration.id));
    assert_eq!(readings[0].held[0].text, "Three four.");
    assert_eq!(
        kept.warnings(&readings, &limits),
        [
            ExcerptWarning::SentenceChanged {
                id: two.id,
                was: vec!["Nine ten.".into()],
            },
            ExcerptWarning::NoPurpose(two.id),
        ]
    );
    // Under another narration, what the render kept.
    let readings = kept.readings(&excerpts, None);
    assert!(readings[0].held.is_empty() && readings[0].lost.is_empty());
    // One forgotten since says no purpose is missing.
    let readings = kept.readings(&[], Some(narration.id));
    assert_eq!(kept.warnings(&readings, &limits).len(), 2);
}

#[test]
fn a_file_over_the_share_is_told_once() {
    let (_, narration, before) = cut();
    let mut film = film();
    film.duration = ms(10_000);
    let (mut one, mut two) = (footage(&[(0, 1_000)]), footage(&[(5_000, 6_000)]));
    (one.length, two.length) = (film.duration, film.duration);
    let (cut, _) = place(&before, &narration, &one, Placing::OverVoice, 0);
    let (cut, _) = place(&cut, &narration, &two, Placing::OverVoice, 4_000);
    let shown = ShownExcerpts::of(
        &cut,
        &narration,
        &[],
        std::slice::from_ref(&film),
        &MediaRights::default(),
    )
    .unwrap();
    let readings = shown.readings(&[], None);
    let over: Vec<_> = shown
        .warnings(&readings, &ExcerptLimits::default())
        .into_iter()
        .filter(|warning| matches!(warning, ExcerptWarning::ShareOver { .. }))
        .collect();
    assert_eq!(
        over,
        [ExcerptWarning::ShareOver {
            id: one.id,
            limit: 10
        }]
    );
}

#[test]
fn a_share_is_shown_in_tenths_under_one_percent() {
    let of = |part, whole| ShownPercent::of(ms(part), ms(whole)).value();
    assert_eq!(of(0, 1_000), 0.0);
    assert_eq!(of(1, 1_000_000), 0.1);
    assert_eq!(of(3, 1_000), 0.3);
    assert_eq!(of(9_99, 100_000), 1.0);
    assert_eq!(of(104, 1_000), 10.0);
    assert_eq!(of(3, 1), 300.0);
}

#[test]
fn limits_stay_on_what_a_form_offers() {
    for limit in ExcerptLimit::ALL {
        assert!(limit.choices().any(|value| value == limit.start()));
        for value in [i64::MIN, 0, 12, 13, 77, i64::MAX / 4] {
            let nearest = limit.nearest(value);
            assert!(limit.choices().any(|value| value == nearest), "{value}");
        }
        assert_eq!(ExcerptLimits::default().with(limit, None).get(limit), None);
    }
}

#[test]
fn what_is_put_on_every_track_must_hold_together() {
    let (_, narration, before) = cut();
    let excerpt = footage(&[(10_000, 10_010)]);
    assert!(
        before
            .place_excerpt(&excerpt, Placing::InPause, ms(0), &ends(&narration))
            .is_err()
    );
    // Media placed on the cut is not an excerpt.
    let insert = Edit::Insert {
        track: Track::Video,
        index: 0,
        item: Item::Video(crate::VideoItem::footage(&film()).unwrap()),
    };
    let after = made(&before, &insert);
    assert_eq!(after.excerpt_at(0), None);
    let _: MediaAssetId = film().id;
}

#[test]
fn a_sentence_tied_when_a_title_ended_one_is_tied_to_the_whole_of_it() {
    let text = "It is old. Dr. Voss kept one. Dr. Hall sold one.";
    let tie = |text: &str, place| TiedSentence {
        text: text.into(),
        place,
    };
    assert_eq!(
        moved_tie(text, &tie("Voss kept one.", 2)),
        Some(tie("Dr. Voss kept one.", 1))
    );
    // Of two alike, the one nearest to where it was.
    assert_eq!(
        moved_tie(text, &tie("Dr.", 3)),
        Some(tie("Dr. Hall sold one.", 2))
    );
    assert_eq!(moved_tie(text, &tie("It is old.", 0)), None);
    assert_eq!(moved_tie(text, &tie("Nobody said this.", 1)), None);
}
