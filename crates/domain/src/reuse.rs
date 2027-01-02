//! How much of a cut is someone else's material, and when a video of real
//! facts shows realistic synthetic pictures (#444, docs/spec/dossier.md
//! *Originality and disclosure*, ADR-0056 points 10 and 11).
//!
//! - The **reuse share** is the share of a cut's picture time shown from
//!   found media, derived clips and declared imports other than *my own*.
//!   Above the **reuse threshold** (40% unless the user changes it,
//!   Bardo's rule of thumb, not a network's number) Bardo shows a notice.
//!   It never blocks.
//! - In a video whose dossier uses *Real facts*, a drawn reconstruction,
//!   any drawn scene in a photographic look, or a derived clip on the cut
//!   turns the synthetic-content disclosure on, with the reason.

use std::collections::HashSet;
use std::time::Duration;

use crate::{
    AssetSource, Make, MediaAsset, MediaRights, Picture, ScenePlan, ThreeDShown, Timeline,
    VideoSource,
};

/// The reuse share above which Bardo shows its notice, in percent: within
/// [`ReuseThreshold::MIN`] and [`ReuseThreshold::MAX`], on a step of
/// [`ReuseThreshold::STEP`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ReuseThreshold(u8);

impl ReuseThreshold {
    pub const MIN: u8 = 10;
    pub const MAX: u8 = 90;
    pub const STEP: u8 = 5;
    /// Bardo's rule of thumb.
    pub const DEFAULT: ReuseThreshold = ReuseThreshold(40);

    /// The threshold nearest `percent`: within the range and on a step, so
    /// what is stored is always one the form can show.
    pub fn new(percent: i64) -> ReuseThreshold {
        let step = i64::from(Self::STEP);
        let clamped = percent.clamp(Self::MIN.into(), Self::MAX.into());
        let nearest = (clamped + step / 2) / step * step;
        ReuseThreshold(nearest.clamp(Self::MIN.into(), Self::MAX.into()) as u8)
    }

    pub fn percent(self) -> u8 {
        self.0
    }

    /// The thresholds a form offers, lowest first.
    pub fn choices() -> impl Iterator<Item = ReuseThreshold> {
        (Self::MIN..=Self::MAX)
            .step_by(Self::STEP.into())
            .map(ReuseThreshold)
    }
}

impl Default for ReuseThreshold {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// The files of a project whose picture time counts as reused: found
/// assets, declared imports other than *my own*, and derived clips.
pub fn reused_files(assets: &[MediaAsset], rights: &MediaRights) -> HashSet<String> {
    let mut files: HashSet<String> = assets
        .iter()
        .filter(|asset| {
            asset.source == AssetSource::Found
                || rights.declarations.iter().any(|declaration| {
                    declaration.asset == asset.id && !declaration.basis.is_my_own()
                })
        })
        .map(|asset| asset.file.clone())
        .collect();
    files.extend(rights.derived.iter().map(|link| link.file.clone()));
    files
}

/// The clips among `shown` that show a 3D model that is not the user's own
/// (#735): reused too.
pub fn reused_models(shown: &[ThreeDShown]) -> impl Iterator<Item = String> {
    shown
        .iter()
        .filter(|shown| shown.model.is_some())
        .map(|shown| shown.file.clone())
}

/// How much of a cut's picture time shows reused material.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ReuseShare {
    pub reused: Duration,
    /// The whole picture time: every item of the video track.
    pub total: Duration,
}

impl ReuseShare {
    /// The share of `timeline` whose picture is one of `reused`.
    pub fn of(timeline: &Timeline, reused: &HashSet<String>) -> ReuseShare {
        let mut share = ReuseShare::default();
        for item in timeline.video() {
            share.total += item.duration;
            if item.source.file().is_some_and(|file| reused.contains(file)) {
                share.reused += item.duration;
            }
        }
        share
    }

    /// Nothing reused: the share is not shown.
    pub fn is_empty(&self) -> bool {
        self.reused.is_zero() || self.total.is_zero()
    }

    /// The share in whole percent, rounded.
    pub fn percent(&self) -> u8 {
        if self.total.is_zero() {
            return 0;
        }
        let share =
            (self.reused.as_nanos() * 100 + self.total.as_nanos() / 2) / self.total.as_nanos();
        share.min(100) as u8
    }

    /// Whether the share, as [`ReuseShare::percent`] shows it, is above
    /// `threshold`: a notice never says 40% is above 40%.
    pub fn over(&self, threshold: ReuseThreshold) -> bool {
        self.percent() > threshold.percent()
    }
}

/// Why the synthetic-content disclosure starts on for a video whose
/// dossier uses *Real facts*, or whose people were given another voice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SyntheticReason {
    /// The cut shows a drawn scene marked as a reconstruction.
    Reconstruction,
    /// The cut shows a drawn scene and the video's look is photographic.
    PhotographicLook,
    /// The cut shows a clip a video model made from a found frame.
    DerivedClip,
    /// The people of a highlight speak in a voice that is not theirs
    /// (#714).
    ChangedVoice,
    /// They are dubbed into another language (#718).
    Dub,
    /// A narrator speaks around a highlight in a voice that could be taken
    /// for a person's (#715).
    NarratedPart,
    /// The cut shows a 3D model Blender drew (#735), which can pass for a
    /// photograph. A relief map never counts: it is a graphic of measured
    /// ground.
    ThreeDModel,
    /// It shows a 3D scene a text model wrote (#736), which can too.
    WrittenScene,
}

impl SyntheticReason {
    pub const ALL: [SyntheticReason; 8] = [
        SyntheticReason::Reconstruction,
        SyntheticReason::PhotographicLook,
        SyntheticReason::DerivedClip,
        SyntheticReason::ChangedVoice,
        SyntheticReason::Dub,
        SyntheticReason::NarratedPart,
        SyntheticReason::ThreeDModel,
        SyntheticReason::WrittenScene,
    ];
}

/// Why `timeline`, on `plan`, turns the synthetic-content disclosure on
/// in a video of real facts, in [`SyntheticReason`]'s order, each once.
/// `photographic` when the video's look reads as a photograph; `derived`
/// the derived clips' files. Empty when the video's dossier does not use
/// *Real facts*.
pub fn synthetic_reasons(
    real_facts: bool,
    timeline: &Timeline,
    plan: Option<&ScenePlan>,
    photographic: bool,
    derived: &HashSet<String>,
) -> Vec<SyntheticReason> {
    if !real_facts {
        return Vec::new();
    }
    let mut reasons: Vec<SyntheticReason> = Vec::new();
    for item in timeline.video() {
        if matches!(item.source, VideoSource::Missing) {
            continue;
        }
        if item
            .source
            .file()
            .is_some_and(|file| derived.contains(file))
        {
            reasons.push(SyntheticReason::DerivedClip);
        }
        let Picture::Scene(index) = item.picture else {
            continue;
        };
        let scene = plan.and_then(|plan| plan.scenes().get(index));
        if let Some(scene) = scene.filter(|scene| scene.is_three_d_scene()) {
            // What a newer Bardo made may be anything.
            let shown = match scene.three_d_scene() {
                Some(three_d) => three_d.shown_make(),
                None => Some(Make::Model),
            };
            match shown {
                Some(Make::Model) => reasons.push(SyntheticReason::ThreeDModel),
                Some(Make::Written) => reasons.push(SyntheticReason::WrittenScene),
                Some(Make::Map) | None => {}
            }
        }
        // A composed or found picture is no drawing.
        let Some(scene) = scene.filter(|scene| !scene.is_undrawn()) else {
            continue;
        };
        if scene.is_reconstruction() {
            reasons.push(SyntheticReason::Reconstruction);
        }
        if photographic {
            reasons.push(SyntheticReason::PhotographicLook);
        }
    }
    reasons.sort();
    reasons.dedup();
    reasons
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timeline::tests::{image, ms, narration, plan, scene};
    use crate::{AspectRatio, FoundShot, MediaAssetId, StretchLimit};

    fn files(names: &[&str]) -> HashSet<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn a_threshold_stays_within_its_range_on_a_step() {
        assert_eq!(ReuseThreshold::default().percent(), 40);
        assert_eq!(ReuseThreshold::new(42).percent(), 40);
        assert_eq!(ReuseThreshold::new(43).percent(), 45);
        assert_eq!(ReuseThreshold::new(0).percent(), ReuseThreshold::MIN);
        assert_eq!(ReuseThreshold::new(-5).percent(), ReuseThreshold::MIN);
        assert_eq!(ReuseThreshold::new(250).percent(), ReuseThreshold::MAX);
        let choices: Vec<u8> = ReuseThreshold::choices()
            .map(ReuseThreshold::percent)
            .collect();
        assert_eq!(choices.first(), Some(&10));
        assert_eq!(choices.last(), Some(&90));
        assert!(choices.contains(&40));
    }

    /// Three scenes of 2 s each: a drawn one, a found picture, a drawn one.
    fn found_in_the_middle(reconstruction: bool) -> (ScenePlan, Timeline) {
        let mut first = scene(0, 2_000);
        first.image = Some(image("drawn-1.png"));
        let mut middle = scene(2_000, 4_000);
        middle.image = Some(image("drawn-2.png"));
        let mut last = scene(4_000, 6_000);
        last.image = Some(image("drawn-3.png"));
        let mut plan = plan(vec![first, middle, last]);
        plan.set_scene_found(
            1,
            FoundShot::picture(MediaAssetId::new(), "found.jpg"),
            std::time::SystemTime::UNIX_EPOCH,
        )
        .unwrap();
        plan.set_reconstruction(2, reconstruction, std::time::SystemTime::UNIX_EPOCH)
            .unwrap();
        let timeline = Timeline::rough_cut(&plan, &narration(6_000), AspectRatio::Vertical);
        (plan, timeline)
    }

    #[test]
    fn the_share_counts_the_picture_time_of_reused_files() {
        let (_, timeline) = found_in_the_middle(false);
        let share = ReuseShare::of(&timeline, &files(&["found.jpg", "elsewhere.mp4"]));
        assert_eq!(share.reused, ms(2_000));
        assert_eq!(share.total, ms(6_000));
        assert_eq!(share.percent(), 33);
        assert!(!share.is_empty());
        assert!(share.over(ReuseThreshold::new(30)));
        assert!(!share.over(ReuseThreshold::DEFAULT));
        let none = ReuseShare::of(&timeline, &HashSet::new());
        assert!(none.is_empty());
        assert_eq!(none.percent(), 0);
        assert!(!ReuseShare::default().over(ReuseThreshold::new(10)));
    }

    #[test]
    fn exactly_at_the_threshold_is_not_above_it() {
        let share = ReuseShare {
            reused: ms(4_000),
            total: ms(10_000),
        };
        assert!(!share.over(ReuseThreshold::DEFAULT));
        assert!(share.over(ReuseThreshold::new(35)));
        // 40.3% reads 40%: not above 40%.
        let rounded = ReuseShare {
            reused: ms(4_030),
            total: ms(10_000),
        };
        assert_eq!(rounded.percent(), 40);
        assert!(!rounded.over(ReuseThreshold::DEFAULT));
    }

    #[test]
    fn only_a_video_of_real_facts_turns_the_disclosure_on() {
        let (plan, timeline) = found_in_the_middle(true);
        assert!(
            synthetic_reasons(false, &timeline, Some(&plan), true, &files(&["found.jpg"]))
                .is_empty()
        );
        assert_eq!(
            synthetic_reasons(true, &timeline, Some(&plan), false, &HashSet::new()),
            [SyntheticReason::Reconstruction]
        );
        assert_eq!(
            synthetic_reasons(true, &timeline, Some(&plan), true, &files(&["drawn-1.png"])),
            [
                SyntheticReason::Reconstruction,
                SyntheticReason::PhotographicLook,
                SyntheticReason::DerivedClip
            ]
        );
    }

    #[test]
    fn a_found_reconstruction_is_no_synthetic_picture() {
        let (mut plan, _) = found_in_the_middle(false);
        let now = std::time::SystemTime::UNIX_EPOCH;
        plan.set_reconstruction(1, true, now).unwrap();
        // Only the found scene shows.
        for drawn in [0, 2] {
            plan.set_scene_found(drawn, FoundShot::picture(MediaAssetId::new(), "x.jpg"), now)
                .unwrap();
        }
        let timeline = Timeline::rough_cut(&plan, &narration(6_000), AspectRatio::Vertical);
        assert!(synthetic_reasons(true, &timeline, Some(&plan), true, &HashSet::new()).is_empty());
    }

    #[test]
    fn found_footage_plays_from_its_in_point_on_the_rough_cut() {
        let mut plan = plan(vec![scene(0, 3_000), scene(3_000, 6_000)]);
        let now = std::time::SystemTime::UNIX_EPOCH;
        let footage = FoundShot::footage(
            MediaAssetId::new(),
            "found.mp4",
            ms(4_000),
            Some(StretchLimit::new(40)),
        );
        plan.set_scene_found(1, footage, now).unwrap();
        assert!(!plan.scenes()[1].footage_holds(), "4 s cover the 3 s scene");
        assert!(plan.set_found_in_point(1, ms(2_000), now).unwrap());
        assert!(
            !plan.set_found_in_point(1, ms(2_010), now).unwrap(),
            "the same frame"
        );
        assert_eq!(
            plan.set_found_in_point(0, ms(1_000), now),
            Err(crate::SceneKindError::NotFootage)
        );
        let timeline = Timeline::rough_cut(&plan, &narration(6_000), AspectRatio::Vertical);
        assert_eq!(
            timeline.video()[1].source,
            VideoSource::Clip {
                file: "found.mp4".into(),
                length: ms(2_800),
                stretched_from: Some(ms(2_000)),
                from: ms(2_000),
            },
            "slowed no further than 40%"
        );
        assert!(
            plan.scenes()[1].footage_holds(),
            "2.8 s of play is short of the 3 s scene: the last frame holds"
        );
        assert_eq!(plan.scenes()[1].picture(), None, "footage is no still");
        assert!(!plan.scenes()[1].can_animate());
    }
}
