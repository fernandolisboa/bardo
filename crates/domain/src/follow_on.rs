//! Follow-on clips (#446, docs/spec/dossier.md *Follow-on clips*,
//! ADR-0056 point 8): a drawn scene's clip made from the last frame the
//! viewer sees of the scene before it, instead of from the scene's own
//! image, so consecutive shots flow; with a model that ends on a frame it
//! can also end on the scene's image.
//!
//! A follow-on clip records the frame it started from. What the cut shows
//! of a scene is worked out in order from the first scene, so a follow-on
//! whose scene before now ends on another frame (its clip, footage, in
//! point or length changed) is stale and the cut shows the scene's still
//! instead, as for a clip of an image the scene no longer uses; the
//! follow-ons after it are stale with it, since the scene before them now
//! ends on that still.

use std::time::Duration;

use crate::bridge::frame_source;
use crate::{
    ExcerptSound, FrameSource, Framing, Picture, Scene, ScenePlan, VideoItem, VideoSource,
    frame_time, nearest_frame,
};

/// What a follow-on clip's prompt says before the scene's motion prompt:
/// it goes on from the first frame, which is where the scene before ends.
pub const FOLLOW_ON_PROMPT: &str = "Continue this shot from the first frame, which is the last \
moment of the shot before, with no cut, fade or flash, then move into this scene:";

/// What a follow-on clip that ends on the scene's image adds after the
/// motion prompt.
pub const FOLLOW_ON_END: &str = "End exactly on the last frame given.";

/// What an extension's prompt says before the scene's motion prompt
/// (#494): the video handed over is the end of the scene before.
pub const EXTEND_PROMPT: &str = "Continue this video from its last moment as the same single \
continuous shot, keeping its motion, with no scene cut, fade or flash, moving into this scene:";

/// The prompt of a clip that extends the clip before, moved by `motion`.
pub fn extend_prompt(motion: &str) -> String {
    format!("{EXTEND_PROMPT} {}", motion.trim())
}

/// The end of the clip before, as the viewer sees it: what an extension
/// goes on from (#494). Times are the file's own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipTail {
    pub file: String,
    pub from: Duration,
    pub to: Duration,
}

impl ClipTail {
    pub fn length(&self) -> Duration {
        self.to.saturating_sub(self.from)
    }
}

/// Where the new seconds start in a video a provider returned for an
/// extension by `new` of a video `before` long (#494): after that video
/// when the whole came back, at its beginning when only the new part did.
/// `None` when it holds nothing new: it is as long as what was sent, give
/// or take, or nearer to that than to either.
///
/// A length alone cannot tell the new part from what was sent when both
/// are as long. It is then taken for new, because it is paid for and the
/// user looks at it before using it.
pub fn new_seconds_from(returned: Duration, before: Duration, new: Duration) -> Option<Duration> {
    let (whole, alone, nothing) = (
        returned.abs_diff(before + new),
        returned.abs_diff(new),
        returned.abs_diff(before),
    );
    // What was sent, cut on whole frames, is a frame or two off a second.
    let same_length = before.abs_diff(new) < Duration::from_millis(250);
    if alone < whole && (alone < nothing || same_length) {
        return Some(Duration::ZERO);
    }
    (whole < nothing).then_some(before)
}

/// The prompt of a follow-on clip moved by `motion`.
pub fn follow_on_prompt(motion: &str, ends_on_image: bool) -> String {
    let motion = motion.trim();
    match ends_on_image {
        true => format!("{FOLLOW_ON_PROMPT} {motion} {FOLLOW_ON_END}"),
        false => format!("{FOLLOW_ON_PROMPT} {motion}"),
    }
}

/// The last frame `source` shows over a stretch of `length` that starts
/// at its beginning: a clip's frame as a bridge reads it (in the file's
/// own time, after an in point, slowed or held), a still whole. `None`
/// when it shows nothing, or the stretch is shorter than a frame.
pub fn last_frame(source: &VideoSource, length: Duration) -> Option<FrameSource> {
    let frames = nearest_frame(length);
    if frames == 0 {
        return None;
    }
    let item = VideoItem {
        picture: Picture::Scene(0),
        source: source.clone(),
        start: Duration::ZERO,
        at: Duration::ZERO,
        duration: frame_time(frames),
        framing: Framing::default(),
        transition: None,
        motion: None,
        kept_as_is: false,
        excerpt: None,
        sound: ExcerptSound::default(),
    };
    frame_source(&item, frame_time(frames - 1)).ok()
}

/// What `scene` shows when its clip is not used: its still image.
fn still_of(scene: &Scene) -> VideoSource {
    scene.image().map_or(VideoSource::Missing, |image| {
        VideoSource::Still(image.file.clone())
    })
}

impl ScenePlan {
    /// What the cut shows for every scene, in order: what each shows on
    /// its own (`VideoSource::of`), except that a follow-on clip whose
    /// scene before no longer ends on the frame it started from gives way
    /// to the scene's still.
    pub fn shown_sources(&self) -> Vec<VideoSource> {
        self.shown_until(self.scenes().len())
    }

    /// `shown_sources` for the first `count` scenes: only the scenes up
    /// to one decide what it shows.
    fn shown_until(&self, count: usize) -> Vec<VideoSource> {
        let scenes = &self.scenes()[..count.min(self.scenes().len())];
        let mut shown: Vec<VideoSource> = Vec::with_capacity(scenes.len());
        for (index, scene) in scenes.iter().enumerate() {
            let source = VideoSource::of(scene);
            let follows = scene.clip().and_then(|clip| {
                let played =
                    matches!(&source, VideoSource::Clip { file, .. } if *file == clip.file);
                clip.follows.as_ref().filter(|_| played)
            });
            let source = match follows {
                Some(start) => {
                    let before = index
                        .checked_sub(1)
                        .and_then(|before| self.end_frame(before, &shown[before]));
                    if before.as_ref() == Some(start) {
                        source
                    } else {
                        still_of(scene)
                    }
                }
                None => source,
            };
            shown.push(source);
        }
        shown
    }

    /// What the cut shows for scene `index` (`shown_sources`).
    pub fn shown(&self, index: usize) -> VideoSource {
        match index < self.scenes().len() {
            true => self
                .shown_until(index + 1)
                .pop()
                .unwrap_or(VideoSource::Missing),
            false => VideoSource::Missing,
        }
    }

    /// How long scene `index` lasts in the rough cut: from its first
    /// frame (the cut's first for the first scene) to the next scene's,
    /// both rounded to frames as `Timeline::rough_cut` places them.
    fn cut_length(&self, index: usize) -> Duration {
        let scenes = self.scenes();
        match scenes.get(index + 1) {
            Some(next) => {
                let start = match index {
                    0 => 0,
                    _ => nearest_frame(scenes[index].start),
                };
                frame_time(nearest_frame(next.start).saturating_sub(start))
            }
            None => scenes[index].duration(),
        }
    }

    /// The last frame the cut shows of scene `index` when it shows
    /// `shown`. `None` for a picture Bardo composed, a composed or a
    /// custom scene, which never go to a model (ADR-0040, ADR-0057,
    /// ADR-0066), and for a scene too
    /// short to show a frame.
    fn end_frame(&self, index: usize, shown: &VideoSource) -> Option<FrameSource> {
        let scene = &self.scenes()[index];
        let drawn_here =
            scene.shows_composed_shot() || scene.is_composed_scene() || scene.is_custom_scene();
        match drawn_here {
            true => None,
            false => last_frame(shown, self.cut_length(index)),
        }
    }

    /// The frame a follow-on of scene `index` starts from, given what the
    /// cut shows of every scene before it.
    fn start_of(&self, index: usize, shown: &[VideoSource]) -> Option<FrameSource> {
        self.end_frame(index.checked_sub(1)?, &self.source_before(index, shown)?)
    }

    /// What the scene before `index` shows for a follow-on of it: its clip
    /// waiting for review first, else what the cut shows.
    fn source_before(&self, index: usize, shown: &[VideoSource]) -> Option<VideoSource> {
        let before = index.checked_sub(1)?;
        let scene = self.scenes().get(before)?;
        // A clip waiting for review counts once it would play: drawn from
        // the image the scene still has.
        let pending = scene.pending_clip().filter(|clip| {
            !scene.is_undrawn()
                && scene
                    .image()
                    .is_some_and(|image| image.generation.id == clip.source_image)
        });
        match pending {
            Some(clip) => {
                let played = clip.played_over(scene.duration());
                Some(VideoSource::Clip {
                    file: clip.file.clone(),
                    length: played,
                    stretched_from: (played > clip.recorded()).then(|| clip.recorded()),
                    from: Duration::ZERO,
                })
            }
            None => shown.get(before).cloned(),
        }
    }

    /// Whether scene `index`'s clip is a follow-on the cut does not play,
    /// given what the cut shows of every scene before it.
    fn stale_of(&self, index: usize, shown: &[VideoSource]) -> bool {
        let Some(start) = self
            .scenes()
            .get(index)
            .and_then(|scene| scene.clip())
            .and_then(|clip| clip.follows.as_ref())
        else {
            return false;
        };
        let before = index
            .checked_sub(1)
            .and_then(|before| self.end_frame(before, shown.get(before)?));
        before.as_ref() != Some(start)
    }

    /// The frame a follow-on clip of scene `index` starts from: the last
    /// frame of the scene before as it will be once its newest clip is in
    /// use (a clip waiting for review first, so a chain made in one run
    /// flows), else as the cut shows it. `None` for the first scene, after
    /// a composed picture, or a scene before with nothing to show.
    pub fn follow_on_from(&self, index: usize) -> Option<FrameSource> {
        self.start_of(index, &self.shown_until(index))
    }

    /// The end of the scene before that an extension of it goes on from
    /// (#494): at most `context` of its video, up to and with the frame
    /// `follow_on_from` gives, and nothing from before the scene's in
    /// point. `None` when a follow-on of `index` starts from no video.
    pub fn follow_on_tail(&self, index: usize, context: Duration) -> Option<ClipTail> {
        let source = self.source_before(index, &self.shown_until(index))?;
        let VideoSource::Clip { from: start, .. } = &source else {
            return None;
        };
        let FrameSource::Video { file, at } = self.end_frame(index.checked_sub(1)?, &source)?
        else {
            return None;
        };
        let to = frame_time(nearest_frame(at) + 1);
        Some(ClipTail {
            file,
            from: to.saturating_sub(context).max(*start),
            to,
        })
    }

    /// How long the cut shows the scene before `index`: the most of its
    /// clip an extension into `index` goes on from (#494), whatever clip
    /// it has by then. Zero for the first scene.
    pub fn length_before(&self, index: usize) -> Duration {
        index
            .checked_sub(1)
            .filter(|before| *before < self.scenes().len())
            .map_or(Duration::ZERO, |before| self.cut_length(before))
    }

    /// Whether scene `index`'s clip is a follow-on that the cut no longer
    /// plays: the scene before ends on another frame than it started
    /// from, or is itself stale (`shown_sources`).
    pub fn is_follow_on_stale(&self, index: usize) -> bool {
        self.stale_of(index, &self.shown_until(index))
    }

    /// For every scene, in one pass: the frame a follow-on of it would
    /// start from (`follow_on_from`) and whether its clip is a stale
    /// follow-on (`is_follow_on_stale`).
    pub fn follow_ons(&self) -> Vec<(Option<FrameSource>, bool)> {
        let shown = self.shown_sources();
        (0..self.scenes().len())
            .map(|index| (self.start_of(index, &shown), self.stale_of(index, &shown)))
            .collect()
    }

    /// Whether Bardo suggests *Start from the previous scene* for scene
    /// `index` (#446): the planner said it continues the scene before, in
    /// the same recurring place with at least one person of the cast (not
    /// a recurring object) in common,
    /// both are drawn, and it is not on yet. A mark only: it never turns
    /// itself on.
    pub fn suggests_follow_on(&self, index: usize) -> bool {
        let scenes = self.scenes();
        let (Some(scene), Some(before)) = (
            scenes.get(index),
            index.checked_sub(1).and_then(|before| scenes.get(before)),
        ) else {
            return false;
        };
        scene.continues()
            && !scene.follows_on()
            && !scene.is_undrawn()
            && !before.is_undrawn()
            && scene.place().is_some()
            && scene.place() == before.place()
            && scene
                .cast()
                .iter()
                .any(|member| before.cast().contains(member))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_still_ends_on_itself_and_a_clip_on_its_last_frame_shown() {
        let still = VideoSource::Still("a.png".into());
        assert_eq!(
            last_frame(&still, Duration::from_secs(3)),
            Some(FrameSource::Still {
                file: "a.png".into()
            })
        );
        // A clip as long as its scene: its last frame.
        let clip = VideoSource::Clip {
            file: "c.mp4".into(),
            length: Duration::from_secs(5),
            stretched_from: None,
            from: Duration::ZERO,
        };
        assert_eq!(
            last_frame(&clip, Duration::from_secs(5)),
            Some(FrameSource::Video {
                file: "c.mp4".into(),
                at: frame_time(149),
            })
        );
        // Longer than its scene: cut where the scene ends.
        assert_eq!(
            last_frame(&clip, Duration::from_secs(2)),
            Some(FrameSource::Video {
                file: "c.mp4".into(),
                at: frame_time(59),
            })
        );
        // Shorter: its last frame, held.
        assert_eq!(
            last_frame(&clip, Duration::from_secs(8)),
            Some(FrameSource::Video {
                file: "c.mp4".into(),
                at: frame_time(149),
            })
        );
        assert_eq!(
            last_frame(&VideoSource::Missing, Duration::from_secs(1)),
            None
        );
        assert_eq!(last_frame(&still, Duration::ZERO), None);
    }

    #[test]
    fn found_footage_ends_after_its_in_point_and_slowed_footage_in_file_time() {
        let footage = VideoSource::Clip {
            file: "f.mp4".into(),
            length: Duration::from_secs(4),
            stretched_from: Some(Duration::from_secs(2)),
            from: Duration::from_secs(10),
        };
        // Played over 4 s from a 2 s stretch at 10 s: the frame just
        // before 12 s of the file.
        let Some(FrameSource::Video { at, .. }) = last_frame(&footage, Duration::from_secs(4))
        else {
            panic!("a frame of the footage");
        };
        assert!(at > Duration::from_millis(11_900) && at < Duration::from_secs(12));
    }

    #[test]
    fn the_new_seconds_are_found_whether_the_whole_or_only_they_came_back() {
        let s = Duration::from_secs;
        // The whole: 8 s sent, 6 new.
        assert_eq!(new_seconds_from(s(14), s(8), s(6)), Some(s(8)));
        // A container a little over or under.
        assert_eq!(
            new_seconds_from(Duration::from_millis(13_900), s(8), s(6)),
            Some(s(8))
        );
        // Only the new part.
        assert_eq!(new_seconds_from(s(6), s(8), s(6)), Some(Duration::ZERO));
        // Only what was sent, or little more.
        for (returned, before, new) in [(10, 10, 3), (8, 8, 6), (10, 10, 8), (6, 6, 5), (9, 8, 6)] {
            assert_eq!(
                new_seconds_from(s(returned), s(before), s(new)),
                None,
                "{returned} of {before} and {new}"
            );
        }
        assert_eq!(
            new_seconds_from(Duration::from_millis(10_500), s(8), s(6)),
            None
        );
        // As much was sent as is new, give or take a frame.
        assert_eq!(
            new_seconds_from(s(5), Duration::from_millis(5_042), s(5)),
            Some(Duration::ZERO)
        );
        assert_eq!(new_seconds_from(s(20), s(10), s(10)), Some(s(10)));
        assert_eq!(new_seconds_from(s(10), s(10), s(10)), Some(Duration::ZERO));
    }

    #[test]
    fn an_extension_bills_at_most_what_is_handed_over() {
        let extending = crate::ClipExtending {
            models: Vec::new(),
            durations: crate::ClipDurations::Range { min: 3, max: 10 },
            context: Duration::from_secs(10),
        };
        let seconds = |millis| extending.context_seconds(Duration::from_millis(millis));
        assert_eq!(seconds(5_000), 5);
        assert_eq!(seconds(5_033), 5, "a frame over");
        assert_eq!(seconds(5_300), 6);
        assert_eq!(seconds(25_000), 10);
        assert_eq!(seconds(0), 0);
    }

    #[test]
    fn the_prompt_goes_on_from_the_first_frame_and_may_end_on_the_last() {
        let prompt = follow_on_prompt(" Slow push in ", false);
        assert!(prompt.starts_with(FOLLOW_ON_PROMPT));
        assert!(prompt.ends_with("Slow push in"));
        assert!(follow_on_prompt("Drift", true).ends_with(FOLLOW_ON_END));
        assert_eq!(extend_prompt(" Drift "), format!("{EXTEND_PROMPT} Drift"));
    }
}
