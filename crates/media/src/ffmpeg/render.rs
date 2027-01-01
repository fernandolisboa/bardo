//! Rendering a timeline description: one video track of clips back to
//! back, audio tracks of clips placed on the timeline, cropped or fitted to
//! the output frame, mixed, and normalized to a loudness target. Audio
//! clips fade in and out, and a track can duck under a level envelope (the
//! music under the narration). Video clips join with a cut or a transition
//! (`xfade`) centered on the cut. A still can move: a slow zoom or pan
//! over its framed picture (`zoompan`), with depth or without (`parallax`).
//! Captions are burned in over the
//! joined picture (`captions`).
//!
//! The same filter graph feeds preview (raw frames on a pipe, from the
//! playhead on) and the final render (an MP4 file), so what the preview
//! shows is what the render writes.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::captions::{CaptionFiles, CaptionTrack, escape_graph, escape_option, path_option};
use super::credits::{self, CreditText};
use super::extras::Extras;
use super::finish;
use super::frames::{FrameSize, FrameStream};
use super::graph::Graph;
use super::parallax::{self, DeepStill};
use super::piece::SOUND_SLIP;
use super::process::{self, Span};
use super::{
    Ffmpeg, MediaError, Monitor, VideoEncoder, partial_path, path_arg, remove_partial, seconds,
};
use crate::PcmStream;
use bardo_domain::{Finish, TransitionKind};

/// Every audio stream is mixed at this rate and layout.
const SAMPLE_RATE: u32 = 48_000;

/// What to render. `media`'s own shape for now; the editor's timeline in
/// `domain` (#20) maps onto it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RenderPlan {
    /// Played back to back; the timeline is as long as these together.
    pub video: Vec<VideoClip>,
    pub audio: Vec<AudioTrack>,
    /// Burned in over the picture, when there are any.
    pub captions: Option<CaptionTrack>,
    /// Credits drawn over the picture (#442): the attribution card's pages
    /// and clips' credits while they play. Left out of a plan with none,
    /// so plans from before read the same.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub credits: Vec<CreditText>,
    /// A highlight's mark, bar, end card and tones (#713). Left out of a
    /// plan with none, so plans from before read the same.
    #[serde(default, skip_serializing_if = "Extras::is_empty")]
    pub extras: Extras,
    /// How much picture the video makes before the plan's start, left out
    /// of what it shows: a plan starting inside a transition makes its
    /// video from where the transition starts, so the transition plays on
    /// from where it was.
    #[serde(default, skip_serializing_if = "Duration::is_zero")]
    pub skipped: Duration,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VideoClip {
    pub source: ClipSource,
    /// Where in the source the clip starts (ignored for stills and black);
    /// in the time it plays, for a slowed one.
    pub start: Duration,
    /// Rounded to whole frames of the output rate. A source shorter than
    /// this holds its last frame to the end.
    pub duration: Duration,
    pub framing: Framing,
    /// How the picture goes into this clip from the one before; `None` for
    /// a cut (and on the first clip).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transition: Option<Transition>,
    /// How the view moves over a still's framed picture; ignored on video
    /// and black.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion: Option<Motion>,
    /// The still's depth, a gray picture of its shape (white is near):
    /// with it, what is near moves a little more than what is far as the
    /// view moves (#480, `super::parallax`). Ignored without a motion and
    /// where the framing is not a still's. Left out of a plan with none,
    /// so plans from before read the same.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth: Option<PathBuf>,
    /// A video played slower than it was made; ignored on stills and
    /// black.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slowed: Option<Slowed>,
    /// Where in the file the clip's own time starts, in the file's time
    /// (a found scene's in point): `start` and `slowed` count from here.
    /// Ignored on stills and black.
    #[serde(default, skip_serializing_if = "Duration::is_zero")]
    pub offset: Duration,
    /// Where the source's last frame is, in the time `start` counts, when
    /// it is known: a preview that starts past it shows that frame. Not in
    /// a stored plan, which is never read from its middle.
    #[serde(skip)]
    pub last_frame: Option<Duration>,
    /// How the clip is finished (#445, `super::finish`): conformed and
    /// graded, conformed only (`Neutral`), or as it comes (`None`). Left
    /// out of a plan with none, so plans from before read the same.
    /// Ignored on black.
    #[serde(
        default,
        with = "finish_code",
        skip_serializing_if = "finish_code::is_none"
    )]
    pub finish: Finish,
}

/// A video played slower than it was made: `recorded` of the source
/// lasts `played` (#260). The frames in between are blended from their
/// neighbours, so the slow motion does not stutter. A plan that plays it
/// no slower than it was made (`played` not above `recorded`) plays it as
/// it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Slowed {
    pub recorded: Duration,
    pub played: Duration,
}

/// How much more of its file a slowed clip reads than it shows: a few
/// frames of any clip a provider makes.
const SLOWED_READ_AHEAD: Duration = Duration::from_millis(100);

impl Slowed {
    /// Whether it slows anything at all.
    fn applies(&self) -> bool {
        !self.recorded.is_zero() && self.played > self.recorded
    }

    /// `played` of the clip's time, in the source's.
    fn in_source(&self, played: Duration) -> Duration {
        let nanos = played.as_nanos() * self.recorded.as_nanos() / self.played.as_nanos().max(1);
        Duration::from_nanos(u64::try_from(nanos).unwrap_or(u64::MAX))
    }
}

/// A view moving over a still's framed picture, from `from` to `to` over
/// `length` of the clip's own time: from the first frame the clip makes
/// (the start of the transition into it, when there is one) on. `elapsed`
/// is how much of the move came before that frame: a plan starting inside
/// the clip moves on from where it was. Before the move and after it the
/// view holds.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Motion {
    pub from: View,
    pub to: View,
    pub length: Duration,
    #[serde(default, skip_serializing_if = "Duration::is_zero")]
    pub elapsed: Duration,
}

/// A window of the frame's shape, `zoom` times smaller than the framed
/// picture (1.0 and up), placed `x` across (0.0 at the left edge, 1.0 at
/// the right) and `y` down the room it leaves.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct View {
    pub zoom: f64,
    pub x: f64,
    pub y: f64,
}

impl View {
    fn holds_together(&self) -> bool {
        (1.0..=10.0).contains(&self.zoom)
            && (0.0..=1.0).contains(&self.x)
            && (0.0..=1.0).contains(&self.y)
    }
}

/// How many times larger than the output a moving still is drawn before
/// the view is taken from it. `zoompan` places and sizes its window in
/// whole pixels of what it is given (in 4:4:4, so not in pairs), so a slow
/// move steps by up to half an output pixel times the zoom instead of a
/// whole one: smooth to the eye, where 3× costs twice the time and half
/// again the memory of 2× for a step hardly anyone sees (ADR-0019).
pub(super) const MOTION_OVERSAMPLE: u32 = 2;

/// A transition into a clip, around the cut: the clip starts `before`
/// ahead of the cut, and the clip before it plays on `after` past the cut.
/// Each holds its edge frame where its source has no picture there. Each
/// part rounds to whole frames of the output rate; together they are no
/// longer than either clip.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Transition {
    #[serde(with = "transition_code")]
    pub kind: TransitionKind,
    pub before: Duration,
    pub after: Duration,
}

impl Transition {
    pub fn duration(&self) -> Duration {
        self.before + self.after
    }
}

/// A transition kind by its stored code, so a plan can be written down.
mod transition_code {
    use bardo_domain::TransitionKind;
    use serde::{Deserialize, Deserializer, Serializer};

    pub(super) fn serialize<S: Serializer>(
        kind: &TransitionKind,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(kind.code())
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<TransitionKind, D::Error> {
        let code = String::deserialize(deserializer)?;
        code.parse().map_err(serde::de::Error::custom)
    }
}

/// A finish by its stored code, so a plan can be written down. A code of
/// a newer Bardo reads as no finish.
mod finish_code {
    use bardo_domain::Finish;
    use serde::{Deserialize, Deserializer, Serializer};

    pub(super) fn is_none(finish: &Finish) -> bool {
        *finish == Finish::None
    }

    pub(super) fn serialize<S: Serializer>(
        finish: &Finish,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(finish.code())
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Finish, D::Error> {
        let code = String::deserialize(deserializer)?;
        Ok(Finish::from_code(&code).unwrap_or_default())
    }
}

/// The `xfade` transition that draws `kind`.
fn xfade_name(kind: TransitionKind) -> &'static str {
    match kind {
        TransitionKind::Crossfade => "fade",
        TransitionKind::FadeBlack => "fadeblack",
        TransitionKind::FadeWhite => "fadewhite",
        TransitionKind::WipeLeft => "wipeleft",
        TransitionKind::WipeRight => "wiperight",
        TransitionKind::SlideLeft => "slideleft",
        TransitionKind::SlideRight => "slideright",
        TransitionKind::SlideUp => "slideup",
        TransitionKind::SlideDown => "slidedown",
        TransitionKind::ZoomIn => "zoomin",
    }
}

/// What a video clip shows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ClipSource {
    /// A video file.
    Video(PathBuf),
    /// A stretch of a highlight's piece (#708): a video file read by its
    /// own clock. What is on screen at each moment is what the file has
    /// there, however unevenly its pictures come, so the picture stays
    /// with a sound cut apart from it.
    Piece(PathBuf),
    /// One frame of a piece, the one on screen at the clip's `start`, held
    /// for the clip's whole length: what a narrator speaks over (#715).
    /// `blurred`, it is a ground for the words and no more.
    Held { path: PathBuf, blurred: bool },
    /// An image file, shown for the clip's whole length.
    Still(PathBuf),
    /// Black, where the timeline has nothing to show.
    Black,
}

/// How a source picture fills an output frame of another shape.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Framing {
    /// The largest window of the output's shape, placed `x` across (0.0 at
    /// the left edge, 1.0 at the right) and `y` down the source: a 9:16
    /// slice of a 16:9 clip moves along `x` only.
    Crop { x: f32, y: f32 },
    /// The whole picture, black bars around it.
    Fit,
    /// The whole picture over a blur of itself, which fills the bars.
    Blur,
    /// The same window as [`Framing::Crop`] on a way over the picture
    /// (#710): straight from point to point, and at once where two are at
    /// the same moment. Before the first point and after the last it stands
    /// still there.
    Path(Vec<PathPoint>),
    /// A smaller window than those, on its way (#717).
    Close(Window),
    /// [`Framing::Fit`], or [`Framing::Blur`] where `blur`, of a part of the
    /// picture in its own shape (#717): `share` of it each way, placed as a
    /// window is.
    Near {
        share: f32,
        x: f32,
        y: f32,
        blur: bool,
    },
    /// Two parts of the picture one above the other (#717), the upper one
    /// with `top_share` of the output's height.
    Stacked {
        top_share: f32,
        top: Pane,
        bottom: Pane,
        /// Whether a highlight's text goes at the foot of the upper one, and
        /// not over the top of the lower.
        text_above: bool,
    },
}

/// A window of any size: the share of the picture it takes each way, of the
/// shape of what it fills, and its way as in [`Framing::Path`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Window {
    pub across: f32,
    pub down: f32,
    pub way: Vec<PathPoint>,
}

/// What one part of [`Framing::Stacked`] shows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Pane {
    /// All of the picture, over a blur of itself.
    Whole,
    Window(Window),
}

impl Framing {
    /// Its windows that are on a way.
    fn windows(&self) -> impl Iterator<Item = &Window> {
        fn pane(pane: &Pane) -> Option<&Window> {
            match pane {
                Pane::Window(window) => Some(window),
                Pane::Whole => None,
            }
        }
        match self {
            Framing::Close(window) => [Some(window), None],
            Framing::Stacked { top, bottom, .. } => [top, bottom].map(pane),
            Framing::Crop { .. }
            | Framing::Fit
            | Framing::Blur
            | Framing::Path(_)
            | Framing::Near { .. } => [None, None],
        }
        .into_iter()
        .flatten()
    }

    /// The ways of its windows.
    fn ways(&self) -> impl Iterator<Item = &[PathPoint]> {
        let own = match self {
            Framing::Path(points) => Some(points.as_slice()),
            _ => None,
        };
        own.into_iter()
            .chain(self.windows().map(|window| window.way.as_slice()))
    }
}

/// One place of a moving window.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PathPoint {
    /// In the source's time, as the clip's `start` is.
    pub at: Duration,
    /// As in [`Framing::Crop`].
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudioTrack {
    pub clips: Vec<AudioClip>,
    pub gain_db: f32,
    /// Lowers the whole track where its dips are.
    pub duck: Option<Duck>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudioClip {
    pub source: PathBuf,
    /// Where in the source the clip starts.
    pub start: Duration,
    pub duration: Duration,
    /// Where on the timeline it plays.
    pub at: Duration,
    pub gain_db: f32,
    /// Linear fades from and to silence, over the clip as placed.
    pub fade_in: Duration,
    pub fade_out: Duration,
    /// How much of the clip as placed comes before `start`: a plan
    /// starting inside a clip leaves its head out, and its fade-in plays on
    /// from where it was.
    pub skipped: Duration,
    /// Read by the file's own clock (#752): where the file has no sound yet,
    /// or a gap in it, the clip is silent, so it stays with a picture read
    /// so ([`ClipSource::Piece`]). Said only where it is so: any other plan
    /// is written down as before.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub clocked: bool,
}

/// A level envelope: down by `depth_db` in each dip, linear in decibels.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Duck {
    pub depth_db: f32,
    /// In order and apart.
    pub dips: Vec<Dip>,
}

/// One dip: down from `start` to the full depth at `full`, held until
/// `release`, back up by `end`. Seconds on the plan's timeline; a plan
/// starting inside a dip has it begin before zero.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Dip {
    pub start: f64,
    pub full: f64,
    pub release: f64,
    pub end: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Output {
    pub size: FrameSize,
    pub fps: (u32, u32),
    pub encoder: VideoEncoder,
    /// Bits per second.
    pub video_bitrate: u32,
    pub audio_bitrate: u32,
}

/// A loudness target, as networks publish them (YouTube plays back at
/// about -14 LUFS).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LoudnessTarget {
    /// Integrated loudness, LUFS.
    pub integrated: f32,
    /// Maximum true peak, dBTP.
    pub true_peak: f32,
}

/// The loudness range `loudnorm` is given when measuring; the
/// measurements do not depend on it.
const MEASURED_RANGE: f32 = 11.0;

/// Measurements do not depend on the target, but `loudnorm` needs one.
pub(super) const REFERENCE_TARGET: LoudnessTarget = LoudnessTarget {
    integrated: -14.0,
    true_peak: -1.0,
};

/// Loudness as ffmpeg's `loudnorm` measured it (EBU R128). Silence
/// measures as minus infinity.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Loudness {
    pub integrated: f32,
    pub true_peak: f32,
    pub range: f32,
    pub threshold: f32,
    pub target_offset: f32,
}

impl Loudness {
    /// Whether there is no sound to speak of (`bardo_domain::SILENCE`).
    pub fn is_silent(&self) -> bool {
        !self.integrated.is_finite() || f64::from(self.integrated) < bardo_domain::SILENCE
    }
}

impl RenderPlan {
    /// How long the plan plays: its video, less what it skips.
    pub fn duration(&self) -> Duration {
        let made: Duration = self.video.iter().map(|clip| clip.duration).sum();
        made.saturating_sub(self.skipped)
    }

    /// Where each transition plays on the plan's timeline (before
    /// `skipped`), by the clip it leads into: from its start to its end.
    fn transition_spans(&self) -> Vec<(usize, Duration, Duration)> {
        let mut spans = Vec::new();
        let mut cut = Duration::ZERO;
        for (index, clip) in self.video.iter().enumerate() {
            if let Some(transition) = clip.transition.filter(|_| index > 0) {
                spans.push((
                    index,
                    cut.saturating_sub(transition.before),
                    cut + transition.after,
                ));
            }
            cut += clip.duration;
        }
        spans
    }

    /// The plan from `from` on, as if the timeline started there: what a
    /// preview starting at the playhead plays. Starting inside a
    /// transition, the video starts where the transition does and skips
    /// up to `from`.
    pub fn starting_at(&self, from: Duration) -> RenderPlan {
        let made_from = self.skipped + from;
        let video_from = self
            .transition_spans()
            .into_iter()
            .find(|&(_, start, end)| start < made_from && made_from < end)
            .map_or(made_from, |(_, start, _)| start);
        let mut video = Vec::new();
        let mut clip_start = Duration::ZERO;
        for (index, clip) in self.video.iter().enumerate() {
            let clip_end = clip_start + clip.duration;
            if clip_end > video_from {
                let skip = video_from.saturating_sub(clip_start);
                // The clip before it is gone, and its transition with it.
                let first = video.is_empty();
                let transition = clip.transition.filter(|_| !first);
                // The clip makes its first frame later: by what it skips,
                // and by the lead-in of a transition it no longer plays.
                let dropped = match clip.transition.filter(|_| index > 0 && first) {
                    Some(dropped) => dropped.before,
                    None => Duration::ZERO,
                };
                video.push(VideoClip {
                    start: match clip.source {
                        // The same frame however far in.
                        ClipSource::Held { .. } => clip.start,
                        _ => clip.last_frame.map_or(clip.start + skip, |last| {
                            (clip.start + skip).min(last.max(clip.start))
                        }),
                    },
                    duration: clip.duration - skip,
                    transition,
                    motion: clip.motion.map(|motion| Motion {
                        elapsed: motion.elapsed + dropped + skip,
                        ..motion
                    }),
                    ..clip.clone()
                });
            }
            clip_start = clip_end;
        }
        let from = made_from - self.skipped;
        let audio = self
            .audio
            .iter()
            .map(|track| AudioTrack {
                clips: track
                    .clips
                    .iter()
                    .filter(|clip| clip.at + clip.duration > from)
                    .map(|clip| {
                        let skip = from.saturating_sub(clip.at);
                        AudioClip {
                            start: clip.start + skip,
                            duration: clip.duration - skip,
                            at: clip.at.saturating_sub(from),
                            skipped: clip.skipped + skip,
                            ..clip.clone()
                        }
                    })
                    .collect(),
                gain_db: track.gain_db,
                duck: track.duck.as_ref().map(|duck| {
                    let shift = from.as_secs_f64();
                    Duck {
                        depth_db: duck.depth_db,
                        dips: duck
                            .dips
                            .iter()
                            .filter(|dip| dip.end > shift)
                            .map(|dip| Dip {
                                start: dip.start - shift,
                                full: dip.full - shift,
                                release: dip.release - shift,
                                end: dip.end - shift,
                            })
                            .collect(),
                    }
                }),
            })
            .collect();
        RenderPlan {
            video,
            audio,
            captions: self
                .captions
                .as_ref()
                .map(|captions| captions.starting_at(from)),
            credits: credits::starting_at(&self.credits, from),
            extras: self.extras.starting_at(from),
            skipped: made_from - video_from,
        }
    }

    fn check(&self) -> Result<(), MediaError> {
        if self.video.is_empty() {
            return Err(MediaError::InvalidPlan("no video clips"));
        }
        if self.video.iter().any(|clip| clip.duration.is_zero()) {
            return Err(MediaError::InvalidPlan("a video clip has no length"));
        }
        let outside = |x: f32, y: f32| !(0.0..=1.0).contains(&x) || !(0.0..=1.0).contains(&y);
        let no_share = |share: f32| !(0.01..=1.0).contains(&share);
        let bad_crop = self.video.iter().any(|clip| match &clip.framing {
            Framing::Crop { x, y } => outside(*x, *y),
            Framing::Near { share, x, y, .. } => outside(*x, *y) || no_share(*share),
            Framing::Stacked { top_share, .. } if !(0.1..=0.9).contains(top_share) => true,
            framing => {
                framing
                    .ways()
                    .flatten()
                    .any(|point| outside(point.x, point.y))
                    || framing
                        .windows()
                        .any(|window| no_share(window.across) || no_share(window.down))
            }
        });
        if bad_crop {
            return Err(MediaError::InvalidPlan("crop window outside the picture"));
        }
        let bad_path = self.video.iter().any(|clip| {
            (clip.framing.ways())
                .any(|way| way.is_empty() || !way.is_sorted_by_key(|point| point.at))
        });
        if bad_path {
            return Err(MediaError::InvalidPlan("a window's way out of order"));
        }
        let bad_motion = self
            .video
            .iter()
            .filter_map(|clip| clip.motion)
            .any(|motion| {
                motion.length.is_zero()
                    || !motion.from.holds_together()
                    || !motion.to.holds_together()
            });
        if bad_motion {
            return Err(MediaError::InvalidPlan("a motion goes outside the picture"));
        }
        // A clip's own time holds the end of the transition into it and
        // the start of the one out of it, and they must not overlap.
        let overlapping = self.video.iter().enumerate().any(|(index, clip)| {
            let into = clip
                .transition
                .filter(|_| index > 0)
                .map_or(Duration::ZERO, |t| t.after);
            let out = self
                .video
                .get(index + 1)
                .and_then(|next| next.transition)
                .map_or(Duration::ZERO, |t| t.before);
            into + out > clip.duration
        });
        if overlapping {
            return Err(MediaError::InvalidPlan("transitions overlap inside a clip"));
        }
        Ok(())
    }

    fn audio_clips(&self) -> impl Iterator<Item = (&AudioClip, f32, Option<&Duck>)> {
        self.audio.iter().flat_map(|track| {
            track
                .clips
                .iter()
                .filter(|clip| !clip.duration.is_zero())
                .map(move |clip| (clip, track.gain_db + clip.gain_db, track.duck.as_ref()))
        })
    }
}

/// What every clip is brought to before they are joined. The range is said
/// too: one clip whose file does not tell its own would take the whole graph
/// to full range, and leave black, and what is drawn over it, washed out.
const CLIP_FORMAT: &str = "format=pix_fmts=yuv420p:color_ranges=tv";

/// How far apart two clips of one file may be read together: what lies
/// between them is read for nothing.
const READ_ACROSS: Duration = Duration::from_secs(5);

/// How many clips from each on are read from one input, where the clip is
/// the first of them; 0 for one read with a clip before it. A cut with its
/// pauses taken out (#713) has dozens of clips of one file one after the
/// other: a decoder and a line of arguments for each would not fit.
fn read_together<T>(clips: &[T], follows: impl Fn(&T, &T) -> bool) -> Vec<usize> {
    let mut runs = vec![0; clips.len()];
    let mut first = 0;
    for index in 0..clips.len() {
        if index > 0 && !follows(&clips[index - 1], &clips[index]) {
            first = index;
        }
        runs[first] += 1;
    }
    runs
}

/// Whether a clip that starts at `next` of its file can be read with the
/// one that plays `start` for `duration` before it.
fn reads_on(start: Duration, duration: Duration, next: Duration) -> bool {
    next >= start && next <= start + duration + READ_ACROSS
}

/// One `-ss … -t … -i …` input.
#[derive(Debug, Clone, PartialEq)]
struct Input<'a> {
    source: InputSource<'a>,
    start: Duration,
    duration: Duration,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum InputSource<'a> {
    File(&'a Path),
    /// A video read by its own clock: from the keyframe before the start,
    /// what comes before it having times below zero.
    Clocked(&'a Path),
    /// An image repeated at the rate given.
    Still(&'a Path, (u32, u32)),
    /// A black picture at the rate given.
    Black((u32, u32)),
}

/// Whole frames of `duration` at `fps`, rounded to the nearest.
pub(super) fn frame_count(duration: Duration, (numerator, denominator): (u32, u32)) -> u64 {
    let numerator = u128::from(numerator);
    let denominator = u128::from(denominator.max(1));
    let nanos = duration.as_nanos();
    ((nanos * numerator + denominator * 500_000_000) / (denominator * 1_000_000_000)) as u64
}

/// `frames` frames at `fps`, in seconds as ffmpeg reads them.
pub(super) fn frame_seconds(frames: u64, (numerator, denominator): (u32, u32)) -> String {
    let seconds = frames as f64 * f64::from(denominator) / f64::from(numerator.max(1));
    format!("{seconds:.6}")
}

/// The filters that make a `width`x`height` picture from a source picture
/// of any shape, as `framing` says: a run of filters that takes one stream
/// and gives one, `index` telling its labels from others'. `frames`
/// says which frames of the output it makes.
fn framing_filter(
    framing: &Framing,
    index: &str,
    width: u32,
    height: u32,
    frames: &MadeFrames,
) -> String {
    match framing {
        Framing::Crop { x, y } => format!(
            "crop=w='min(iw,ih*{width}/{height})':h='min(ih,iw*{height}/{width})':\
             x='(iw-ow)*{x}':y='(ih-oh)*{y}',scale={width}:{height}:flags=bicubic"
        ),
        Framing::Fit => format!(
            "scale={width}:{height}:force_original_aspect_ratio=decrease:flags=bicubic,\
             pad={width}:{height}:(ow-iw)/2:(oh-ih)/2"
        ),
        // The blur is made at a quarter of the size, where nothing of it is
        // lost and it costs a sixteenth, and a little darker, so the picture
        // stands out from it.
        Framing::Blur => {
            let (small_width, small_height) = ((width / 8).max(1) * 2, (height / 8).max(1) * 2);
            let sigma = f64::from(small_width.min(small_height)) * BLUR_SHARE;
            format!(
                "split[b{index}][f{index}];\
                 [b{index}]scale={small_width}:{small_height}:\
                 force_original_aspect_ratio=increase:flags=area,\
                 crop={small_width}:{small_height},format=yuv420p,gblur=sigma={sigma:.2}:steps=2,\
                 lutyuv=y='16+(val-16)*{BLUR_LIGHT}':u='128+(val-128)*{BLUR_LIGHT}':\
                 v='128+(val-128)*{BLUR_LIGHT}',scale={width}:{height}:flags=bicubic,\
                 setsar=1[c{index}];\
                 [f{index}]scale={width}:{height}:force_original_aspect_ratio=decrease:\
                 flags=bicubic,setsar=1[p{index}];\
                 [c{index}][p{index}]overlay=(W-w)/2:(H-h)/2"
            )
        }
        Framing::Near { share, x, y, blur } => {
            let framing = if *blur { Framing::Blur } else { Framing::Fit };
            format!(
                "crop=w='iw*{share:.5}':h='ih*{share:.5}':x='(iw-ow)*{x}':y='(ih-oh)*{y}',{}",
                framing_filter(&framing, index, width, height, frames)
            )
        }
        Framing::Close(window) => window_filter(window, width, height, frames),
        Framing::Stacked {
            top_share,
            top,
            bottom,
            ..
        } => {
            // Whole pairs of rows: colour is kept for two at a time.
            let upper = ((height as f32 * top_share / 2.0).round() as u32 * 2)
                .clamp(2, height.saturating_sub(2).max(2));
            let part = |pane: &Pane, name: &str, height: u32| match pane {
                Pane::Whole => framing_filter(
                    &Framing::Blur,
                    &format!("{index}{name}"),
                    width,
                    height,
                    frames,
                ),
                Pane::Window(window) => window_filter(window, width, height, frames),
            };
            format!(
                "split[t{index}][u{index}];[t{index}]{},setsar=1[ta{index}];\
                 [u{index}]{},setsar=1[ua{index}];[ta{index}][ua{index}]vstack",
                part(top, "t", upper),
                part(bottom, "u", height - upper),
            )
        }
        Framing::Path(points) => {
            let across = way(points, frames, |point| point.x);
            let down = way(points, frames, |point| point.y);
            // A window that stands still for as long as the clip lasts is a
            // plain crop.
            if let (Way::Still(x), Way::Still(y)) = (&across, &down) {
                return framing_filter(
                    &Framing::Crop { x: *x, y: *y },
                    index,
                    width,
                    height,
                    frames,
                );
            }
            // Sized first, so the window moves by pixels of the output and
            // not of the source, which would show as steps.
            format!(
                "scale={width}:{height}:force_original_aspect_ratio=increase:flags=bicubic,\
                 crop={width}:{height}:x='(iw-ow)*({across})':y='(ih-oh)*({down})':exact=1"
            )
        }
    }
}

/// The filters that fill `width`x`height` with what `window` shows.
fn window_filter(window: &Window, width: u32, height: u32, frames: &MadeFrames) -> String {
    let axis = |place: fn(&PathPoint) -> f32, share: f32| {
        let whole = way(&window.way, frames, place);
        let (least, most) = match &whole {
            Way::Still(place) => (*place, *place),
            Way::Moves(_) => (window.way.iter().map(place))
                .fold((1.0_f32, 0.0_f32), |(least, most), at| {
                    (least.min(at), most.max(at))
                }),
        };
        // All it comes over on its way.
        let over = share + (most - least) * (1.0 - share);
        let start = match 1.0 - over {
            room if room > 1e-5 => (least * (1.0 - share) / room).clamp(0.0, 1.0),
            _ => 0.0,
        };
        (whole, least, most - least, over, start)
    };
    let (across, left, wide, over_wide, x) = axis(|point| point.x, window.across);
    let (down, top, high, over_high, y) = axis(|point| point.y, window.down);
    let part = format!(
        "crop=w='iw*{over_wide:.5}':h='ih*{over_high:.5}':x='(iw-ow)*{x:.5}':y='(ih-oh)*{y:.5}'"
    );
    if let (Way::Still(_), Way::Still(_)) = (&across, &down) {
        return format!("{part},scale={width}:{height}:flags=bicubic");
    }
    // As in `Framing::Path`, sized first; but only what the window comes
    // over, as the whole picture at the size of a small window is huge.
    let size = |output: u32, over: f32, share: f32| {
        let size = f64::from(output) * f64::from(over) / f64::from(share);
        ((size / 2.0).round() as u32 * 2).max(output)
    };
    let within = |whole: Way, least: f32, room: f32| match whole {
        Way::Moves(way) if room > 1e-5 => format!("(({way})-{least:.5})/{room:.5}"),
        _ => "0".to_owned(),
    };
    format!(
        "{part},scale={}:{}:flags=bicubic,\
         crop={width}:{height}:x='(iw-ow)*({})':y='(ih-oh)*({})':exact=1",
        size(width, over_wide, window.across),
        size(height, over_high, window.down),
        within(across, left, wide),
        within(down, top, high),
    )
}

/// How far the blur behind a whole picture reaches, as a share of the
/// frame's short side, and how much of its light is left.
const BLUR_SHARE: f64 = 0.045;
const BLUR_LIGHT: f64 = 0.7;

/// How much is read for a held frame: a few frames of any video, for one
/// whose pictures come unevenly.
const HELD_READ: Duration = Duration::from_millis(500);

/// The filters that make a framed picture of `size` a ground for words:
/// blurred at a quarter of the size, as the blur around a whole picture is,
/// far enough that no face is told from another.
fn held_blur(FrameSize { width, height }: FrameSize) -> String {
    let (small_width, small_height) = ((width / 8).max(1) * 2, (height / 8).max(1) * 2);
    let sigma = f64::from(small_width.min(small_height)) * BLUR_SHARE;
    format!(
        "scale={small_width}:{small_height}:flags=area,format=yuv420p,\
         gblur=sigma={sigma:.2}:steps=2,\
         lutyuv=y='16+(val-16)*{BLUR_LIGHT}':u='128+(val-128)*{BLUR_LIGHT}':\
         v='128+(val-128)*{BLUR_LIGHT}',scale={width}:{height}:flags=bicubic,setsar=1"
    )
}

/// The frames a clip makes of its source: the first shows the source at
/// `start`, `held` more like it come before the source moves on, and there
/// are `count` in all.
struct MadeFrames {
    start: Duration,
    held: u64,
    count: u64,
    fps: (u32, u32),
}

impl MadeFrames {
    /// The first frame that shows the source at `at` or later, from 0: the
    /// one `fps` puts a picture of that time on.
    fn at(&self, at: Duration) -> i64 {
        let frames = |time: Duration| frame_count(time, self.fps) as i64;
        let from = if at >= self.start {
            frames(at - self.start)
        } else {
            -frames(self.start - at)
        };
        from + self.held as i64
    }
}

/// One coordinate of a moving window as an expression of the frame `n`.
enum Way {
    Still(f32),
    Moves(String),
}

impl std::fmt::Display for Way {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Way::Still(place) => write!(f, "{place:.5}"),
            Way::Moves(expression) => f.write_str(expression),
        }
    }
}

/// The way of one coordinate of `points` over the `frames` made: where it
/// starts, and what each stretch adds to it by then.
fn way(points: &[PathPoint], frames: &MadeFrames, place: impl Fn(&PathPoint) -> f32) -> Way {
    let mut start = points.first().map_or(0.5, |point| f64::from(place(point)));
    let mut moves = Vec::new();
    for pair in points.windows(2) {
        let by = f64::from(place(&pair[1])) - f64::from(place(&pair[0]));
        let (from, to) = (frames.at(pair[0].at), frames.at(pair[1].at));
        if by.abs() < 1e-6 || from >= frames.count as i64 {
            continue;
        }
        if to <= 0 {
            start += by;
        } else if to == from {
            moves.push(format!("{by:.5}*gte(n,{to})"));
        } else {
            moves.push(format!("{by:.5}*clip((n{:+})/{},0,1)", -from, to - from));
        }
    }
    if moves.is_empty() {
        Way::Still(start.clamp(0.0, 1.0) as f32)
    } else {
        Way::Moves(format!("{start:.5}+{}", sum(moves)))
    }
}

/// The sum of `terms`, in brackets by the dozen and those in brackets again:
/// ffmpeg reads an expression only a hundred deep, and a plain sum goes one
/// deeper with each term.
fn sum(mut terms: Vec<String>) -> String {
    const TOGETHER: usize = 12;
    while terms.len() > TOGETHER {
        terms = terms
            .chunks(TOGETHER)
            .map(|some| format!("({})", some.join("+")))
            .collect();
    }
    terms.join("+")
}

/// The `zoompan` that takes the frames of `size` from framed pictures,
/// `each` of them from every picture that comes in, the view following a
/// motion: its zoom changes by the same ratio each frame and its place
/// moves at an even pace (as `bardo_domain::MotionView::toward` does). `on`
/// counts the frames made. `views` are the motions, one after the other:
/// the frame each starts at, and for how many.
pub(super) fn zoompan(
    views: &[(u64, &Motion, u64)],
    each: u64,
    size: FrameSize,
    fps: (u32, u32),
) -> String {
    let (numerator, denominator) = fps;
    let FrameSize { width, height } = size;
    // Each motion's own value while it plays, and nothing before and after.
    let in_turn = |value: &dyn Fn(&Motion, &str) -> String| {
        let terms = views.iter().map(|&(first, motion, frames)| {
            let span = frame_count(motion.length, fps).saturating_sub(1);
            let elapsed = frame_count(motion.elapsed, fps);
            let progress = if span == 0 {
                "0".to_owned()
            } else if first == 0 {
                format!("clip((on+{elapsed})/{span},0,1)")
            } else {
                format!("clip((on-{first}+{elapsed})/{span},0,1)")
            };
            let value = value(motion, &progress);
            if views.len() == 1 {
                value
            } else {
                let last = first + frames.max(1) - 1;
                format!("between(on,{first},{last})*({value})")
            }
        });
        sum(terms.collect())
    };
    let place =
        |from: f64, to: f64, progress: &str| format!("{from:.6}+{:.6}*{progress}", to - from);
    let zoom = in_turn(&|motion, progress| {
        let ratio = motion.to.zoom / motion.from.zoom;
        format!("{:.6}*pow({ratio:.6},{progress})", motion.from.zoom)
    });
    let across = in_turn(&|motion, progress| place(motion.from.x, motion.to.x, progress));
    let down = in_turn(&|motion, progress| place(motion.from.y, motion.to.y, progress));
    format!(
        "zoompan=z='{zoom}':x='(iw-iw/zoom)*({across})':y='(ih-ih/zoom)*({down})':d={each}:\
         s={width}x{height}:fps={numerator}/{denominator}"
    )
}

/// The `movie` source reading `path`, escaped for the filter graph.
pub(super) fn movie(path: &Path) -> String {
    let arguments = format!("filename={}", escape_option(&path_option(path)));
    format!("movie={}", escape_graph(&arguments))
}

/// Inputs and the filter graph that turns them into `[vout]`: each clip
/// trimmed, framed and set to the output rate, then joined with a cut or
/// its transition, with the captions (`overlay`: a filter such as
/// `subtitles=…`) drawn over them.
///
/// A clip with a transition on either side runs longer than its place on
/// the timeline: on into the clip after it (`after`) and from before the
/// clip before it ends (`before`). `xfade` lays the two over each other
/// there, so the cut stays where it was and the timeline as long.
fn video_graph<'a>(
    plan: &'a RenderPlan,
    size: FrameSize,
    fps: (u32, u32),
    pixel_format: &str,
    overlay: Option<&str>,
) -> (Vec<Input<'a>>, String) {
    let FrameSize { width, height } = size;
    let (numerator, denominator) = fps;
    let mut inputs = Vec::new();
    let mut chains = Vec::new();
    // The stills that move with depth, which share the work.
    let mut deep_stills = Vec::new();
    // A transition plays two clips at once, which would hold the frames
    // between them in memory: those are read apart.
    let alone = |index: usize| {
        let has = |index: usize| {
            plan.video
                .get(index)
                .is_some_and(|clip| clip.transition.is_some())
        };
        (index > 0 && has(index)) || has(index + 1)
    };
    let places: Vec<(usize, &VideoClip)> = plan.video.iter().enumerate().collect();
    let runs = read_together(&places, |(one, before), (other, clip)| {
        matches!((&before.source, &clip.source),
            (ClipSource::Piece(a), ClipSource::Piece(b)) if a == b)
            && before.finish == clip.finish
            && before.offset == clip.offset
            && !alone(*one)
            && !alone(*other)
            && reads_on(before.start, before.duration, clip.start)
    });
    // The input the clips of a run share, where it starts, and which of
    // them comes next.
    let mut shared: Option<(usize, Duration, usize)> = None;
    for (index, clip) in plan.video.iter().enumerate() {
        let into = clip.transition.filter(|_| index > 0);
        let before = into.map_or(Duration::ZERO, |t| t.before);
        let after = plan
            .video
            .get(index + 1)
            .and_then(|next| next.transition)
            .map_or(Duration::ZERO, |t| t.after);
        let slowed = clip
            .slowed
            .filter(|slowed| matches!(clip.source, ClipSource::Video(_)) && slowed.applies());
        // A source with less picture before its start than the transition
        // needs holds its first frame for the rest.
        let (start, held) = match clip.source {
            ClipSource::Video(_) | ClipSource::Piece(_) => (
                clip.start.saturating_sub(before),
                frame_count(before.saturating_sub(clip.start), fps),
            ),
            ClipSource::Held { .. } | ClipSource::Still(_) | ClipSource::Black => (clip.start, 0),
        };
        let frames = frame_count(clip.duration, fps).max(1)
            + frame_count(before, fps)
            + frame_count(after, fps);
        let made = MadeFrames {
            start,
            held,
            count: frames,
            fps,
        };
        // A moving still: its picture once (the first frame of an animated
        // one), framed larger than the output, then the view taken from it
        // frame by frame. Read by `movie` rather than as an input, so it is
        // opened when its clip plays: an input's first frame goes through
        // the graph as ffmpeg starts, and every moving still would be
        // drawn large before the first frame came out.
        // The finish (#445): the conform as the clip is read, the grade
        // once it is framed. Black has nothing to finish.
        let (conform, grade) = match clip.source {
            ClipSource::Video(_) | ClipSource::Piece(_) | ClipSource::Held { .. } => (
                finish::conform_video(clip.finish),
                finish::grade(clip.finish, width.min(height)),
            ),
            ClipSource::Still(_) => (
                finish::conform_still(clip.finish).map(str::to_owned),
                finish::grade(clip.finish, width.min(height)),
            ),
            ClipSource::Black => (None, None),
        };
        let conform = conform
            .map(|filters| format!("{filters},"))
            .unwrap_or_default();
        let grade = grade
            .map(|filters| format!("{filters},"))
            .unwrap_or_default();
        if let (ClipSource::Still(path), Some(motion)) = (&clip.source, clip.motion) {
            let large = size.times(MOTION_OVERSAMPLE);
            let framed = format!(
                "{},trim=end_frame=1,{conform}{},setsar=1,format=yuv444p",
                movie(path),
                framing_filter(
                    &clip.framing,
                    &index.to_string(),
                    large.width,
                    large.height,
                    &made
                ),
            );
            let deep = clip.depth.as_deref().map(|depth| DeepStill {
                index,
                depth,
                framing: &clip.framing,
                motion,
                frames,
                joined: into.is_some(),
            });
            // With depth, the view is taken with the other stills'.
            let viewed = match deep.filter(DeepStill::shows) {
                Some(still) => {
                    deep_stills.push(still);
                    chains.push(format!("{framed}[l{index}]"));
                    format!("[z{index}]")
                }
                None => format!(
                    "{framed},{},",
                    zoompan(&[(0, &motion, frames)], frames, size, fps)
                ),
            };
            chains.push(format!("{viewed}setsar=1,{grade}{CLIP_FORMAT}[v{index}]"));
            continue;
        }
        let input = inputs.len();
        if let ClipSource::Held { path, blurred } = &clip.source {
            inputs.push(Input {
                source: InputSource::Clocked(path),
                start: clip.offset + clip.start,
                duration: HELD_READ,
            });
            let framing = framing_filter(&clip.framing, &index.to_string(), width, height, &made);
            let veil = if *blurred {
                format!("{},", held_blur(size))
            } else {
                String::new()
            };
            // Framed and blurred once, and then repeated.
            chains.push(format!(
                "[{input}:v:0]{conform}settb=AVTB,fps={numerator}/{denominator}:start_time=0,\
                 trim=end_frame=1,{framing},setsar=1,{veil}{grade}{CLIP_FORMAT},\
                 tpad=stop=-1:stop_mode=clone,trim=end_frame={frames}[v{index}]"
            ));
            continue;
        }
        if runs[index] > 1 {
            let labels: String = (0..runs[index])
                .map(|clip| format!("[p{input}_{clip}]"))
                .collect();
            chains.push(format!(
                "[{input}:v:0]{conform}settb=AVTB,split={}{labels}",
                runs[index]
            ));
            shared = Some((input, start, 0));
        }
        let from_shared = shared.filter(|_| runs[index] != 1);
        // A slowed clip is cut in the time it plays: what is read of its
        // file is shorter by as much as it is slowed.
        let in_source = |played: Duration| slowed.map_or(played, |slowed| slowed.in_source(played));
        let read = Input {
            source: match &clip.source {
                ClipSource::Video(path) => InputSource::File(path),
                ClipSource::Piece(path) | ClipSource::Held { path, .. } => {
                    InputSource::Clocked(path)
                }
                ClipSource::Still(path) => InputSource::Still(path, fps),
                ClipSource::Black => InputSource::Black(fps),
            },
            start: match clip.source {
                ClipSource::Video(_) | ClipSource::Piece(_) | ClipSource::Held { .. } => {
                    clip.offset + in_source(start)
                }
                ClipSource::Still(_) | ClipSource::Black => in_source(start),
            },
            // A slowed clip reads a little past its end: the last frame it
            // shows is blended from the one after it, and `trim` cuts what
            // is left over.
            duration: in_source(before + clip.duration + after)
                + slowed.map_or(Duration::ZERO, |_| SLOWED_READ_AHEAD),
        };
        // What the clip's frames come from, counted from its own start.
        let read_from = match from_shared {
            None => {
                inputs.push(read);
                format!("[{input}:v:0]{conform}settb=AVTB")
            }
            Some((input, from, place)) => {
                if place == 0 {
                    inputs.push(read);
                }
                shared = Some((input, from, place + 1));
                format!(
                    "[p{input}_{place}]setpts=PTS-{}",
                    start.saturating_sub(from).as_micros()
                )
            }
        };
        let framing = framing_filter(&clip.framing, &index.to_string(), width, height, &made);
        let held = if held > 0 {
            format!("start={held}:start_mode=clone:")
        } else {
            String::new()
        };
        // A slowed clip's frames come later by as much as it is slowed,
        // and `framerate` makes the output's frames between them by
        // blending the two around each, where `fps` would repeat one and
        // the motion would stutter. `framerate` keeps its input's time
        // base where `fps` counts in frames, and a transition refuses two
        // streams that count time differently: `settb` makes it the same.
        // A piece's pictures keep their times: the one on screen when the
        // clip starts may have come before it, and `fps` starts with it.
        let timing = match slowed {
            _ if matches!(clip.source, ClipSource::Piece(_)) => {
                format!("fps={numerator}/{denominator}:start_time=0")
            }
            Some(slowed) => format!(
                "setpts=(PTS-STARTPTS)*{}/{},framerate=fps={numerator}/{denominator},\
                 settb={denominator}/{numerator}",
                slowed.played.as_millis(),
                slowed.recorded.as_millis().max(1),
            ),
            None => format!("setpts=PTS-STARTPTS,fps={numerator}/{denominator}"),
        };
        // A source that ends early holds its last frame (`tpad`), so every
        // clip is exactly as many frames long as asked and the clips after
        // it stay in time with the audio.
        chains.push(format!(
            "{read_from},{timing},\
             tpad={held}stop=-1:stop_mode=clone,trim=end_frame={frames},{framing},setsar=1,\
             {grade}{CLIP_FORMAT}[v{index}]"
        ));
    }
    chains.extend(parallax::chains(&deep_stills, size, fps));
    // Runs of clips joined by transitions, each one stream; cuts join the
    // runs.
    let mut runs: Vec<String> = Vec::new();
    let mut run_frames = 0;
    for (index, clip) in plan.video.iter().enumerate() {
        let frames = frame_count(clip.duration, fps).max(1);
        match clip.transition.filter(|_| index > 0) {
            Some(transition) => {
                let after = frame_count(transition.after, fps);
                let length = frame_count(transition.before, fps) + after;
                let joined = runs.pop().expect("a clip before the transition");
                // The clip comes in `length` before the run's end.
                chains.push(format!(
                    "{joined}[v{index}]xfade=transition={}:duration={}:offset={}[x{index}]",
                    xfade_name(transition.kind),
                    frame_seconds(length, fps),
                    frame_seconds(run_frames - length, fps),
                ));
                runs.push(format!("[x{index}]"));
                run_frames = run_frames - after + frames;
            }
            None => {
                runs.push(format!("[v{index}]"));
                run_frames = frames;
            }
        }
        // The run reaches on into the clip after when it has a transition.
        run_frames += plan
            .video
            .get(index + 1)
            .and_then(|next| next.transition)
            .map_or(0, |t| frame_count(t.after, fps));
    }
    let skip = frame_count(plan.skipped, fps);
    let skip = if skip > 0 {
        format!("trim=start_frame={skip},setpts=PTS-STARTPTS,")
    } else {
        String::new()
    };
    let overlay = overlay
        .map(|filter| format!("{filter},"))
        .unwrap_or_default();
    // A mark goes over the picture and under the text.
    let marked = match &plan.extras.mark {
        Some(mark) => {
            let top = credits::source_top(size);
            let (picture, over) = mark.chains(&movie(&mark.source), size, top);
            chains.push(picture);
            format!("null[unmarked];[unmarked][mark]{over},")
        }
        None => String::new(),
    };
    let labels = runs.concat();
    chains.push(if runs.len() == 1 {
        format!("{labels}{skip}{marked}{overlay}format={pixel_format}[vout]")
    } else {
        format!(
            "{labels}concat=n={}:v=1:a=0,{skip}{marked}{overlay}format={pixel_format}[vout]",
            runs.len()
        )
    });
    (inputs, chains.join(";"))
}

/// A clip's fades, in its own time: the fade-in on from where a plan
/// starting inside it left it, the fade-out from where it begins (or, when
/// the clip starts inside it, from the level it had reached).
fn fades(clip: &AudioClip) -> String {
    let mut filters = String::new();
    let fade_in = clip.fade_in.as_secs_f64();
    let done = clip.skipped.as_secs_f64();
    if fade_in > done {
        filters.push_str(&format!(
            ",afade=t=in:st=0:d={:.6}:silence={:.6}",
            fade_in - done,
            done / fade_in
        ));
    }
    let fade_out = clip.fade_out.as_secs_f64();
    let length = clip.duration.as_secs_f64();
    if fade_out > 0.0 {
        if fade_out <= length {
            filters.push_str(&format!(
                ",afade=t=out:st={:.6}:d={fade_out:.6}",
                length - fade_out
            ));
        } else {
            filters.push_str(&format!(
                ",afade=t=out:st=0:d={length:.6}:unity={:.6}",
                length / fade_out
            ));
        }
    }
    filters
}

/// The level envelope of `duck` over the timeline span `from`-`to` (in
/// seconds), as a `volume` expression of the timeline time `t`; `None`
/// where no dip reaches.
fn duck_expression(duck: &Duck, from: f64, to: f64) -> Option<String> {
    // Each dip adds how far down it is, from 0 to 1; dips never overlap.
    let ramp = |start: f64, end: f64| {
        if end > start {
            format!("clip((t{:+.4})/{:.4},0,1)", -start, end - start)
        } else {
            format!("gte(t,{start:.4})")
        }
    };
    let terms: Vec<String> = duck
        .dips
        .iter()
        .filter(|dip| dip.end > from && dip.start < to)
        .map(|dip| {
            format!(
                "{}-{}",
                ramp(dip.start, dip.full),
                ramp(dip.release, dip.end)
            )
        })
        .collect();
    (!terms.is_empty())
        .then(|| format!("pow(10,{:.4}*({}))", -duck.depth_db / 20.0, terms.join("+")))
}

/// The mix of every audio clip, as long as the video, labelled `[amix]`.
/// `first_input` is the index of the first audio input.
fn audio_graph(plan: &RenderPlan, first_input: usize) -> (Vec<Input<'_>>, String) {
    let total = seconds(plan.duration());
    let mut inputs = Vec::new();
    let mut chains = Vec::new();
    let clips: Vec<_> = plan.audio_clips().collect();
    let runs = read_together(&clips, |(before, ..), (clip, ..)| {
        before.source == clip.source
            && before.clocked == clip.clocked
            && reads_on(before.start, before.duration, clip.start)
    });
    for (index, (clip, gain_db, duck)) in clips.iter().enumerate() {
        let (first, count) = match runs[index] {
            0 => {
                let first = runs[..index].iter().rposition(|run| *run > 0);
                let first = first.unwrap_or_default();
                (first, runs[first])
            }
            count => (index, count),
        };
        // What is missing of the sound is put in as it is read, before
        // anything counts from its first sample.
        let clock = if clip.clocked {
            format!("aresample=async=1:min_hard_comp={SOUND_SLIP}:first_pts=0,")
        } else {
            String::new()
        };
        if first == index {
            let end = clips[first..first + count]
                .iter()
                .map(|(clip, ..)| clip.start + clip.duration)
                .max()
                .unwrap_or_default();
            inputs.push(Input {
                source: InputSource::File(&clip.source),
                start: clip.start,
                duration: end - clip.start,
            });
            if count > 1 {
                let labels: String = (0..count)
                    .map(|clip| format!("[s{first}_{clip}]"))
                    .collect();
                chains.push(format!(
                    "[{}:a:0]{clock}asetpts=PTS-STARTPTS,asplit={count}{labels}",
                    first_input + inputs.len() - 1,
                ));
            }
        }
        let read_from = if count > 1 {
            let from = (clip.start - clips[first].0.start).as_secs_f64();
            format!(
                "[s{first}_{}]atrim=start={from:.6}:duration={:.6},",
                index - first,
                clip.duration.as_secs_f64()
            )
        } else {
            format!("[{}:a:0]{clock}", first_input + inputs.len() - 1)
        };
        let delay = (clip.at.as_secs_f64() * f64::from(SAMPLE_RATE)).round() as u64;
        // After the delay the clip's time is the timeline's. It is counted
        // again there: of some files (Matroska) `adelay` gives the silence
        // it puts first no time, and a clip alone in the mix lost it. Ten
        // milliseconds a step keeps the envelope's ramps smooth.
        let ducked = duck
            .and_then(|duck| {
                let at = clip.at.as_secs_f64();
                duck_expression(duck, at, at + clip.duration.as_secs_f64())
            })
            .map(|volume| format!(",asetnsamples=n=480,volume=eval=frame:volume='{volume}'"))
            .unwrap_or_default();
        chains.push(format!(
            "{read_from}asetpts=PTS-STARTPTS,\
             aformat=sample_fmts=fltp:sample_rates={SAMPLE_RATE}:channel_layouts=stereo,\
             volume={gain_db}dB{},adelay=delays={delay}S:all=1,asetpts=N/SR/TB{ducked}[a{index}]",
            fades(clip)
        ));
    }
    let mut labels: String = (0..clips.len())
        .map(|index| format!("[a{index}]"))
        .collect();
    for (index, tone) in plan.extras.tones.iter().enumerate() {
        chains.push(format!("{}[t{index}]", tone.chain(SAMPLE_RATE)));
        labels.push_str(&format!("[t{index}]"));
    }
    let fit = format!("apad=whole_dur={total},atrim=duration={total}");
    chains.push(match clips.len() + plan.extras.tones.len() {
        0 => format!("anullsrc=r={SAMPLE_RATE}:cl=stereo,atrim=duration={total}[amix]"),
        1 => format!("{labels}{fit}[amix]"),
        count => {
            format!(
                "{labels}amix=inputs={count}:duration=longest:dropout_transition=0:normalize=0,{fit}[amix]"
            )
        }
    });
    (inputs, chains.join(";"))
}

pub(super) fn loudnorm(target: LoudnessTarget) -> String {
    format!(
        "loudnorm=I={}:TP={}:LRA={MEASURED_RANGE}",
        target.integrated, target.true_peak
    )
}

/// The rate the true-peak limiter runs at: 4× oversampling, so the peaks
/// it sees are the true peaks between samples.
const OVERSAMPLED: u32 = 192_000;

/// The second pass: one gain to the target for the whole mix (no
/// pumping), then a limiter at 4× oversampling for the peaks that gain
/// pushes over the ceiling. `loudnorm`'s own second pass switches to
/// dynamic compression when the mix's range is wide or the gain lifts its
/// peaks, which flattens the mix as edited and still let peaks over the
/// ceiling through AAC.
fn normalize_filter(target: LoudnessTarget, measured: Loudness) -> String {
    let gain = target.integrated - measured.integrated;
    let ceiling = 10_f32.powf(target.true_peak / 20.0);
    format!(
        "volume={gain:.2}dB,aresample={OVERSAMPLED},\
         alimiter=limit={ceiling:.4}:level=disabled:attack=1:release=50,aresample={SAMPLE_RATE}"
    )
}

fn push_inputs(command: &mut std::process::Command, inputs: &[Input<'_>]) {
    for input in inputs {
        let length = seconds(input.duration);
        match input.source {
            InputSource::File(path) => {
                command
                    .args(["-ss", &seconds(input.start), "-t", &length, "-i"])
                    .arg(path_arg(path));
            }
            // With no length: `-t` would count from the keyframe. The graph
            // takes the frames it needs, and the reading ends with it.
            InputSource::Clocked(path) => {
                command
                    .args(["-noaccurate_seek", "-ss", &seconds(input.start), "-i"])
                    .arg(path_arg(path));
            }
            InputSource::Still(path, (numerator, denominator)) => {
                command
                    .args(["-loop", "1", "-framerate"])
                    .arg(format!("{numerator}/{denominator}"))
                    .args(["-t", &length, "-i"])
                    .arg(path_arg(path));
            }
            InputSource::Black((numerator, denominator)) => {
                command
                    .args(["-f", "lavfi", "-t", &length, "-i"])
                    .arg(format!("color=c=black:s=64x36:r={numerator}/{denominator}"));
            }
        }
    }
}

impl Ffmpeg {
    /// Loudness of a file's audio, as a review screen shows it.
    pub fn measure_loudness(
        &self,
        path: &Path,
        monitor: &dyn Monitor,
    ) -> Result<Loudness, MediaError> {
        let total = self.probe(path)?.duration;
        let reference = REFERENCE_TARGET;
        let mut command = self.ffmpeg();
        command
            .args(["-loglevel", "info", "-i"])
            .arg(path_arg(path))
            .args([
                "-vn",
                "-af",
                &format!("{}:print_format=json", loudnorm(reference)),
            ])
            .args(["-f", "null", "-"]);
        let log = process::run(command, monitor, Span::whole(total))?;
        parse_loudness(&log)
    }

    /// Loudness of the plan's audio mix before normalization, as the render
    /// review shows it. Audio only, so it takes a fraction of a render.
    pub fn measure_mix_loudness(
        &self,
        plan: &RenderPlan,
        monitor: &dyn Monitor,
    ) -> Result<Loudness, MediaError> {
        plan.check()?;
        self.measure_mix(plan, monitor, Span::whole(plan.duration()))
    }

    /// Loudness of the plan's audio mix before normalization.
    fn measure_mix(
        &self,
        plan: &RenderPlan,
        monitor: &dyn Monitor,
        span: Span,
    ) -> Result<Loudness, MediaError> {
        let (inputs, mix) = audio_graph(plan, 0);
        let graph = Graph::of(format!(
            "{mix};[amix]{}:print_format=json[aout]",
            loudnorm(REFERENCE_TARGET)
        ))?;
        let mut command = self.ffmpeg();
        command.args(["-loglevel", "info"]);
        push_inputs(&mut command, &inputs);
        command
            .args(graph.args())
            .args(["-map", "[aout]", "-f", "null", "-"]);
        let log = process::run(command, monitor, span)?;
        parse_loudness(&log)
    }

    /// Renders `plan` to an MP4 at `destination`. With a loudness target it
    /// first measures the mix (audio only, fast), then renders with one
    /// gain. Writes next to `destination` and renames when done, so a
    /// cancelled or failed render never leaves a file that looks finished.
    pub fn render(
        &self,
        plan: &RenderPlan,
        output: &Output,
        loudness: Option<LoudnessTarget>,
        destination: &Path,
        monitor: &dyn Monitor,
    ) -> Result<(), MediaError> {
        plan.check()?;
        let total = plan.duration();
        let measured = match loudness {
            Some(target) => Some((
                target,
                self.measure_mix(plan, monitor, Span::part(total, 0.0, 0.1))?,
            )),
            None => None,
        };
        // Silence has no loudness to bring anywhere: it renders as it is.
        let normalize = measured.filter(|(_, measured)| !measured.is_silent());

        let captions = CaptionFiles::write(plan, output.size)?;
        let overlay = captions.as_ref().map(CaptionFiles::filter);
        let (mut inputs, video) =
            video_graph(plan, output.size, output.fps, "yuv420p", overlay.as_deref());
        let (audio_inputs, mix) = audio_graph(plan, inputs.len());
        inputs.extend(audio_inputs);
        let audio_out = match normalize {
            Some((target, measured)) => {
                format!("[amix]{}[aout]", normalize_filter(target, measured))
            }
            None => "[amix]anull[aout]".to_string(),
        };
        let (numerator, denominator) = output.fps;
        let keyframes = (2 * numerator).div_ceil(denominator.max(1));

        let graph = Graph::of(format!("{video};{mix};{audio_out}"))?;
        let partial = partial_path(destination);
        let mut command = self.ffmpeg();
        command.arg("-y");
        push_inputs(&mut command, &inputs);
        command
            .args(graph.args())
            .args(["-map", "[vout]", "-map", "[aout]"])
            .args(output.encoder.args(output.video_bitrate, keyframes))
            .args(["-r", &format!("{numerator}/{denominator}")])
            .args(["-c:a", "aac", "-b:a", &output.audio_bitrate.to_string()])
            .args(["-ar", &SAMPLE_RATE.to_string(), "-ac", "2"])
            .args([
                "-t",
                &seconds(total),
                "-movflags",
                "+faststart",
                "-f",
                "mp4",
            ])
            .arg(path_arg(&partial));
        let span = if measured.is_some() {
            Span::part(total, 0.1, 1.0)
        } else {
            Span::whole(total)
        };
        match process::run(command, monitor, span) {
            Ok(_) => {
                std::fs::rename(&partial, destination)?;
                Ok(())
            }
            Err(error) => {
                remove_partial(&partial);
                Err(error)
            }
        }
    }

    /// Preview frames of `plan` from `from` on, scaled to `size`: the
    /// render's own video graph, written as raw BGRA instead of encoded.
    pub fn preview(
        &self,
        plan: &RenderPlan,
        from: Duration,
        size: FrameSize,
        fps: (u32, u32),
    ) -> Result<FrameStream, MediaError> {
        let plan = plan.starting_at(from);
        plan.check()?;
        let captions = CaptionFiles::write(&plan, size)?;
        let overlay = captions.as_ref().map(CaptionFiles::filter);
        let (inputs, video) = video_graph(&plan, size, fps, "bgra", overlay.as_deref());
        let graph = Graph::of(video)?;
        let mut command = self.ffmpeg();
        push_inputs(&mut command, &inputs);
        command
            .args(graph.args())
            .args(["-map", "[vout]"])
            .args(["-f", "rawvideo", "-pix_fmt", "bgra", "pipe:1"]);
        Ok(FrameStream::spawn(command, size, fps, from)?.keeping(captions, graph))
    }

    /// The audio mix of `plan` from `from` on, as interleaved stereo f32
    /// samples at 48 kHz: what the preview plays along with its frames.
    pub fn preview_audio(
        &self,
        plan: &RenderPlan,
        from: Duration,
    ) -> Result<PcmStream, MediaError> {
        let plan = plan.starting_at(from);
        plan.check()?;
        let (inputs, mix) = audio_graph(&plan, 0);
        let graph = Graph::of(mix)?;
        let mut command = self.ffmpeg();
        push_inputs(&mut command, &inputs);
        command
            .args(graph.args())
            .args(["-map", "[amix]"])
            .args(["-f", "f32le", "-ar", &SAMPLE_RATE.to_string(), "-ac", "2"])
            .arg("pipe:1");
        Ok(process::spawn_pcm(command, 2, SAMPLE_RATE)?.keeping(graph))
    }
}

#[derive(Deserialize)]
struct LoudnormJson {
    input_i: String,
    input_tp: String,
    input_lra: String,
    input_thresh: String,
    target_offset: String,
}

/// The JSON block loudnorm prints at the end of its run.
pub(super) fn parse_loudness(log: &str) -> Result<Loudness, MediaError> {
    let start = log
        .rfind('{')
        .ok_or_else(|| MediaError::Parse("no loudnorm summary".into()))?;
    let end = log[start..]
        .find('}')
        .ok_or_else(|| MediaError::Parse("no loudnorm summary".into()))?;
    let json: LoudnormJson = serde_json::from_str(&log[start..=start + end])
        .map_err(|error| MediaError::Parse(format!("loudnorm summary: {error}")))?;
    let number = |text: &str| {
        text.trim()
            .parse::<f32>()
            .map_err(|_| MediaError::Parse(format!("loudnorm value {text:?}")))
    };
    Ok(Loudness {
        integrated: number(&json.input_i)?,
        true_peak: number(&json.input_tp)?,
        range: number(&json.input_lra)?,
        threshold: number(&json.input_thresh)?,
        target_offset: number(&json.target_offset)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(seconds: f64) -> Duration {
        Duration::from_secs_f64(seconds)
    }

    fn video(name: &str, start: f64, duration: f64) -> VideoClip {
        VideoClip {
            source: ClipSource::Video(PathBuf::from(name)),
            start: secs(start),
            duration: secs(duration),
            framing: Framing::Crop { x: 0.5, y: 0.5 },
            transition: None,
            motion: None,
            depth: None,
            slowed: None,
            offset: std::time::Duration::ZERO,
            last_frame: None,
            finish: Finish::None,
        }
    }

    fn audio(name: &str, start: f64, duration: f64, at: f64) -> AudioClip {
        AudioClip {
            source: PathBuf::from(name),
            start: secs(start),
            duration: secs(duration),
            at: secs(at),
            gain_db: 0.0,
            fade_in: Duration::ZERO,
            fade_out: Duration::ZERO,
            skipped: Duration::ZERO,
            clocked: false,
        }
    }

    fn plan() -> RenderPlan {
        RenderPlan {
            video: vec![video("a.mp4", 1.0, 2.0), video("b.mp4", 0.0, 3.0)],
            audio: vec![
                AudioTrack {
                    clips: vec![audio("voice.mp3", 0.0, 3.0, 0.5)],
                    gain_db: 0.0,
                    duck: None,
                },
                AudioTrack {
                    clips: vec![audio("music.mp3", 10.0, 5.0, 0.0)],
                    gain_db: -12.0,
                    duck: None,
                },
            ],
            captions: None,
            skipped: Duration::ZERO,
            credits: Vec::new(),
            extras: Default::default(),
        }
    }

    #[test]
    fn timeline_is_as_long_as_its_video() {
        assert_eq!(plan().duration(), secs(5.0));
    }

    #[test]
    fn starting_inside_a_clip_trims_it_and_shifts_audio() {
        let later = plan().starting_at(secs(2.5));
        assert_eq!(later.video, vec![video("b.mp4", 0.5, 2.5)]);
        assert_eq!(later.duration(), secs(2.5));
        let skipped = |mut clip: AudioClip, by: f64| {
            clip.skipped = secs(by);
            clip
        };
        assert_eq!(
            later.audio[0].clips,
            vec![skipped(audio("voice.mp3", 2.0, 1.0, 0.0), 2.0)]
        );
        assert_eq!(
            later.audio[1].clips,
            vec![skipped(audio("music.mp3", 12.5, 2.5, 0.0), 2.5)]
        );
    }

    #[test]
    fn starting_before_a_clip_keeps_it_whole_and_moves_it_earlier() {
        let mut plan = plan();
        plan.audio[0].clips = vec![audio("voice.mp3", 0.0, 1.0, 4.0)];
        let later = plan.starting_at(secs(1.0));
        assert_eq!(later.video[0], video("a.mp4", 2.0, 1.0));
        assert_eq!(
            later.audio[0].clips,
            vec![audio("voice.mp3", 0.0, 1.0, 3.0)]
        );
    }

    #[test]
    fn clips_over_before_the_start_are_dropped() {
        let later = plan().starting_at(secs(4.0));
        assert_eq!(later.video.len(), 1);
        assert!(later.audio[0].clips.is_empty());
        assert!(plan().starting_at(secs(5.0)).video.is_empty());
    }

    #[test]
    fn video_graph_crops_each_clip_then_joins_them() {
        let plan = plan();
        let (inputs, graph) =
            video_graph(&plan, FrameSize::new(1080, 1920), (30, 1), "yuv420p", None);
        assert_eq!(inputs.len(), 2);
        assert_eq!(
            (inputs[0].start, inputs[0].duration),
            (secs(1.0), secs(2.0))
        );
        assert!(graph.starts_with(
            "[0:v:0]settb=AVTB,setpts=PTS-STARTPTS,fps=30/1,tpad=stop=-1:stop_mode=clone,trim=end_frame=60,\
             crop=w='min(iw,ih*1080/1920)':h='min(ih,iw*1920/1080)':x='(iw-ow)*0.5':y='(ih-oh)*0.5',\
             scale=1080:1920:flags=bicubic,setsar=1,format=pix_fmts=yuv420p:color_ranges=tv[v0];"
        ));
        assert!(graph.ends_with("[v0][v1]concat=n=2:v=1:a=0,format=yuv420p[vout]"));
    }

    #[test]
    fn a_finished_clip_is_conformed_as_it_is_read_and_graded_once_framed() {
        let mut plan = plan();
        plan.video[0].finish = Finish::Aged;
        plan.video[1].finish = Finish::Neutral;
        let (_, graph) = video_graph(&plan, FrameSize::new(1080, 1920), (30, 1), "yuv420p", None);
        let chains: Vec<&str> = graph.split(';').collect();
        let conform = finish::conform_video(Finish::Aged).unwrap();
        let aged = finish::grade(Finish::Aged, 1080).unwrap();
        assert!(
            chains[0].starts_with(&format!("[0:v:0]{conform},settb=AVTB,")),
            "{}",
            chains[0]
        );
        assert!(
            chains[0].ends_with(&format!(
                "scale=1080:1920:flags=bicubic,setsar=1,{aged},format=pix_fmts=yuv420p:color_ranges=tv[v0]"
            )),
            "{}",
            chains[0]
        );
        // Kept as it is: conformed, not graded.
        assert!(chains[1].starts_with(&format!("[1:v:0]{conform},settb=AVTB,")));
        assert!(chains[1].ends_with("setsar=1,format=pix_fmts=yuv420p:color_ranges=tv[v1]"));
    }

    #[test]
    fn a_still_is_conformed_without_fields_and_black_is_never_finished() {
        let mut plan = plan();
        plan.video[0].source = ClipSource::Still(PathBuf::from("scene.png"));
        plan.video[0].finish = Finish::Vivid;
        plan.video[1].source = ClipSource::Black;
        plan.video[1].finish = Finish::Vivid;
        let (_, graph) = video_graph(&plan, FrameSize::new(960, 540), (30, 1), "yuv420p", None);
        let chains: Vec<&str> = graph.split(';').collect();
        let square = finish::conform_still(Finish::Vivid).unwrap();
        let vivid = finish::grade(Finish::Vivid, 540).unwrap();
        assert!(chains[0].starts_with(&format!("[0:v:0]{square},settb=AVTB,")));
        assert!(chains[0].ends_with(&format!(
            "setsar=1,{vivid},format=pix_fmts=yuv420p:color_ranges=tv[v0]"
        )));
        assert!(chains[1].starts_with("[1:v:0]settb=AVTB,"));
        assert!(chains[1].ends_with("setsar=1,format=pix_fmts=yuv420p:color_ranges=tv[v1]"));

        let mut moving = plan.clone();
        moving.video[0].motion = pan(2.0);
        let (_, graph) = video_graph(&moving, FrameSize::new(960, 540), (30, 1), "yuv420p", None);
        let chain = graph.split(';').next().unwrap();
        assert!(
            chain.contains(&format!("trim=end_frame=1,{square},crop=")),
            "{chain}"
        );
        assert!(
            chain.ends_with(&format!(
                "setsar=1,{vivid},format=pix_fmts=yuv420p:color_ranges=tv[v0]"
            )),
            "{chain}"
        );
    }

    #[test]
    fn a_plan_with_no_finish_is_written_down_as_before() {
        let plan = plan();
        let written = serde_json::to_string(&plan).unwrap();
        assert!(!written.contains("finish"), "{written}");
        let mut finished = plan.clone();
        finished.video[1].finish = Finish::Cinematic;
        let written = serde_json::to_string(&finished).unwrap();
        assert!(written.contains(r#""finish":"cinematic""#), "{written}");
        let read: RenderPlan = serde_json::from_str(&written).unwrap();
        assert_eq!(read, finished);
        // A finish of a newer Bardo reads as none.
        let newer = written.replace("cinematic", "sepia");
        let read: RenderPlan = serde_json::from_str(&newer).unwrap();
        assert_eq!(read.video[1].finish, Finish::None);
    }

    #[test]
    fn found_footage_is_read_from_its_in_point_slowed_or_not() {
        let mut plan = plan();
        plan.video[0] = VideoClip {
            offset: secs(3.0),
            ..plan.video[0].clone()
        };
        let (inputs, _) = video_graph(&plan, FrameSize::new(1080, 1920), (30, 1), "yuv420p", None);
        assert_eq!(
            (inputs[0].start, inputs[0].duration),
            (secs(4.0), secs(2.0)),
            "the in point, then where the clip starts"
        );
        plan.video[0] = VideoClip {
            offset: secs(3.0),
            slowed: Some(Slowed {
                recorded: secs(5.0),
                played: secs(6.5),
            }),
            ..video("a.mp4", 0.65, 5.85)
        };
        let (inputs, _) = video_graph(&plan, FrameSize::new(1080, 1920), (30, 1), "yuv420p", None);
        assert_eq!(
            inputs[0].start,
            secs(3.5),
            "the in point, then the start in the file's own time"
        );
    }

    #[test]
    fn a_slowed_clip_reads_less_of_its_file_and_blends_the_frames_between() {
        // A 5 second clip over a 6.5 second scene, cut from half a second
        // into what plays.
        let mut plan = plan();
        plan.video[0] = VideoClip {
            slowed: Some(Slowed {
                recorded: secs(5.0),
                played: secs(6.5),
            }),
            ..video("a.mp4", 0.65, 5.85)
        };
        let (inputs, graph) =
            video_graph(&plan, FrameSize::new(1080, 1920), (30, 1), "yuv420p", None);
        assert_eq!(
            (inputs[0].start, inputs[0].duration),
            (secs(0.5), secs(4.6)),
            "in the file's own time, and a little past its end"
        );
        assert!(
            graph.starts_with(
                "[0:v:0]settb=AVTB,setpts=(PTS-STARTPTS)*6500/5000,framerate=fps=30/1,settb=1/30,\
                 tpad=stop=-1:stop_mode=clone,trim=end_frame=176,"
            ),
            "{graph}"
        );
        // The clip after it plays as it was made.
        assert!(graph.contains("[1:v:0]settb=AVTB,setpts=PTS-STARTPTS,fps=30/1,"));
        assert_eq!(plan.duration(), secs(5.85) + plan.video[1].duration);
    }

    #[test]
    fn a_slowed_clip_plays_on_from_the_playhead_and_into_its_transitions() {
        let slowed = Slowed {
            recorded: secs(4.0),
            played: secs(5.0),
        };
        let mut plan = plan();
        plan.video[1] = VideoClip {
            slowed: Some(slowed),
            transition: transition(TransitionKind::Crossfade, 0.5, 0.5),
            ..video("b.mp4", 1.0, 3.0)
        };
        // The lead-in of the transition is half a second of what plays:
        // 0.4 of the file before 0.8.
        let (inputs, graph) = video_graph(&plan, FrameSize::new(960, 540), (30, 1), "bgra", None);
        assert_eq!(
            (inputs[1].start, inputs[1].duration),
            (secs(0.4), secs(2.9))
        );
        assert!(graph.contains(
            "[1:v:0]settb=AVTB,setpts=(PTS-STARTPTS)*5000/4000,framerate=fps=30/1,settb=1/30,"
        ));

        // A second into the clip, the file is read from 1.6 seconds on.
        let later = plan.starting_at(plan.video[0].duration + secs(1.0));
        assert_eq!(later.video[0].slowed, Some(slowed));
        let (inputs, _) = video_graph(&later, FrameSize::new(960, 540), (30, 1), "bgra", None);
        assert_eq!(
            (inputs[0].start, inputs[0].duration),
            (secs(1.6), secs(1.7))
        );
    }

    #[test]
    fn only_a_video_that_plays_longer_than_it_was_made_is_slowed() {
        let slowed = |recorded: f64, played: f64| {
            Some(Slowed {
                recorded: secs(recorded),
                played: secs(played),
            })
        };
        let graph_of = |clip: VideoClip| {
            let plan = RenderPlan {
                video: vec![clip],
                ..plan()
            };
            video_graph(&plan, FrameSize::new(960, 540), (30, 1), "bgra", None).1
        };
        for same in [slowed(5.0, 5.0), slowed(5.0, 4.0), slowed(0.0, 4.0), None] {
            let graph = graph_of(VideoClip {
                slowed: same,
                ..video("a.mp4", 0.0, 2.0)
            });
            assert!(graph.contains("setpts=PTS-STARTPTS,fps=30/1,"), "{graph}");
        }
        let still = graph_of(VideoClip {
            source: ClipSource::Still(PathBuf::from("a.png")),
            slowed: slowed(5.0, 7.0),
            ..video("a.mp4", 0.0, 2.0)
        });
        assert!(!still.contains("framerate"), "{still}");
    }

    #[test]
    fn a_plan_without_slowed_clips_is_written_as_before() {
        // A render records the fingerprint of its plan's JSON: clips that
        // are not slowed must not change it.
        let json = serde_json::to_string(&plan()).unwrap();
        assert!(!json.contains("slowed"), "{json}");
        let mut slowed = plan();
        slowed.video[0].slowed = Some(Slowed {
            recorded: secs(5.0),
            played: secs(6.0),
        });
        let json = serde_json::to_string(&slowed).unwrap();
        assert_eq!(serde_json::from_str::<RenderPlan>(&json).unwrap(), slowed);
    }

    fn transition(kind: TransitionKind, before: f64, after: f64) -> Option<Transition> {
        Some(Transition {
            kind,
            before: secs(before),
            after: secs(after),
        })
    }

    /// Three clips of 2, 3 and 2 s: a crossfade of 0.5 s into the second
    /// and a hard cut into the third.
    fn crossfaded() -> RenderPlan {
        let mut plan = plan();
        plan.video.push(video("c.mp4", 4.0, 2.0));
        plan.video[1].transition = transition(TransitionKind::Crossfade, 0.2, 0.3);
        plan
    }

    #[test]
    fn a_transition_overlaps_the_clips_around_their_cut() {
        let plan = crossfaded();
        assert_eq!(plan.duration(), secs(7.0), "the cuts stay where they were");
        let (inputs, graph) = video_graph(&plan, FrameSize::new(960, 540), (30, 1), "bgra", None);
        // The first clip plays on 0.3 s past its cut; the second starts
        // 0.2 s early, from further back in its file when it has picture
        // there, else holding its first frame.
        assert_eq!(
            (inputs[0].start, inputs[0].duration),
            (secs(1.0), secs(2.3))
        );
        assert_eq!(
            (inputs[1].start, inputs[1].duration),
            (secs(0.0), secs(3.2))
        );
        assert!(graph.contains("tpad=stop=-1:stop_mode=clone,trim=end_frame=69,"));
        assert!(
            graph.contains(
                "tpad=start=6:start_mode=clone:stop=-1:stop_mode=clone,trim=end_frame=96,"
            )
        );
        assert!(
            graph.contains("[v0][v1]xfade=transition=fade:duration=0.500000:offset=1.800000[x1]")
        );
        assert!(graph.ends_with("[x1][v2]concat=n=2:v=1:a=0,format=bgra[vout]"));
    }

    #[test]
    fn a_source_with_picture_before_its_start_plays_it_into_the_transition() {
        let mut plan = crossfaded();
        plan.video[2].start = secs(1.0);
        plan.video[2].transition = transition(TransitionKind::SlideUp, 0.5, 0.5);
        let (inputs, graph) = video_graph(&plan, FrameSize::new(960, 540), (30, 1), "bgra", None);
        assert_eq!(
            (inputs[2].start, inputs[2].duration),
            (secs(0.5), secs(2.5))
        );
        assert!(graph.contains(
            "[2:v:0]settb=AVTB,setpts=PTS-STARTPTS,fps=30/1,tpad=stop=-1:stop_mode=clone,\
             trim=end_frame=75,"
        ));
        // The third clip comes in half a second before its cut at 5 s.
        assert!(
            graph
                .contains("[x1][v2]xfade=transition=slideup:duration=1.000000:offset=4.500000[x2]")
        );
        assert!(graph.ends_with("[x2]format=bgra[vout]"));
    }

    #[test]
    fn starting_inside_a_transition_makes_it_from_its_start_and_skips_to_there() {
        let plan = crossfaded();
        // The crossfade plays 1.8-2.3 s.
        let inside = plan.starting_at(secs(2.1));
        assert_eq!(inside.skipped, secs(0.3));
        assert_eq!(inside.duration(), secs(4.9));
        assert_eq!(inside.video[0], video("a.mp4", 2.8, 0.2));
        assert_eq!(inside.video[1].transition, plan.video[1].transition);
        let (_, graph) = video_graph(&inside, FrameSize::new(960, 540), (30, 1), "bgra", None);
        assert!(
            graph.contains("[v0][v1]xfade=transition=fade:duration=0.500000:offset=0.000000[x1]")
        );
        assert!(graph.ends_with(
            "[x1][v2]concat=n=2:v=1:a=0,trim=start_frame=9,setpts=PTS-STARTPTS,format=bgra[vout]"
        ));
        // The audio and captions start at the playhead itself.
        assert_eq!(inside.audio[0].clips[0].start, secs(1.6));

        // At the transition's start it plays whole; past its end the
        // second clip starts the plan with a cut.
        let at_start = plan.starting_at(secs(1.8));
        assert_eq!(at_start.skipped, Duration::ZERO);
        assert!(at_start.video[1].transition.is_some());
        let after = plan.starting_at(secs(2.3));
        assert_eq!(after.skipped, Duration::ZERO);
        assert_eq!(after.video[0].transition, None);
        assert_eq!(after.video[0].start, secs(0.3));
    }

    #[test]
    fn plans_without_transitions_write_down_as_before() {
        // A render's fingerprint is its plan's JSON: renders made before
        // transitions stay current.
        let json = serde_json::to_value(plan()).unwrap();
        assert!(json.get("skipped").is_none());
        assert!(!json.to_string().contains("transition"));
        assert!(!json.to_string().contains("motion"));
        let written = serde_json::to_string(&crossfaded()).unwrap();
        assert!(written.contains("\"kind\":\"crossfade\""));
        let back: RenderPlan = serde_json::from_str(&written).unwrap();
        assert_eq!(back, crossfaded());
    }

    #[test]
    fn transitions_that_overlap_inside_a_clip_are_refused() {
        let mut plan = crossfaded();
        plan.video[2].transition = transition(TransitionKind::Crossfade, 2.8, 0.2);
        assert!(matches!(plan.check(), Err(MediaError::InvalidPlan(_))));
        plan.video[2].transition = transition(TransitionKind::Crossfade, 2.7, 0.2);
        assert!(plan.check().is_ok());
    }

    #[test]
    fn captions_are_drawn_over_the_joined_picture() {
        let (_, graph) = video_graph(
            &plan(),
            FrameSize::new(960, 540),
            (30, 1),
            "bgra",
            Some("subtitles=filename=c.ass"),
        );
        assert!(
            graph
                .ends_with("[v0][v1]concat=n=2:v=1:a=0,subtitles=filename=c.ass,format=bgra[vout]")
        );
        let mut single = plan();
        single.video.truncate(1);
        let (_, graph) = video_graph(
            &single,
            FrameSize::new(960, 540),
            (30, 1),
            "bgra",
            Some("subtitles=filename=c.ass"),
        );
        assert!(graph.ends_with("[v0]subtitles=filename=c.ass,format=bgra[vout]"));
    }

    #[test]
    fn starting_later_moves_the_captions_with_the_picture() {
        let mut plan = plan();
        plan.captions = Some(CaptionTrack {
            style: bardo_domain::CaptionStyle::Clean,
            highlight: bardo_domain::CaptionHighlight::Off,
            lines: vec![super::super::CaptionLine {
                text: "Hello".into(),
                under: None,
                at: secs(1.0),
                duration: secs(2.0),
                words: Vec::new(),
                middle: None,
            }],
        });
        let later = plan.starting_at(secs(2.0));
        let lines = &later.captions.unwrap().lines;
        assert_eq!((lines[0].at, lines[0].duration), (secs(0.0), secs(1.0)));
    }

    #[test]
    fn stills_loop_and_black_comes_from_a_color_source() {
        let mut plan = plan();
        plan.video[0].source = ClipSource::Still(PathBuf::from("scene.png"));
        plan.video[1].source = ClipSource::Black;
        let (inputs, graph) = video_graph(&plan, FrameSize::new(960, 540), (30, 1), "bgra", None);
        let mut command = std::process::Command::new("ffmpeg");
        push_inputs(&mut command, &inputs);
        let args: Vec<String> = command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            args,
            [
                "-loop",
                "1",
                "-framerate",
                "30/1",
                "-t",
                "2.000000",
                "-i",
                "scene.png",
                "-f",
                "lavfi",
                "-t",
                "3.000000",
                "-i",
                "color=c=black:s=64x36:r=30/1",
            ]
        );
        assert!(graph.contains("trim=end_frame=90,"));
    }

    /// A pan to the right at 1.25×, over `length` seconds of the clip.
    fn pan(length: f64) -> Option<Motion> {
        Some(Motion {
            from: View {
                zoom: 1.25,
                x: 0.0,
                y: 0.5,
            },
            to: View {
                zoom: 1.25,
                x: 1.0,
                y: 0.5,
            },
            length: secs(length),
            elapsed: Duration::ZERO,
        })
    }

    #[test]
    fn a_moving_still_is_framed_large_once_and_its_view_taken_frame_by_frame() {
        let mut plan = plan();
        plan.video[0].source = ClipSource::Still(PathBuf::from("scene.png"));
        plan.video[0].motion = pan(2.0);
        let (inputs, graph) =
            video_graph(&plan, FrameSize::new(1080, 1920), (30, 1), "yuv420p", None);
        // Read by the graph when its clip plays, not as an input: the clip
        // after it is input 0.
        assert_eq!(inputs.len(), 1);
        assert!(graph.contains("[0:v:0]settb=AVTB"), "{graph}");
        assert!(
            graph.starts_with(
                "movie=filename=scene.png,trim=end_frame=1,\
                 crop=w='min(iw,ih*2160/3840)':h='min(ih,iw*3840/2160)':\
                 x='(iw-ow)*0.5':y='(ih-oh)*0.5',scale=2160:3840:flags=bicubic,\
                 setsar=1,format=yuv444p,\
                 zoompan=z='1.250000*pow(1.000000,clip((on+0)/59,0,1))':\
                 x='(iw-iw/zoom)*(0.000000+1.000000*clip((on+0)/59,0,1))':\
                 y='(ih-ih/zoom)*(0.500000+0.000000*clip((on+0)/59,0,1))':\
                 d=60:s=1080x1920:fps=30/1,setsar=1,format=pix_fmts=yuv420p:color_ranges=tv[v0];"
            ),
            "{graph}"
        );
        // A path as the graph reads it: both levels escaped.
        assert_eq!(
            movie(Path::new(r"C:\Media\it's [a],b;c.png")),
            r"movie=filename=C\\:/Media/it\\\'s \[a\]\,b\;c.png"
        );
    }

    #[test]
    fn a_moving_still_moves_through_its_transitions_and_holds_outside_its_move() {
        let mut plan = crossfaded();
        plan.video[1].source = ClipSource::Still(PathBuf::from("scene.png"));
        // The whole time it shows: 0.2 s in, 3 s, 0.3 s out (none here).
        plan.video[1].motion = pan(3.2);
        let (_, graph) = video_graph(&plan, FrameSize::new(960, 540), (30, 1), "bgra", None);
        assert!(graph.contains("clip((on+0)/95,0,1)"), "{graph}");
        assert!(graph.contains(":d=96:s=960x540:"), "{graph}");
        // A move of one frame holds its first view.
        plan.video[1].motion = pan(0.01);
        let (_, graph) = video_graph(&plan, FrameSize::new(960, 540), (30, 1), "bgra", None);
        assert!(
            graph.contains("zoompan=z='1.250000*pow(1.000000,0)'"),
            "{graph}"
        );
    }

    #[test]
    fn video_and_black_ignore_a_motion() {
        let mut plan = plan();
        plan.video[0].motion = pan(2.0);
        plan.video[1].source = ClipSource::Black;
        plan.video[1].motion = pan(3.0);
        let (_, graph) = video_graph(&plan, FrameSize::new(960, 540), (30, 1), "bgra", None);
        assert!(!graph.contains("zoompan"), "{graph}");
    }

    #[test]
    fn a_preview_starting_inside_a_moving_still_moves_on_from_there() {
        let mut plan = crossfaded();
        plan.video[1].source = ClipSource::Still(PathBuf::from("scene.png"));
        plan.video[1].motion = pan(3.2);
        // Inside the crossfade: the clip still starts with it, unmoved.
        let inside = plan.starting_at(secs(2.1));
        assert_eq!(inside.video[1].motion, plan.video[1].motion);
        // Past it: 1 s into the clip, plus the 0.2 s lead-in it no longer
        // makes.
        let later = plan.starting_at(secs(3.0));
        assert_eq!(later.video[0].motion.unwrap().elapsed, secs(1.2));
        let (_, graph) = video_graph(&later, FrameSize::new(960, 540), (30, 1), "bgra", None);
        assert!(graph.contains("clip((on+36)/95,0,1)"), "{graph}");
        // From a playhead already moved on, further on.
        let further = later.starting_at(secs(0.5));
        assert_eq!(further.video[0].motion.unwrap().elapsed, secs(1.7));
    }

    #[test]
    fn a_motion_outside_the_picture_is_refused() {
        let mut plan = plan();
        plan.video[0].source = ClipSource::Still(PathBuf::from("scene.png"));
        plan.video[0].motion = pan(2.0);
        assert!(plan.check().is_ok());
        let mut far = plan.clone();
        far.video[0].motion.as_mut().unwrap().to.x = 1.5;
        assert!(far.check().is_err());
        let mut wide = plan.clone();
        wide.video[0].motion.as_mut().unwrap().from.zoom = 0.5;
        assert!(wide.check().is_err());
        let mut still = plan;
        still.video[0].motion.as_mut().unwrap().length = Duration::ZERO;
        assert!(still.check().is_err());
    }

    #[test]
    fn frame_counts_round_to_the_nearest_frame() {
        assert_eq!(frame_count(secs(2.0), (30, 1)), 60);
        assert_eq!(frame_count(Duration::from_nanos(33_333_333), (30, 1)), 1);
        assert_eq!(frame_count(secs(1.01), (30, 1)), 30);
        assert_eq!(frame_count(secs(1.02), (30, 1)), 31);
        assert_eq!(frame_count(secs(1.0), (30_000, 1_001)), 30);
    }

    fn point(at: f64, x: f32) -> PathPoint {
        PathPoint {
            at: secs(at),
            x,
            y: 0.5,
        }
    }

    fn graph_with(framing: Framing) -> String {
        let mut plan = plan();
        plan.video.truncate(1);
        plan.video[0].framing = framing;
        assert_eq!(
            (plan.video[0].start, plan.video[0].duration),
            (secs(1.0), secs(2.0))
        );
        video_graph(&plan, FrameSize::new(1080, 1920), (30, 1), "yuv420p", None).1
    }

    #[test]
    fn a_window_on_its_way_is_a_sum_of_moves_in_frames_of_the_clip() {
        // The clip plays the source from 1 s: a glide under way when it
        // starts, one inside it, a jump, and one after its end.
        let graph = graph_with(Framing::Path(vec![
            point(0.0, 0.1),
            point(0.5, 0.2),
            point(1.5, 0.4),
            point(2.0, 0.4),
            point(2.0, 0.9),
            point(4.0, 0.9),
            point(5.0, 0.1),
        ]));
        assert!(
            graph.contains(
                "scale=1080:1920:force_original_aspect_ratio=increase:flags=bicubic,\
                 crop=1080:1920:x='(iw-ow)*(0.20000+0.20000*clip((n+15)/30,0,1)+0.50000*gte(n,30))':\
                 y='(ih-oh)*(0.50000)':exact=1,setsar=1"
            ),
            "{graph}"
        );
    }

    #[test]
    fn a_window_that_stands_still_through_the_clip_is_a_plain_crop() {
        let still = graph_with(Framing::Crop { x: 0.25, y: 0.5 });
        for points in [
            vec![point(7.0, 0.25)],
            // It moved before the clip, and does again after it.
            vec![
                point(0.0, 0.75),
                point(0.9, 0.25),
                point(3.5, 0.25),
                point(3.5, 1.0),
            ],
        ] {
            assert_eq!(graph_with(Framing::Path(points)), still);
        }
    }

    fn window(across: f32, down: f32, way: Vec<PathPoint>) -> Window {
        Window { across, down, way }
    }

    #[test]
    fn a_closer_window_is_cut_out_before_it_is_sized() {
        let still = window(0.25, 0.8, vec![point(0.0, 0.25)]);
        let graph = graph_with(Framing::Close(still));
        assert!(
            graph.contains(
                "crop=w='iw*0.25000':h='ih*0.80000':x='(iw-ow)*0.25000':y='(ih-oh)*0.50000',\
                 scale=1080:1920:flags=bicubic"
            ),
            "{graph}"
        );
        // Moving, all it comes over is: from 0 to 0.375 of the picture.
        let moves = window(0.25, 0.8, vec![point(1.0, 0.0), point(3.0, 0.5 / 3.0)]);
        let graph = graph_with(Framing::Close(moves));
        assert!(
            graph.contains(
                "crop=w='iw*0.37500':h='ih*0.80000':x='(iw-ow)*0.00000':y='(ih-oh)*0.50000',\
                 scale=1620:1920:flags=bicubic,crop=1080:1920:x='(iw-ow)*(("
            ) && graph.contains(")-0.00000)/0.16667)':y='(ih-oh)*(0)':exact=1"),
            "{graph}"
        );
    }

    #[test]
    fn two_windows_share_the_height_and_have_labels_of_their_own() {
        let graph = graph_with(Framing::Stacked {
            top_share: 0.35,
            top: Pane::Window(window(0.2, 0.2, vec![point(0.0, 1.0)])),
            bottom: Pane::Whole,
            text_above: true,
        });
        for part in [
            "split[t0][u0];[t0]crop=",
            "scale=1080:672:flags=bicubic,setsar=1[ta0]",
            "[u0]split[b0u][f0u]",
            "[f0u]scale=1080:1248:",
            "[ta0][ua0]vstack,setsar=1",
        ] {
            assert!(graph.contains(part), "{part} in {graph}");
        }
    }

    #[test]
    fn windows_of_no_size_and_shares_of_no_height_are_refused() {
        let good = window(0.2, 0.2, vec![point(0.0, 1.0)]);
        let near = |share, x| Framing::Near {
            share,
            x,
            y: 0.5,
            blur: false,
        };
        let stacked = |top_share, top: &Window| Framing::Stacked {
            top_share,
            top: Pane::Window(top.clone()),
            bottom: Pane::Whole,
            text_above: true,
        };
        let check = |framing| {
            let mut plan = plan();
            plan.video[0].framing = framing;
            plan.check().is_ok()
        };
        assert!(check(near(0.87, 0.5)) && check(stacked(0.5, &good)));
        for bad in [
            near(0.0, 0.5),
            near(0.87, 1.5),
            stacked(1.0, &good),
            stacked(0.5, &window(0.0, 0.2, good.way.clone())),
            stacked(0.5, &window(0.2, 0.2, Vec::new())),
            Framing::Close(window(0.2, 1.2, good.way.clone())),
        ] {
            assert!(!check(bad.clone()), "{bad:?}");
        }
    }

    #[test]
    fn a_way_that_goes_nowhere_or_back_in_time_is_refused() {
        for points in [
            Vec::new(),
            vec![point(2.0, 0.5), point(1.0, 0.5)],
            vec![point(1.0, 1.5)],
        ] {
            let mut plan = plan();
            plan.video[0].framing = Framing::Path(points);
            assert!(matches!(plan.check(), Err(MediaError::InvalidPlan(_))));
        }
    }

    #[test]
    fn a_blur_has_labels_of_its_clip_and_sits_under_the_whole_picture() {
        let graph = graph_with(Framing::Blur);
        for part in [
            "trim=end_frame=60,split[b0][f0];[b0]scale=270:480:",
            "[f0]scale=1080:1920:force_original_aspect_ratio=decrease",
            "[c0][p0]overlay=(W-w)/2:(H-h)/2,setsar=1,format=pix_fmts=yuv420p:color_ranges=tv[v0]",
        ] {
            assert!(graph.contains(part), "{part} in {graph}");
        }
    }

    #[test]
    fn fit_pads_instead_of_cropping() {
        let mut plan = plan();
        plan.video.truncate(1);
        plan.video[0].framing = Framing::Fit;
        let (_, graph) = video_graph(&plan, FrameSize::new(1080, 1920), (30, 1), "bgra", None);
        assert!(graph.contains("force_original_aspect_ratio=decrease"));
        assert!(graph.contains("pad=1080:1920:(ow-iw)/2:(oh-ih)/2"));
        assert!(graph.ends_with("[v0]format=bgra[vout]"));
    }

    #[test]
    fn audio_graph_places_gains_and_mixes_to_the_video_length() {
        let plan = plan();
        let (inputs, graph) = audio_graph(&plan, 2);
        assert_eq!(inputs.len(), 2);
        assert_eq!(inputs[1].start, secs(10.0));
        assert!(graph.contains("[2:a:0]asetpts=PTS-STARTPTS,"));
        assert!(graph.contains("volume=0dB,adelay=delays=24000S:all=1,asetpts=N/SR/TB[a0]"));
        assert!(graph.contains("[3:a:0]"));
        assert!(graph.contains("volume=-12dB,adelay=delays=0S:all=1,asetpts=N/SR/TB[a1]"));
        assert!(graph.ends_with(
            "[a0][a1]amix=inputs=2:duration=longest:dropout_transition=0:normalize=0,\
             apad=whole_dur=5.000000,atrim=duration=5.000000[amix]"
        ));
    }

    #[test]
    fn a_sound_read_by_its_files_clock_is_filled_as_it_is_read() {
        let mut plan = plan();
        let before = serde_json::to_string(&plan).unwrap();
        assert!(!before.contains("clocked"));
        assert!(!audio_graph(&plan, 0).1.contains("aresample"));

        let clocked = |start, at| AudioClip {
            clocked: true,
            ..audio("film.mp4", start, 1.0, at)
        };
        plan.audio = vec![AudioTrack {
            clips: vec![clocked(10.0, 0.0), clocked(11.0, 2.0), clocked(90.0, 3.5)],
            gain_db: 0.0,
            duck: None,
        }];
        let (inputs, graph) = audio_graph(&plan, 2);
        assert_eq!(inputs.len(), 2, "what plays on is read once");
        let clock = "aresample=async=1:min_hard_comp=0.03:first_pts=0,asetpts=PTS-STARTPTS";
        assert!(
            graph.contains(&format!("[2:a:0]{clock},asplit=2")),
            "{graph}"
        );
        assert!(
            graph.contains(&format!("[3:a:0]{clock},aformat")),
            "{graph}"
        );
        assert_eq!(graph.matches("aresample").count(), 2, "{graph}");
        // The same file read otherwise is another input.
        plan.audio[0].clips[1].clocked = false;
        assert_eq!(audio_graph(&plan, 2).0.len(), 3);
        // It stays so wherever the plan starts.
        assert!(plan.starting_at(secs(0.5)).audio[0].clips[0].clocked);
    }

    #[test]
    fn clips_of_one_piece_one_after_the_other_are_read_once() {
        let piece = |start: f64, duration: f64| VideoClip {
            source: ClipSource::Piece("piece.mp4".into()),
            ..video("piece.mp4", start, duration)
        };
        let voice = |start: f64, duration: f64, at: f64| audio("piece.flac", start, duration, at);
        let mut plan = plan();
        plan.video = vec![
            piece(10.0, 2.0),
            piece(12.5, 1.0),
            piece(14.0, 3.0),
            // Too far on, and then back.
            piece(30.0, 1.0),
            piece(5.0, 1.0),
        ];
        plan.audio = vec![AudioTrack {
            clips: vec![
                voice(10.0, 2.0, 0.0),
                voice(12.5, 1.0, 2.0),
                voice(14.0, 3.0, 3.0),
                voice(30.0, 1.0, 6.0),
            ],
            gain_db: 0.0,
            duck: None,
        }];
        let (inputs, graph) = video_graph(&plan, FrameSize::new(540, 960), (30, 1), "bgra", None);
        assert_eq!(inputs.len(), 3);
        assert!(
            graph.contains("[0:v:0]settb=AVTB,split=3[p0_0][p0_1][p0_2]"),
            "{graph}"
        );
        assert!(graph.contains("[p0_1]setpts=PTS-2500000,fps=30/1:start_time=0"));
        assert!(graph.contains("[1:v:0]settb=AVTB,fps=30/1:start_time=0"));
        let (inputs, mix) = audio_graph(&plan, 3);
        assert_eq!(inputs.len(), 2);
        assert_eq!(
            (inputs[0].start, inputs[0].duration),
            (secs(10.0), secs(7.0))
        );
        assert!(
            mix.contains("[3:a:0]asetpts=PTS-STARTPTS,asplit=3[s0_0][s0_1][s0_2]"),
            "{mix}"
        );
        assert!(mix.contains("[s0_2]atrim=start=4.000000:duration=3.000000,asetpts"));
        assert!(mix.contains("[4:a:0]asetpts=PTS-STARTPTS"));
        assert!(mix.contains("[a0][a1][a2][a3]amix=inputs=4"));

        // A transition plays two at once: they are read apart.
        plan.video[1].transition = transition(TransitionKind::Crossfade, 0.2, 0.2);
        let (inputs, _) = video_graph(&plan, FrameSize::new(540, 960), (30, 1), "bgra", None);
        assert_eq!(inputs.len(), 5);
    }

    #[test]
    fn a_held_frame_is_framed_once_and_stays_wherever_the_plan_starts() {
        let mut plan = plan();
        plan.video = vec![
            VideoClip {
                source: ClipSource::Held {
                    path: "piece.mp4".into(),
                    blurred: true,
                },
                ..video("piece.mp4", 12.0, 4.0)
            },
            VideoClip {
                source: ClipSource::Piece("piece.mp4".into()),
                transition: transition(TransitionKind::Crossfade, 0.2, 0.2),
                ..video("piece.mp4", 12.0, 2.0)
            },
        ];
        let size = FrameSize::new(540, 960);
        let (inputs, graph) = video_graph(&plan, size, (30, 1), "bgra", None);
        assert_eq!(
            (inputs[0].start, inputs[0].duration),
            (secs(12.0), HELD_READ)
        );
        let held = graph.split(';').next().unwrap();
        let place = |part: &str| held.find(part).unwrap_or_else(|| panic!("{part}: {held}"));
        assert!(place("trim=end_frame=1,crop=") < place("gblur="));
        // It plays on under the transition out of it.
        assert!(held.ends_with("tpad=stop=-1:stop_mode=clone,trim=end_frame=126[v0]"));
        let later = plan.starting_at(secs(3.0));
        assert_eq!(later.video[0].start, secs(12.0));
        assert_eq!(later.video[0].duration, secs(1.0));
    }

    #[test]
    fn a_preview_from_past_a_clips_end_starts_at_its_last_frame() {
        let mut plan = plan();
        plan.video = vec![
            VideoClip {
                last_frame: Some(secs(4.9)),
                ..video("stretched.mp4", 1.0, 7.0)
            },
            video("next.mp4", 0.0, 2.0),
        ];
        let inside = plan.starting_at(secs(2.0));
        assert_eq!(inside.video[0].start, secs(3.0));
        // Past it there is nothing to read, and the next clip would show.
        let past = plan.starting_at(secs(6.0));
        assert_eq!(past.video[0].start, secs(4.9));
        assert_eq!(past.video[0].duration, secs(1.0));
    }

    #[test]
    fn a_mark_goes_under_the_text_and_a_tone_into_the_mix() {
        let mut plan = plan();
        plan.extras = Extras {
            mark: Some(crate::ffmpeg::Mark {
                source: "mark.png".into(),
                until: secs(3.0),
            }),
            tones: vec![crate::ffmpeg::Tone {
                at: secs(1.0),
                duration: secs(0.5),
                gain_db: 0.0,
            }],
            ..Extras::default()
        };
        let (_, graph) = video_graph(
            &plan,
            FrameSize::new(1080, 1920),
            (30, 1),
            "yuv420p",
            Some("subtitles=x"),
        );
        assert!(
            graph.contains("movie=filename=mark.png,format=rgba,scale=130:130"),
            "{graph}"
        );
        let over = graph
            .find("[unmarked][mark]overlay=x=W-w-65:y=278")
            .unwrap();
        assert!(over < graph.find("subtitles=x").unwrap());
        let (inputs, mix) = audio_graph(&plan, 0);
        assert!(
            mix.contains(&format!("[t0]amix=inputs={}", inputs.len() + 1)),
            "{mix}"
        );
        // Alone, it is the whole mix.
        plan.audio.clear();
        let (_, mix) = audio_graph(&plan, 0);
        assert!(mix.contains(";[t0]apad"), "{mix}");
    }

    #[test]
    fn no_audio_is_silence_as_long_as_the_video() {
        let mut plan = plan();
        plan.audio.clear();
        let (inputs, graph) = audio_graph(&plan, 2);
        assert!(inputs.is_empty());
        assert_eq!(
            graph,
            "anullsrc=r=48000:cl=stereo,atrim=duration=5.000000[amix]"
        );
    }

    #[test]
    fn plans_without_video_or_with_bad_crops_are_refused() {
        let mut empty = plan();
        empty.video.clear();
        assert!(matches!(empty.check(), Err(MediaError::InvalidPlan(_))));
        let mut bad = plan();
        bad.video[0].framing = Framing::Crop { x: 1.5, y: 0.5 };
        assert!(matches!(bad.check(), Err(MediaError::InvalidPlan(_))));
        assert!(plan().check().is_ok());
    }

    #[test]
    fn reads_the_loudnorm_summary() {
        let log = r#"[Parsed_loudnorm_0 @ 0x1]
{
	"input_i" : "-23.54",
	"input_tp" : "-7.12",
	"input_lra" : "1.20",
	"input_thresh" : "-33.80",
	"output_i" : "-14.10",
	"output_tp" : "-1.00",
	"output_lra" : "1.10",
	"output_thresh" : "-24.30",
	"normalization_type" : "dynamic",
	"target_offset" : "0.10"
}
"#;
        let loudness = parse_loudness(log).unwrap();
        assert_eq!(loudness.integrated, -23.54);
        assert_eq!(loudness.true_peak, -7.12);
        assert_eq!(loudness.threshold, -33.8);
        assert_eq!(loudness.target_offset, 0.1);
        assert!(parse_loudness("no summary").is_err());
    }

    #[test]
    fn second_pass_applies_one_gain_and_limits_true_peaks() {
        let target = LoudnessTarget {
            integrated: -14.0,
            true_peak: -1.5,
        };
        let measured = Loudness {
            integrated: -23.5,
            true_peak: -7.1,
            range: 1.2,
            threshold: -33.8,
            target_offset: 0.1,
        };
        assert_eq!(
            normalize_filter(target, measured),
            "volume=9.50dB,aresample=192000,\
             alimiter=limit=0.8414:level=disabled:attack=1:release=50,aresample=48000"
        );
    }

    fn dip(start: f64, full: f64, release: f64, end: f64) -> Dip {
        Dip {
            start,
            full,
            release,
            end,
        }
    }

    #[test]
    fn clips_fade_in_and_out_over_their_length() {
        let mut clip = audio("voice.mp3", 0.0, 3.0, 0.5);
        assert_eq!(fades(&clip), "");
        clip.fade_in = secs(0.5);
        clip.fade_out = secs(1.0);
        assert_eq!(
            fades(&clip),
            ",afade=t=in:st=0:d=0.500000:silence=0.000000\
             ,afade=t=out:st=2.000000:d=1.000000"
        );
    }

    #[test]
    fn a_plan_starting_inside_a_fade_plays_it_on_from_its_level() {
        let mut plan = plan();
        let clip = &mut plan.audio[0].clips[0];
        clip.fade_in = secs(1.0);
        clip.fade_out = secs(2.0);
        // The voice plays 0.5-3.5 s; from 0.75 s a quarter of its fade-in
        // is behind it.
        let later = plan.starting_at(secs(0.75));
        assert_eq!(
            fades(&later.audio[0].clips[0]),
            ",afade=t=in:st=0:d=0.750000:silence=0.250000\
             ,afade=t=out:st=0.750000:d=2.000000"
        );
        // From 2 s it starts three quarters into its fade-out.
        let later = plan.starting_at(secs(3.0));
        assert_eq!(
            fades(&later.audio[0].clips[0]),
            ",afade=t=out:st=0:d=0.500000:unity=0.250000"
        );
    }

    #[test]
    fn a_ducked_track_follows_its_envelope_on_the_timeline() {
        let mut plan = plan();
        plan.audio[1].duck = Some(Duck {
            depth_db: 12.0,
            dips: vec![dip(0.35, 0.5, 3.5, 4.0), dip(8.0, 8.0, 9.0, 9.5)],
        });
        let (_, graph) = audio_graph(&plan, 0);
        assert!(graph.contains(
            "adelay=delays=0S:all=1,asetpts=N/SR/TB,asetnsamples=n=480,volume=eval=frame:\
             volume='pow(10,-0.6000*(clip((t-0.3500)/0.1500,0,1)-clip((t-3.5000)/0.5000,0,1)))'[a1]"
        ));
        assert!(
            !graph.contains("t-8.0000"),
            "a dip past the clip is left out"
        );
        assert!(
            graph.contains("volume=0dB,adelay=delays=24000S:all=1,asetpts=N/SR/TB[a0]"),
            "the voice is not ducked"
        );

        // From 3.75 s the dip is half way back up and began before zero.
        let later = plan.starting_at(secs(3.75));
        let duck = later.audio[1].duck.as_ref().unwrap();
        assert_eq!(
            duck_expression(duck, 0.0, 1.25).unwrap(),
            "pow(10,-0.6000*(clip((t+3.4000)/0.1500,0,1)-clip((t+0.2500)/0.5000,0,1)))"
        );
        let dropped = plan.starting_at(secs(4.5));
        assert_eq!(dropped.audio[1].duck.as_ref().unwrap().dips.len(), 1);
    }

    #[test]
    fn a_dip_without_a_ramp_steps() {
        let duck = Duck {
            depth_db: 6.0,
            dips: vec![dip(0.0, 0.0, 1.0, 1.5)],
        };
        assert_eq!(
            duck_expression(&duck, 0.0, 2.0).unwrap(),
            "pow(10,-0.3000*(gte(t,0.0000)-clip((t-1.0000)/0.5000,0,1)))"
        );
        assert_eq!(duck_expression(&duck, 1.5, 3.0), None);
    }
}
