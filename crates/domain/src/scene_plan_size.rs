//! How large a scene plan's answer gets, known before it is asked for.
//!
//! The plan is the one text whose size follows the video's length: a few
//! lines once (the visual story, the cast, the places) and then an image
//! prompt and a motion prompt per scene. A one-minute video has about ten
//! scenes, a ten-minute one a hundred, so the room the answer needs and
//! what it costs are sized from the narration instead of guessed once for
//! every video.
//!
//! The figures come from counting, in tokens, a plan written under the
//! default scene template (ADR-0031): a scene took 120 to 165 tokens. The
//! sizes "at most" are padded well past that, but they are not a hard
//! limit: a template the user edited, or long aesthetic notes repeated in
//! every prompt, can make a scene larger. Whoever asks for the plan leaves
//! room for that.

use std::time::Duration;

use crate::{
    HOOK_LENGTH, Narration, TYPICAL_AD_SCENE, TYPICAL_OPENING_SCENE, TYPICAL_SCENE, VideoFormat,
    sentences,
};

/// The fastest the default template asks scenes to change.
const FASTEST_SCENE: Duration = Duration::from_secs(4);
/// The fastest it asks them to in the first ten seconds of a Short (#862).
const FASTEST_OPENING_SCENE: Duration = Duration::from_secs(2);
/// What a plan says once, whatever its length (its story, its cast and its
/// places), at most and usually.
const ONCE_AT_MOST: u64 = 2_500;
const ONCE_USUALLY: u64 = 600;
/// A scene's tokens: at most (half as much again as the largest counted)
/// and usually.
const SCENE_AT_MOST: u64 = 250;
const SCENE_USUALLY: u64 = 160;
/// What a scene grows by when the plan may propose composed scenes (#474):
/// a full `timeline` with its cue phrases at most, on one scene in
/// [`COMPOSED_SHARE`], the most the request asks for; and usually, spread
/// over every scene.
const COMPOSED_AT_MOST: u64 = 350;
const COMPOSED_SHARE: u64 = 3;
const COMPOSED_USUALLY: u64 = 60;
/// What a scene grows by when the plan may propose custom scenes (#741):
/// a subject of three sentences at most, and usually, spread over every
/// scene.
const CUSTOM_AT_MOST: u64 = 120;
const CUSTOM_USUALLY: u64 = 20;
/// The same when it may propose relief maps (#735): a place, a width and a
/// sentence.
const MAPS_AT_MOST: u64 = 110;
const MAPS_USUALLY: u64 = 20;
/// The thought before a plan, which is billed as output: about this much
/// for a short plan, and half as much as the answer for a long one. An
/// assumption until plans of every length have been paid for.
const THOUGHT_USUALLY: u64 = 10_000;

/// The size of the plan a narration asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScenePlanSize {
    sentences: u64,
    duration: Duration,
    /// An ad's plan: a scene for every sentence, whatever their pace.
    a_scene_a_sentence: bool,
    /// A Short's plan: its scenes change faster until [`HOOK_LENGTH`].
    fast_opening: bool,
    /// The plan may propose composed scenes (#474).
    proposes_composed: bool,
    /// The plan may propose custom scenes (#741).
    proposes_custom: bool,
    /// The plan may propose relief maps (#735).
    proposes_maps: bool,
}

impl ScenePlanSize {
    pub fn new(sentences: usize, duration: Duration) -> Self {
        Self {
            sentences: sentences as u64,
            duration,
            a_scene_a_sentence: false,
            fast_opening: false,
            proposes_composed: false,
            proposes_custom: false,
            proposes_maps: false,
        }
    }

    /// The size of the plan of an ad's `narration` (#278): an ad's plan
    /// has a scene for every sentence.
    pub fn of_ad(narration: &Narration) -> Self {
        Self {
            a_scene_a_sentence: true,
            ..Self::of(narration)
        }
    }

    /// The size for the narration of an ad that is not made yet and will
    /// last about `duration`: a scene every [`TYPICAL_AD_SCENE`].
    pub fn about_ad(duration: Duration) -> Self {
        let scenes = duration.as_millis().div_ceil(TYPICAL_AD_SCENE.as_millis());
        Self {
            sentences: u64::try_from(scenes).unwrap_or(u64::MAX),
            duration,
            a_scene_a_sentence: true,
            fast_opening: false,
            proposes_composed: false,
            proposes_custom: false,
            proposes_maps: false,
        }
    }

    /// The size of the plan of a video built as `format`: a Short's
    /// scenes change faster in its first ten seconds (#862). An ad's plan
    /// has a scene for every sentence either way.
    pub fn built_as(self, format: VideoFormat) -> Self {
        Self {
            fast_opening: format == VideoFormat::Short && !self.a_scene_a_sentence,
            ..self
        }
    }

    /// The size with room for composed scenes when the plan `proposes`
    /// them (#474); never an ad's, whose plan is not told about them.
    pub fn proposing(self, proposes: bool) -> Self {
        Self {
            proposes_composed: proposes && !self.a_scene_a_sentence,
            ..self
        }
    }

    /// [`ScenePlanSize::proposing`] when that still fits in `longest`
    /// tokens, what one answer can hold: a video too long for the room
    /// composed scenes take is planned without them, never refused.
    pub fn proposing_within(self, proposes: bool, longest: u64) -> Self {
        let proposing = self.proposing(proposes);
        match proposing.answer_tokens_at_most() <= longest {
            true => proposing,
            false => self,
        }
    }

    /// Whether it leaves room for composed scenes.
    pub fn proposes(self) -> bool {
        self.proposes_composed
    }

    /// The size with room for custom scenes when the plan proposes them
    /// (#741) too; never an ad's.
    pub fn proposing_custom(self, proposes: bool) -> Self {
        Self {
            proposes_custom: proposes && !self.a_scene_a_sentence,
            ..self
        }
    }

    /// [`ScenePlanSize::proposing_custom`] when that still fits in
    /// `longest` tokens, as for composed scenes: these give way first.
    pub fn proposing_custom_within(self, proposes: bool, longest: u64) -> Self {
        let proposing = self.proposing_custom(proposes);
        match proposing.answer_tokens_at_most() <= longest {
            true => proposing,
            false => self,
        }
    }

    /// Whether it leaves room for custom scenes.
    pub fn proposes_custom(self) -> bool {
        self.proposes_custom
    }

    /// The size with room for relief maps when the plan proposes them
    /// (#735) too; never an ad's.
    pub fn proposing_maps(self, proposes: bool) -> Self {
        Self {
            proposes_maps: proposes && !self.a_scene_a_sentence,
            ..self
        }
    }

    /// [`ScenePlanSize::proposing_maps`] when that still fits in `longest`
    /// tokens: these give way before custom scenes.
    pub fn proposing_maps_within(self, proposes: bool, longest: u64) -> Self {
        let proposing = self.proposing_maps(proposes);
        match proposing.answer_tokens_at_most() <= longest {
            true => proposing,
            false => self,
        }
    }

    /// Whether it leaves room for relief maps.
    pub fn proposes_maps(self) -> bool {
        self.proposes_maps
    }

    pub fn of(narration: &Narration) -> Self {
        Self::new(sentences(narration).len(), narration.duration)
    }

    /// The size for a narration that is not made yet and will last about
    /// `duration`: its sentences are taken to be short enough not to bound
    /// the scenes.
    pub fn about(duration: Duration) -> Self {
        Self {
            sentences: u64::MAX,
            duration,
            a_scene_a_sentence: false,
            fast_opening: false,
            proposes_composed: false,
            proposes_custom: false,
            proposes_maps: false,
        }
    }

    /// Scenes at `pace` each, those that start in the first ten seconds
    /// of a Short at `opening`. A scene starts at a sentence, so there are
    /// never more scenes than sentences, and a plan has at least one.
    fn scenes(self, pace: Duration, opening: Duration) -> u64 {
        if self.a_scene_a_sentence {
            return self.sentences.max(1);
        }
        let count = |length: Duration, pace: Duration| {
            u64::try_from(length.as_millis().div_ceil(pace.as_millis())).unwrap_or(u64::MAX)
        };
        let by_time = if self.fast_opening {
            let first = count(self.duration.min(HOOK_LENGTH), opening);
            let covered = opening.saturating_mul(u32::try_from(first).unwrap_or(u32::MAX));
            first.saturating_add(count(self.duration.saturating_sub(covered), pace))
        } else {
            count(self.duration, pace)
        };
        by_time.min(self.sentences).max(1)
    }

    /// The most scenes the plan is sized for.
    pub fn scenes_at_most(self) -> u64 {
        self.scenes(FASTEST_SCENE, FASTEST_OPENING_SCENE)
    }

    /// The scenes a plan of this narration usually has.
    pub fn scenes_usually(self) -> u64 {
        self.scenes(TYPICAL_SCENE, TYPICAL_OPENING_SCENE)
    }

    /// The room the answer needs, in tokens, before any thinking: what a
    /// request asks the generator to leave for it.
    pub fn answer_tokens_at_most(self) -> u64 {
        let scenes = self.scenes_at_most();
        let composed = match self.proposes_composed {
            true => scenes.div_ceil(COMPOSED_SHARE),
            false => 0,
        };
        let scene = match self.proposes_custom {
            true => SCENE_AT_MOST + CUSTOM_AT_MOST,
            false => SCENE_AT_MOST,
        };
        let scene = match self.proposes_maps {
            true => scene + MAPS_AT_MOST,
            false => scene,
        };
        ONCE_AT_MOST
            .saturating_add(scenes.saturating_mul(scene))
            .saturating_add(composed.saturating_mul(COMPOSED_AT_MOST))
    }

    /// The tokens the answer usually takes, before any thinking.
    pub fn answer_tokens_usually(self) -> u64 {
        let scene = match self.proposes_composed {
            true => SCENE_USUALLY + COMPOSED_USUALLY,
            false => SCENE_USUALLY,
        };
        let scene = match self.proposes_custom {
            true => scene + CUSTOM_USUALLY,
            false => scene,
        };
        let scene = match self.proposes_maps {
            true => scene + MAPS_USUALLY,
            false => scene,
        };
        ONCE_USUALLY.saturating_add(self.scenes_usually().saturating_mul(scene))
    }

    /// The output tokens the plan is usually billed: the answer and the
    /// thought before it. What an estimate of its cost is made from.
    pub fn output_tokens_usually(self) -> u64 {
        let answer = self.answer_tokens_usually();
        answer.saturating_add(THOUGHT_USUALLY.max(answer / 2))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn minutes(minutes: u64, sentences: usize) -> ScenePlanSize {
        ScenePlanSize::new(sentences, Duration::from_secs(minutes * 60))
    }

    #[test]
    fn scenes_follow_the_length_of_the_narration() {
        // Sentences of about four seconds: time is what bounds the scenes.
        assert_eq!(minutes(1, 15).scenes_at_most(), 15);
        assert_eq!(minutes(1, 15).scenes_usually(), 10);
        assert_eq!(minutes(10, 150).scenes_at_most(), 150);
        assert_eq!(minutes(10, 150).scenes_usually(), 100);
    }

    #[test]
    fn a_short_has_more_scenes_in_its_first_ten_seconds() {
        let short = |length, sentences| {
            ScenePlanSize::new(sentences, Duration::from_secs(length)).built_as(VideoFormat::Short)
        };
        // A minute: 4 scenes of 3 seconds and 8 of 6, as `typical_scenes`
        // counts them; at most 5 of 2 seconds and 13 of 4.
        assert_eq!(short(60, 40).scenes_usually(), 12);
        assert_eq!(short(60, 40).scenes_at_most(), 18);
        for length in [30, 60, 180] {
            assert_eq!(
                short(length, 200).scenes_usually(),
                crate::typical_scenes(Duration::from_secs(length), VideoFormat::Short).len() as u64
            );
        }
        // The plan is only as fast as the sentences.
        assert_eq!(short(60, 7).scenes_at_most(), 7);
        assert_eq!(short(5, 40).scenes_usually(), 2);
        assert_eq!(short(0, 0).scenes_usually(), 1);
        // A long video and an ad are sized as they were.
        assert_eq!(
            minutes(10, 150).built_as(VideoFormat::Long),
            minutes(10, 150)
        );
        let ad = ScenePlanSize::about_ad(Duration::from_secs(30));
        assert_eq!(ad.built_as(VideoFormat::Short), ad);
        assert_eq!(
            ScenePlanSize::new(usize::MAX, Duration::MAX)
                .built_as(VideoFormat::Short)
                .answer_tokens_at_most(),
            u64::MAX
        );
    }

    #[test]
    fn there_are_never_more_scenes_than_sentences() {
        // Long sentences: a scene starts at a sentence.
        assert_eq!(minutes(1, 6).scenes_at_most(), 6);
        assert_eq!(minutes(1, 6).scenes_usually(), 6);
    }

    #[test]
    fn an_ads_plan_has_a_scene_for_every_sentence() {
        // Ten sentences in thirty seconds: three seconds each, faster
        // than any other plan changes scenes.
        let ad = ScenePlanSize {
            a_scene_a_sentence: true,
            ..ScenePlanSize::new(10, Duration::from_secs(30))
        };
        assert_eq!(ad.scenes_at_most(), 10);
        assert_eq!(ad.scenes_usually(), 10);
        assert_eq!(
            ScenePlanSize::new(10, Duration::from_secs(30)).scenes_usually(),
            5
        );
        // Before its narration: a scene about every three seconds.
        let ahead = ScenePlanSize::about_ad(Duration::from_secs(30));
        assert_eq!(ahead.scenes_usually(), 10);
        assert_eq!(ahead.scenes_at_most(), 10);
        assert_eq!(
            ScenePlanSize::about_ad(Duration::from_secs(16)).scenes_usually(),
            6
        );
    }

    #[test]
    fn a_plan_has_at_least_one_scene() {
        assert_eq!(ScenePlanSize::new(0, Duration::ZERO).scenes_at_most(), 1);
        assert_eq!(
            ScenePlanSize::new(1, Duration::from_millis(900)).scenes_usually(),
            1
        );
    }

    #[test]
    fn a_part_of_a_scene_counts_as_one() {
        // 61 seconds at 4 seconds a scene is 15 scenes and a part.
        let size = ScenePlanSize::new(40, Duration::from_secs(61));
        assert_eq!(size.scenes_at_most(), 16);
    }

    #[test]
    fn the_room_grows_with_the_scenes() {
        // The plan of a long video is many times a Short's.
        assert_eq!(minutes(1, 15).answer_tokens_at_most(), 2_500 + 15 * 250);
        assert_eq!(minutes(10, 150).answer_tokens_at_most(), 2_500 + 150 * 250);
        assert_eq!(minutes(15, 225).answer_tokens_at_most(), 58_750);
        assert!(
            minutes(10, 150).answer_tokens_at_most() > 6 * minutes(1, 15).answer_tokens_at_most()
        );
    }

    #[test]
    fn the_usual_size_is_below_the_room() {
        for (length, sentences) in [(1, 15), (3, 40), (10, 150), (15, 225)] {
            let size = minutes(length, sentences);
            assert!(size.answer_tokens_usually() < size.answer_tokens_at_most());
        }
        assert_eq!(minutes(10, 150).answer_tokens_usually(), 600 + 100 * 160);
    }

    #[test]
    fn a_plan_that_may_propose_composed_scenes_is_larger() {
        let ten = minutes(10, 150).proposing(true);
        assert_eq!(ten.answer_tokens_at_most(), 2_500 + 150 * 250 + 50 * 350);
        assert_eq!(ten.answer_tokens_usually(), 600 + 100 * (160 + 60));
        // A part of three scenes may hold one.
        assert_eq!(
            minutes(1, 4).proposing(true).answer_tokens_at_most(),
            2_500 + 4 * 250 + 2 * 350
        );
        assert_eq!(minutes(10, 150).proposing(false), minutes(10, 150));
        // Past the longest answer, it is planned without them.
        assert!(ten.proposing_within(true, 57_500).proposes());
        let long = minutes(10, 150);
        assert_eq!(long.proposing_within(true, 57_499), long);
        // Google's longest answer is half the others': 81 scenes.
        let scenes = |count| ScenePlanSize::new(count, Duration::from_secs(3_600));
        assert!(scenes(81).proposing_within(true, 32_768).proposes());
        assert!(!scenes(82).proposing_within(true, 32_768).proposes());
        // An ad's plan is never told about them.
        let ad = ScenePlanSize::about_ad(Duration::from_secs(30));
        assert_eq!(ad.proposing(true), ad);
        assert_eq!(
            ScenePlanSize::new(usize::MAX, Duration::MAX)
                .proposing(true)
                .answer_tokens_at_most(),
            u64::MAX
        );
    }

    #[test]
    fn a_plan_that_may_propose_custom_scenes_is_larger() {
        let ten = minutes(10, 150);
        let custom = ten.proposing_custom(true);
        assert_eq!(custom.answer_tokens_at_most(), 2_500 + 150 * 370);
        assert_eq!(custom.answer_tokens_usually(), 600 + 100 * 180);
        assert_eq!(ten.proposing_custom(false), ten);
        // Past the longest answer they give way, the composed ones first
        // asked for stay.
        let both = ten.proposing(true).proposing_custom(true);
        assert_eq!(both.answer_tokens_at_most(), 57_500 + 150 * 120);
        let short = ten.proposing(true).proposing_custom_within(true, 57_500);
        assert!(short.proposes() && !short.proposes_custom());
        let ad = ScenePlanSize::about_ad(Duration::from_secs(30));
        assert_eq!(ad.proposing_custom(true), ad);
    }

    #[test]
    fn a_narration_of_any_length_never_overflows() {
        let size = ScenePlanSize::new(usize::MAX, Duration::MAX);
        assert_eq!(size.answer_tokens_at_most(), u64::MAX);
        assert_eq!(size.answer_tokens_usually(), u64::MAX);
        assert_eq!(size.output_tokens_usually(), u64::MAX);
    }

    #[test]
    fn a_narration_not_made_yet_is_sized_by_its_length_alone() {
        let size = ScenePlanSize::about(Duration::from_secs(600));
        assert_eq!(size.scenes_usually(), 100);
        assert_eq!(size.scenes_at_most(), 150);
    }

    #[test]
    fn the_bill_counts_the_thought_before_the_answer() {
        // A Short: 600 + 10 scenes of 160, and the thought a plan takes.
        assert_eq!(minutes(1, 15).output_tokens_usually(), 2_200 + 10_000);
        // Ten minutes: 16,600 of answer and the same thought.
        assert_eq!(minutes(10, 150).output_tokens_usually(), 16_600 + 10_000);
        // Twenty: the thought is half the answer once that is more.
        assert_eq!(minutes(20, 300).output_tokens_usually(), 32_600 + 16_300);
    }
}
