//! Depth on a moving still (#480, ADR-0019): what is near moves a little
//! more than what is far, so a zoom or a pan gains a slight parallax.
//!
//! The nearest point of the picture follows the view, as every point of a
//! still without depth does; the farthest lags along the move, by
//! [`LAG`] of half the view at its end. `displace` draws it over the still
//! framed large, before `zoompan` takes the view: each point `q` of the
//! moved picture shows the still at `q` plus an offset, which grows from
//! nothing to its full size evenly with the move.
//!
//! The offsets are drawn by ffmpeg from the still's depth, a gray picture
//! of the still's own shape (white is near) framed as the still is. They
//! are smooth, so they are worked out at an eighth of the large picture's
//! size, once at the clip's first frame and once at the end of the move;
//! `xfade` makes those of every frame between, and they are drawn large as
//! they are used.
//!
//! The clips share what works on large pictures. ffmpeg keeps the memory a
//! filter took until the whole graph ends, a quarter of a gigabyte for one
//! `displace` with what feeds it at 1080p: with one for each clip, a long
//! video of stills would run the computer out. So the stills with depth go
//! one after the other through one lane, and each clip is cut out of what
//! comes out. A transition plays two clips at once, so the clips on its
//! sides take different lanes; there are two.

use std::path::Path;

use super::frames::FrameSize;
use super::render::{
    Framing, MOTION_OVERSAMPLE, Motion, frame_count, frame_seconds, movie, zoompan,
};

/// How far the farthest point lags by the end of the move, as a share of
/// half the view's size along it.
const LAG: f64 = 0.04;

/// The largest offset an 8-bit map holds, in pixels of the large picture.
/// Only a frame of 2160 lines gets there, and lags a little less.
const REACH: f64 = 127.0;

/// How many times smaller than the large picture the offsets are worked
/// out.
const MAP_SHRINK: u32 = 8;

/// The frame rate the maps fade in at, before they take the output's:
/// `xfade` lasts a minute at most, and a still may stay for longer.
const FADE_RATE: u32 = 1_000;

/// Where the whole picture shows with bars or a blur around it, how much of
/// its short side its depth takes to set in from those edges: they stay
/// straight.
const EDGE: f64 = 0.08;

/// The offsets of a motion at its end, for the farthest point: `push` plus
/// `grow` times how far the point is from `centre`, in pixels of the large
/// picture. A nearer point has less of them, the nearest none.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Lag {
    grow: f64,
    push: (f64, f64),
    centre: (f64, f64),
}

impl Lag {
    fn of(motion: &Motion, large: FrameSize) -> Lag {
        let (width, height) = (f64::from(large.width), f64::from(large.height));
        let (from, to) = (motion.from, motion.to);
        // A zoom in grows the far less than the near: it takes its picture
        // from farther out. A zoom out shrinks it less: from nearer in.
        let toward = |change: f64| {
            if change.abs() < 1e-9 {
                0.0
            } else {
                change.signum()
            }
        };
        let grow = LAG * toward(to.zoom - from.zoom);
        // In a pan the far travels less than the view: it shows what lies
        // back along the way.
        let back = |change: f64, side: f64| -toward(change) * LAG * side / to.zoom / 2.0;
        let push = (back(to.x - from.x, width), back(to.y - from.y, height));
        let largest =
            (grow.abs() * width / 2.0 + push.0.abs()).max(grow.abs() * height / 2.0 + push.1.abs());
        let share = (REACH / largest.max(1.0)).min(1.0);
        Lag {
            grow: grow * share,
            push: (push.0 * share, push.1 * share),
            // The point a zoom does not move.
            centre: (width * to.x, height * to.y),
        }
    }

    /// How far off point `at` along one axis shows the still, at the end.
    fn along(push: f64, grow: f64, centre: f64, at: f64) -> f64 {
        push + grow * (at - centre)
    }

    /// The offsets of `at` with `near` its depth (0.0 far, 1.0 near),
    /// `grown` of the way through the move.
    #[cfg(test)]
    fn offset(&self, at: (f64, f64), near: f64, grown: f64) -> (f64, f64) {
        let share = (1.0 - near) * grown;
        (
            share * Self::along(self.push.0, self.grow, self.centre.0, at.0),
            share * Self::along(self.push.1, self.grow, self.centre.1, at.1),
        )
    }

    /// `geq`'s expression of a map: 128 is no offset. `variable` is its
    /// coordinate along the axis and `scale` a pixel of the map in the
    /// large picture's.
    fn map(&self, axis: Axis, grown: f64, scale: f64) -> String {
        if !self.moves(axis) {
            return "128".to_owned();
        }
        let (push, centre, variable) = match axis {
            Axis::Across => (self.push.0, self.centre.0, "X"),
            Axis::Down => (self.push.1, self.centre.1, "Y"),
        };
        // `along`, written out: a constant and what each pixel adds.
        let first = Self::along(push, self.grow, centre, scale / 2.0);
        format!(
            "128.5+(1-lum(X,Y)/255)*({:.5}{:+.6}*{variable})",
            first * grown,
            self.grow * scale * grown
        )
    }

    /// Whether anything moves along `axis`.
    fn moves(&self, axis: Axis) -> bool {
        self.grow != 0.0
            || match axis {
                Axis::Across => self.push.0 != 0.0,
                Axis::Down => self.push.1 != 0.0,
            }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Axis {
    Across,
    Down,
}

impl Axis {
    const BOTH: [Axis; 2] = [Axis::Across, Axis::Down];

    fn label(self) -> char {
        match self {
            Axis::Across => 'x',
            Axis::Down => 'y',
        }
    }
}

/// How the depth goes into the frame as the still does; `None` for a
/// framing no still has.
fn depth_framing(framing: &Framing, FrameSize { width, height }: FrameSize) -> Option<String> {
    match framing {
        Framing::Crop { x, y } => Some(format!(
            "crop=w='min(iw,ih*{width}/{height})':h='min(ih,iw*{height}/{width})':\
             x='(iw-ow)*{x}':y='(ih-oh)*{y}',scale={width}:{height}:flags=bilinear"
        )),
        // The bars, and the blur, go with the view as what is nearest does,
        // and so do the picture's edges against them.
        Framing::Fit | Framing::Blur => {
            let edge = format!("(min(W,H)*{EDGE})");
            Some(format!(
                "geq=lum='max(lum(X,Y),255*(1-if(gt(W*{height},H*{width}*1.001),min(Y,H-1-Y),\
                 if(lt(W*{height}*1.001,H*{width}),min(X,W-1-X),{edge}))/{edge}))',\
                 scale={width}:{height}:force_original_aspect_ratio=decrease:flags=bilinear,\
                 pad={width}:{height}:(ow-iw)/2:(oh-ih)/2:color=white"
            ))
        }
        Framing::Path(_) | Framing::Close(_) | Framing::Near { .. } | Framing::Stacked { .. } => {
            None
        }
    }
}

/// A still that moves with depth.
pub(super) struct DeepStill<'a> {
    /// Its clip's place in the plan, which its labels end with.
    pub(super) index: usize,
    pub(super) depth: &'a Path,
    pub(super) framing: &'a Framing,
    pub(super) motion: Motion,
    /// The frames its clip makes.
    pub(super) frames: u64,
    /// Whether a transition joins it to the clip before it.
    pub(super) joined: bool,
}

impl DeepStill<'_> {
    /// Whether depth shows at all: in a framing a still has, with a view
    /// that moves.
    pub(super) fn shows(&self) -> bool {
        let any = FrameSize::new(2, 2);
        let lag = Lag::of(&self.motion, any);
        depth_framing(self.framing, any).is_some()
            && (lag.moves(Axis::Across) || lag.moves(Axis::Down))
    }

    /// The chains that draw its two small maps, frame by frame, from its
    /// depth: `[mx{index}]` and `[my{index}]`.
    fn maps(&self, large: FrameSize, fps: (u32, u32)) -> Vec<String> {
        let index = self.index;
        let small = small(large);
        let lag = Lag::of(&self.motion, large);
        // The move's share done at the first frame, and what is left of it.
        let span = frame_count(self.motion.length, fps).saturating_sub(1);
        let elapsed = frame_count(self.motion.elapsed, fps).min(span);
        let left = span - elapsed;
        let start = elapsed as f64 / span.max(1) as f64;
        let mut maps = Vec::new();
        for axis in Axis::BOTH {
            let across = match axis {
                Axis::Across => f64::from(large.width) / f64::from(small.width),
                Axis::Down => f64::from(large.height) / f64::from(small.height),
            };
            let map = |grown: f64| lag.map(axis, grown, across);
            maps.push((axis, 'e', map(1.0)));
            if lag.moves(axis) && left > 0 {
                maps.push((axis, 's', map(start)));
            }
        }
        let copies: String = maps
            .iter()
            .map(|(axis, end, _)| format!("[d{}{end}{index}]", axis.label()))
            .collect();
        let mut chains = vec![format!(
            "{},trim=end_frame=1,format=gray,{},setsar=1,format=gray,split={}{copies}",
            movie(self.depth),
            depth_framing(self.framing, small).unwrap_or_default(),
            maps.len()
        )];
        for (axis, end, map) in &maps {
            let n = axis.label();
            chains.push(format!(
                "[d{n}{end}{index}]geq=lum='{map}',{},{}[{n}{end}{index}]",
                repeated(self.frames),
                paced((FADE_RATE, 1)),
            ));
        }
        for axis in Axis::BOTH {
            let n = axis.label();
            let faded = if lag.moves(axis) && left > 0 {
                format!(
                    "[{n}s{index}][{n}e{index}]xfade=transition=fade:duration={}:offset=0",
                    frame_seconds(left, (FADE_RATE, 1))
                )
            } else {
                format!("[{n}e{index}]null")
            };
            chains.push(format!("{faded},{}[m{n}{index}]", paced(fps)));
        }
        chains
    }
}

/// The size the maps are worked out at.
fn small(large: FrameSize) -> FrameSize {
    let side = |side: u32| (side / MAP_SHRINK).max(2);
    FrameSize::new(side(large.width), side(large.height))
}

/// One picture for `frames` frames.
fn repeated(frames: u64) -> String {
    format!("loop=loop={}:size=1:start=0", frames.saturating_sub(1))
}

/// The frames one after the other at `rate`, whatever times they had.
fn paced((numerator, denominator): (u32, u32)) -> String {
    format!("settb={denominator}/{numerator},setpts=N,fps={numerator}/{denominator}")
}

/// Which stills go through each lane, by their place in `stills`, in the
/// order they play: a still joined by a transition to the one before it
/// takes the other lane.
fn lanes(stills: &[DeepStill]) -> [Vec<usize>; 2] {
    let mut lanes = [Vec::new(), Vec::new()];
    let mut lane = 0;
    for (place, still) in stills.iter().enumerate() {
        let follows = place > 0 && stills[place - 1].index + 1 == still.index;
        if still.joined && follows {
            lane = 1 - lane;
        }
        lanes[lane].push(place);
    }
    lanes
}

/// The chains that move `stills` with depth, each from its picture framed
/// large (`[l{index}]`, one frame) to its clip's frames of `size`
/// (`[z{index}]`).
pub(super) fn chains(stills: &[DeepStill], size: FrameSize, fps: (u32, u32)) -> Vec<String> {
    let large = size.times(MOTION_OVERSAMPLE);
    let mut chains = Vec::new();
    for still in stills {
        chains.push(format!(
            "[l{0}]{1},{2}[h{0}]",
            still.index,
            repeated(still.frames),
            paced(fps)
        ));
        chains.extend(still.maps(large, fps));
    }
    for (lane, places) in lanes(stills).iter().enumerate() {
        if places.is_empty() {
            continue;
        }
        let clips: Vec<&DeepStill> = places.iter().map(|&place| &stills[place]).collect();
        let joined = |label: &str| {
            let labels: String = clips
                .iter()
                .map(|still| format!("[{label}{}]", still.index))
                .collect();
            format!("{labels}concat=n={}:v=1:a=0", clips.len())
        };
        chains.push(format!("{}[lane{lane}]", joined("h")));
        for axis in Axis::BOTH {
            let n = axis.label();
            // `displace` moves each plane by its own plane of the map.
            chains.push(format!(
                "{},scale={}:{}:flags=bilinear,format=gray,\
                 split=3[{n}a{lane}][{n}b{lane}][{n}c{lane}];\
                 [{n}a{lane}][{n}b{lane}][{n}c{lane}]mergeplanes=0x001020:yuv444p[{n}{lane}]",
                joined(&format!("m{n}")),
                large.width,
                large.height,
            ));
        }
        // Where each clip's frames start in the lane.
        let mut end = 0;
        let views: Vec<(u64, &Motion, u64)> = clips
            .iter()
            .map(|still| {
                let first = end;
                end += still.frames;
                (first, &still.motion, still.frames)
            })
            .collect();
        let cut: String = clips
            .iter()
            .map(|still| format!("[o{}]", still.index))
            .collect();
        chains.push(format!(
            "[lane{lane}][x{lane}][y{lane}]displace=edge=smear,{},split={}{cut}",
            zoompan(&views, 1, size, fps),
            clips.len()
        ));
        for (still, (first, _, frames)) in clips.iter().zip(&views) {
            chains.push(format!(
                "[o{0}]trim=start_frame={first}:end_frame={1},setpts=PTS-STARTPTS[z{0}]",
                still.index,
                first + frames
            ));
        }
    }
    chains
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::super::render::View;
    use super::*;

    const LARGE: FrameSize = FrameSize::new(3840, 2160);

    fn motion(from: (f64, f64, f64), to: (f64, f64, f64)) -> Motion {
        let view = |(zoom, x, y)| View { zoom, x, y };
        Motion {
            from: view(from),
            to: view(to),
            length: Duration::from_secs(5),
            elapsed: Duration::ZERO,
        }
    }

    fn near(a: (f64, f64), b: (f64, f64)) -> bool {
        (a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01
    }

    #[test]
    fn a_zoom_in_leaves_the_far_behind_from_its_centre_out() {
        let lag = Lag::of(&motion((1.0, 0.5, 0.5), (1.15, 0.5, 0.5)), LARGE);
        assert!(near(lag.offset((1920.0, 1080.0), 0.0, 1.0), (0.0, 0.0)));
        // At the edge of the last view the far lags 4% of half the view.
        let half = 3840.0 / 1.15 / 2.0;
        let edge = lag.offset((1920.0 + half, 1080.0), 0.0, 1.0);
        assert!(near(edge, (0.04 * half, 0.0)), "{edge:?}");
        // The nearest goes with the view, and what is between, between.
        assert!(near(lag.offset((3000.0, 200.0), 1.0, 1.0), (0.0, 0.0)));
        let middle = lag.offset((1920.0 + half, 1080.0), 0.5, 1.0);
        assert!(near(middle, (0.02 * half, 0.0)));
        // Nothing has moved at the start.
        assert!(near(lag.offset((3000.0, 200.0), 0.0, 0.0), (0.0, 0.0)));
    }

    #[test]
    fn a_zoom_out_is_the_other_way_round() {
        let lag = Lag::of(&motion((1.15, 0.5, 0.5), (1.0, 0.5, 0.5)), LARGE);
        let edge = lag.offset((3840.0, 2160.0), 0.0, 1.0);
        assert!(near(edge, (-0.04 * 1920.0, -0.04 * 1080.0)), "{edge:?}");
    }

    #[test]
    fn a_pan_leaves_the_far_behind_along_its_way_only() {
        let right = Lag::of(&motion((1.15, 0.0, 0.5), (1.15, 1.0, 0.5)), LARGE);
        let lagged = 0.04 * 3840.0 / 1.15 / 2.0;
        // The same wherever it is, and back along the way.
        assert!(near(right.offset((10.0, 10.0), 0.0, 1.0), (-lagged, 0.0)));
        assert!(near(
            right.offset((3000.0, 900.0), 0.0, 1.0),
            (-lagged, 0.0)
        ));
        assert!(right.moves(Axis::Across) && !right.moves(Axis::Down));
        let left = Lag::of(&motion((1.15, 1.0, 0.5), (1.15, 0.0, 0.5)), LARGE);
        assert!(near(left.offset((10.0, 10.0), 0.0, 1.0), (lagged, 0.0)));
        // Up and down it goes by the view's height.
        let down = Lag::of(&motion((1.15, 0.5, 0.0), (1.15, 0.5, 1.0)), LARGE);
        let lagged = 0.04 * 2160.0 / 1.15 / 2.0;
        assert!(near(down.offset((10.0, 10.0), 0.0, 1.0), (0.0, -lagged)));
        assert!(!down.moves(Axis::Across) && down.moves(Axis::Down));
    }

    #[test]
    fn an_offset_never_outgrows_its_map() {
        let huge = FrameSize::new(7680, 4320);
        for motion in [
            motion((1.0, 0.5, 0.5), (1.08, 0.5, 0.5)),
            motion((1.25, 0.5, 0.5), (1.0, 0.5, 0.5)),
            motion((1.08, 0.0, 0.5), (1.08, 1.0, 0.5)),
        ] {
            let lag = Lag::of(&motion, huge);
            for corner in [(0.0, 0.0), (7680.0, 4320.0)] {
                let (x, y) = lag.offset(corner, 0.0, 1.0);
                assert!(x.abs() <= REACH + 0.01 && y.abs() <= REACH + 0.01);
            }
        }
    }

    fn still(index: usize, motion: Motion, joined: bool) -> DeepStill<'static> {
        DeepStill {
            index,
            depth: Path::new("d.png"),
            framing: &Framing::Crop { x: 0.5, y: 0.5 },
            motion,
            frames: 150,
            joined,
        }
    }

    fn graph(stills: &[DeepStill]) -> String {
        chains(stills, FrameSize::new(1920, 1080), (30, 1)).join(";")
    }

    #[test]
    fn a_pan_fades_in_one_map_and_holds_the_other() {
        let pan = motion((1.15, 0.0, 0.5), (1.15, 1.0, 0.5));
        let graph = graph(&[still(3, pan, false)]);
        assert_eq!(graph.matches("xfade").count(), 1);
        assert!(graph.contains("[xs3][xe3]xfade=transition=fade:duration=0.149000:offset=0"));
        assert!(graph.contains("[dye3]geq=lum='128',"));
    }

    #[test]
    fn a_clip_whose_move_is_over_holds_its_last_maps() {
        let zoom = Motion {
            elapsed: Duration::from_secs(9),
            ..motion((1.0, 0.5, 0.5), (1.15, 0.5, 0.5))
        };
        assert!(!graph(&[still(0, zoom, false)]).contains("xfade"));
    }

    #[test]
    fn stills_share_one_lane_and_a_transition_takes_the_other() {
        let zoom = motion((1.0, 0.5, 0.5), (1.15, 0.5, 0.5));
        let cuts: Vec<_> = (0..5).map(|index| still(index, zoom, false)).collect();
        let graph = graph(&cuts);
        assert_eq!(graph.matches("displace").count(), 1);
        assert_eq!(graph.matches("zoompan").count(), 1);
        assert!(graph.contains("[o4]trim=start_frame=600:end_frame=750,setpts=PTS-STARTPTS[z4]"));
        // 0 and 1 join, 1 and 2 cut, 2 and 3 join; 5 joins a clip that is
        // no still with depth.
        let joins = [(0, false), (1, true), (2, false), (3, true), (5, true)]
            .map(|(index, joined)| still(index, zoom, joined));
        assert_eq!(lanes(&joins), [vec![0, 3, 4], vec![1, 2]]);
    }

    #[test]
    fn a_framing_that_follows_someone_and_a_view_that_stays_have_no_depth() {
        let zoom = motion((1.0, 0.5, 0.5), (1.15, 0.5, 0.5));
        assert!(still(0, zoom, false).shows());
        let path = Framing::Path(Vec::new());
        assert!(
            !DeepStill {
                framing: &path,
                ..still(0, zoom, false)
            }
            .shows()
        );
        assert!(!still(0, motion((1.0, 0.5, 0.5), (1.0, 0.5, 0.5)), false).shows());
    }
}
