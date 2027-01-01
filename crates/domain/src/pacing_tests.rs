//! The pacing check (#475) on built cuts: what stands still, what counts
//! as a change, and the limit it is held to.

use std::time::Duration;

use crate::timeline::tests::{image, ms, narration, plan, scene};
use crate::{
    AspectRatio, ElementMotion, Entrance, Finish, Framing, Motion, MotionKind, MotionStrength,
    Picture, StillLimit, StillLimits, StillStretch, Timeline, Transition, TransitionKind,
    VideoFormat, VideoItem, VideoMeasures, VideoSource, frame_at, frame_time, style_still_limit,
};

const LIMIT: Duration = Duration::from_secs(5);

/// A cut of stills that change at each of `ends` (ms).
fn stills(ends: &[u64]) -> Timeline {
    let mut start = 0;
    let scenes = ends
        .iter()
        .enumerate()
        .map(|(index, &end)| {
            let mut record = scene(start, end);
            record.image = Some(image(&format!("scene-{index}.png")));
            start = end;
            record
        })
        .collect();
    Timeline::rough_cut(
        &plan(scenes),
        &narration(*ends.last().unwrap()),
        AspectRatio::Vertical,
    )
}

fn clip(file: &str, length: u64) -> VideoSource {
    VideoSource::Clip {
        file: file.into(),
        length: ms(length),
        stretched_from: None,
        from: Duration::ZERO,
    }
}

fn found(timeline: &Timeline) -> Vec<(u64, u64)> {
    composed(timeline, |_| None)
}

fn composed(
    timeline: &Timeline,
    entrances: impl Fn(usize) -> Option<Vec<Entrance>>,
) -> Vec<(u64, u64)> {
    timeline
        .still_stretches(LIMIT, entrances)
        .iter()
        .map(|still| {
            let round = |time: Duration| (time.as_secs_f64() * 1_000.0).round() as u64;
            (round(still.at), round(still.length))
        })
        .collect()
}

/// Cuts item `index` in two at `at` of its own time.
fn split(timeline: &mut Timeline, index: usize, at: u64) {
    let mut after = timeline.video[index].clone();
    after.start += ms(at);
    after.at += ms(at);
    after.duration -= ms(at);
    timeline.video[index].duration = ms(at);
    timeline.video.insert(index + 1, after);
}

fn enters(at: u64) -> Entrance {
    Entrance::At {
        time: ms(at),
        motion: ElementMotion::Entrance,
    }
}

#[test]
fn a_still_past_the_limit_is_listed_with_its_start_and_length() {
    let cut = stills(&[4_000, 12_000, 15_000]);
    assert_eq!(found(&cut), [(4_000, 8_000)]);
    let stretch = cut.still_stretches(LIMIT, |_| None)[0];
    assert_eq!(stretch.end(), ms(12_000));
}

#[test]
fn a_still_of_just_the_limit_is_not_listed() {
    assert_eq!(found(&stills(&[5_000, 10_000])), []);
    assert_eq!(found(&stills(&[5_100, 10_000])), [(0, 5_100)]);
}

#[test]
fn a_motion_over_a_still_is_a_change() {
    let mut cut = stills(&[8_000, 16_000]);
    cut.video[0].motion = Some(Motion::new(MotionKind::ZoomIn, MotionStrength::Subtle));
    assert_eq!(found(&cut), [(8_000, 8_000)]);
}

#[test]
fn a_clip_changes_until_it_ends_and_its_last_frame_is_held() {
    let mut cut = stills(&[8_000, 20_000]);
    cut.video[0].source = clip("a.mp4", 8_000);
    cut.video[1].source = clip("b.mp4", 5_000);
    assert_eq!(found(&cut), [(13_000, 7_000)]);
    // Trimmed into, the clip ends sooner.
    cut.video[1].start = ms(2_000);
    assert_eq!(found(&cut), [(11_000, 9_000)]);
    // Split in what it holds, it is held all the same.
    split(&mut cut, 1, 6_000);
    assert_eq!(found(&cut), [(11_000, 9_000)]);
}

#[test]
fn a_still_split_in_two_is_one_stretch_until_a_half_looks_different() {
    let mut cut = stills(&[8_000]);
    split(&mut cut, 0, 4_000);
    assert_eq!(found(&cut), [(0, 8_000)]);
    let mut framed = cut.clone();
    framed.video[1].framing = Framing::Fit;
    assert_eq!(found(&framed), []);
    // A wide frame shows every picture whole: the framing changes nothing.
    framed.aspect = AspectRatio::Landscape;
    assert_eq!(found(&framed), [(0, 8_000)]);
    let mut graded = cut.clone();
    graded.finish = Finish::Aged;
    assert_eq!(found(&graded), [(0, 8_000)]);
    graded.video[1].kept_as_is = true;
    assert_eq!(found(&graded), []);
}

#[test]
fn a_transition_is_a_change_while_it_plays() {
    let mut cut = stills(&[6_000, 12_000]);
    cut.video[1].transition = Some(Transition::new(TransitionKind::ALL[0], 30));
    assert_eq!(found(&cut), [(0, 5_500), (6_500, 5_500)]);
}

#[test]
fn the_cues_of_a_composed_scene_are_changes() {
    let mut cut = stills(&[20_000]);
    cut.video[0].source = clip("composed-1.mp4", 20_000);
    let cued = composed(&cut, |scene| {
        assert_eq!(scene, 0);
        Some(vec![enters(0), enters(3_000), enters(12_000)])
    });
    // 450 ms in, it has come in.
    assert_eq!(cued, [(3_450, 8_550), (12_450, 7_550)]);
    let settled = composed(&cut, |_| Some(vec![Entrance::Settled]));
    assert_eq!(settled, [(0, 20_000)]);
}

#[test]
fn a_composed_scene_trimmed_or_split_keeps_its_cues_in_place() {
    let mut cut = stills(&[20_000]);
    cut.video[0].source = clip("composed-1.mp4", 22_000);
    cut.video[0].start = ms(2_000);
    let cues = |_: usize| Some(vec![enters(0), enters(10_000)]);
    assert_eq!(composed(&cut, cues), [(0, 8_000), (8_450, 11_550)]);
    split(&mut cut, 0, 4_000);
    assert_eq!(composed(&cut, cues), [(0, 8_000), (8_450, 11_550)]);
}

#[test]
fn moves_that_overlap_are_one_change() {
    let mut cut = stills(&[11_000]);
    cut.video[0].source = clip("composed-1.mp4", 11_000);
    let cues = |_: usize| {
        Some(vec![
            Entrance::At {
                time: ms(6_000),
                motion: ElementMotion::Count,
            },
            enters(6_100),
        ])
    };
    assert_eq!(composed(&cut, cues), [(0, 6_000)]);
}

#[test]
fn a_scene_with_nothing_to_show_is_left_to_the_other_checks() {
    let cut = Timeline::rough_cut(
        &plan(vec![scene(0, 9_000)]),
        &narration(9_000),
        AspectRatio::Vertical,
    );
    assert_eq!(found(&cut), []);
}

#[test]
fn sound_that_outlasts_the_pictures_plays_over_black() {
    let mut cut = stills(&[4_000, 8_000, 16_000]);
    cut.video.pop();
    assert_eq!(found(&cut), [(8_000, 8_000)]);
    cut.video.clear();
    assert_eq!(found(&cut), [], "a cut with no picture says so elsewhere");
}

#[test]
fn an_ads_end_card_stands_still_to_be_read() {
    let mut cut = stills(&[4_000, 12_000]);
    cut.card = Some(1);
    assert_eq!(found(&cut), []);
}

#[test]
fn footage_is_measured_as_any_clip() {
    let mut cut = stills(&[4_000, 12_000]);
    cut.video[1] = VideoItem {
        picture: Picture::Footage("beach.mp4".into()),
        source: clip("beach.mp4", 8_000),
        ..cut.video[1].clone()
    };
    assert_eq!(found(&cut), []);
}

#[test]
fn a_limit_stays_in_its_range_and_each_format_has_its_own() {
    assert_eq!(StillLimit::new(0).seconds(), StillLimit::MIN);
    assert_eq!(StillLimit::new(90).seconds(), StillLimit::MAX);
    assert_eq!(StillLimit::new(7).duration(), Duration::from_secs(7));
    let limits = StillLimits::default();
    assert_eq!(limits.of(VideoFormat::Short).seconds(), 5);
    assert_eq!(limits.of(VideoFormat::Long).seconds(), 10);
    let changed = limits.with(VideoFormat::Long, StillLimit::new(12));
    assert_eq!(changed.of(VideoFormat::Long).seconds(), 12);
    assert_eq!(changed.short, limits.short);
}

#[test]
fn a_style_gives_the_middle_of_its_videos_median_shots() {
    let measured = |shot: u64| VideoMeasures {
        measured: ms(60_000),
        shots: 10,
        average_shot: ms(6_000),
        median_shot: ms(shot),
        loudness_tenths: None,
    };
    let limit = |shots: &[u64]| {
        let measures: Vec<_> = shots.iter().map(|shot| measured(*shot)).collect();
        style_still_limit(&measures)
    };
    assert_eq!(limit(&[]), None);
    assert_eq!(limit(&[3_400]), Some(ms(3_400)));
    assert_eq!(limit(&[9_000, 3_000, 4_000]), Some(ms(4_000)));
    assert_eq!(limit(&[3_000, 4_000]), Some(ms(3_500)));
    // A shot too short to ask of a still, and a video of one shot.
    assert_eq!(limit(&[700]), Some(ms(2_000)));
    assert_eq!(limit(&[90_000]), Some(ms(30_000)));
}

#[test]
fn a_stretch_ends_where_it_starts_and_its_length() {
    let still = StillStretch {
        at: ms(1_500),
        length: ms(6_000),
    };
    assert_eq!(still.end(), ms(7_500));
    assert!(still.holds(ms(1_500)) && still.holds(ms(7_499)));
    assert!(!still.holds(ms(1_499)) && !still.holds(ms(7_500)));
}

#[test]
fn a_stretch_that_reads_as_long_as_the_limit_is_not_listed() {
    let found = |end| stills(&[end]).still_stretches(LIMIT, |_| None).len();
    assert_eq!(found(5_000), 0);
    assert_eq!(found(5_049), 0, "it reads 5.0 s");
    assert_eq!(found(5_050), 1);
}

/// An element settles between two frames; a playhead sent to where the
/// stretch starts stands on the first of them, and its row is lit.
#[test]
fn a_playhead_sent_to_a_stretch_is_on_it() {
    let stretch = StillStretch {
        at: Duration::from_millis(13_850),
        length: Duration::from_millis(12_150),
    };
    let sent = frame_time(frame_at(stretch.at));
    assert!(sent < stretch.at);
    assert!(stretch.holds(sent));
    assert!(!stretch.holds(frame_time(frame_at(stretch.at) - 1)));
    assert!(!stretch.holds(stretch.end()));
}
