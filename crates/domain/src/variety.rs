//! How alike a channel's videos are (#476, docs/studies/2026-12-video-styles-and-optional-ai.md
//! *C. Variety notice*): a video compared with the channel's last videos
//! on what Bardo already stores of each. No model is asked and nothing is
//! sent.
//!
//! - Nine **aspects** are compared ([`VarietyAspect`]). One **repeats**
//!   when more than half of the last videos are the same in it.
//! - The measure is the share of the compared aspects that repeat. Above
//!   the **variety threshold** (75% unless the user changes it) Bardo
//!   shows a notice. It never blocks.
//! - The last videos are the channel's last [`LookBack`] (5 unless
//!   changed). With fewer there is nothing to say.
//!
//! Every limit here is Bardo's rule of thumb, not a network's number.

use std::collections::BTreeSet;

use crate::{
    Scene, ScenePlan, Script, TemplateVersionId, TextPlacement, Thumbnail, ThumbnailLook, VideoLook,
};

/// The share of compared aspects that may repeat before Bardo shows its
/// notice, in percent: within [`VarietyThreshold::MIN`] and
/// [`VarietyThreshold::MAX`], on a step of [`VarietyThreshold::STEP`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct VarietyThreshold(u8);

impl VarietyThreshold {
    /// The notice is about *most* aspects, so never less than half.
    pub const MIN: u8 = 50;
    pub const MAX: u8 = 90;
    pub const STEP: u8 = 5;
    /// Bardo's rule of thumb: a channel may keep one format (template,
    /// length, look) and still say something new each time.
    pub const DEFAULT: VarietyThreshold = VarietyThreshold(75);

    /// The threshold nearest `percent`: within the range and on a step, so
    /// what is stored is always one the form can show.
    pub fn new(percent: i64) -> VarietyThreshold {
        let step = i64::from(Self::STEP);
        let clamped = percent.clamp(Self::MIN.into(), Self::MAX.into());
        let nearest = (clamped + step / 2) / step * step;
        VarietyThreshold(nearest.clamp(Self::MIN.into(), Self::MAX.into()) as u8)
    }

    pub fn percent(self) -> u8 {
        self.0
    }
}

impl Default for VarietyThreshold {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// How many of the channel's last videos a video is compared with, within
/// [`LookBack::MIN`] and [`LookBack::MAX`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LookBack(u8);

impl LookBack {
    pub const MIN: u8 = 3;
    pub const MAX: u8 = 10;
    pub const DEFAULT: LookBack = LookBack(5);

    /// The look-back nearest `videos`.
    pub fn new(videos: i64) -> LookBack {
        LookBack(videos.clamp(Self::MIN.into(), Self::MAX.into()) as u8)
    }

    pub fn videos(self) -> usize {
        self.0.into()
    }
}

impl Default for LookBack {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Something two videos may be the same in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum VarietyAspect {
    /// The script's template, in the same version.
    Template,
    /// The script's length in words, within 10%.
    ScriptLength,
    /// The number of scenes, within 10% or one scene.
    SceneCount,
    /// The look the pictures are drawn in.
    VisualStyle,
    /// The first words said.
    ScriptOpening,
    /// The first words of the title.
    TitleOpening,
    /// The thumbnail's text look and place.
    ThumbnailLook,
    /// How many scenes are composed, drawn, found and animated, within
    /// 10% of the scenes.
    SceneKinds,
    /// The music prompt: half of the words of both, or more.
    Music,
}

impl VarietyAspect {
    pub const ALL: [VarietyAspect; 9] = [
        VarietyAspect::Template,
        VarietyAspect::ScriptLength,
        VarietyAspect::SceneCount,
        VarietyAspect::VisualStyle,
        VarietyAspect::ScriptOpening,
        VarietyAspect::TitleOpening,
        VarietyAspect::ThumbnailLook,
        VarietyAspect::SceneKinds,
        VarietyAspect::Music,
    ];

    /// A stable name, for texts and element ids.
    pub fn code(self) -> &'static str {
        match self {
            VarietyAspect::Template => "template",
            VarietyAspect::ScriptLength => "script_length",
            VarietyAspect::SceneCount => "scene_count",
            VarietyAspect::VisualStyle => "visual_style",
            VarietyAspect::ScriptOpening => "script_opening",
            VarietyAspect::TitleOpening => "title_opening",
            VarietyAspect::ThumbnailLook => "thumbnail_look",
            VarietyAspect::SceneKinds => "scene_kinds",
            VarietyAspect::Music => "music",
        }
    }
}

/// How many words of a text make its opening.
const OPENING_WORDS: usize = 3;

/// The first words of a script or a title, as compared: in lower case,
/// without punctuation, and any number read as the same, so "7 facts
/// about" opens as "10 facts about" does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opening(Vec<String>);

impl Opening {
    /// `None` for a text without a word.
    pub fn of(text: &str) -> Option<Opening> {
        let words: Vec<String> = words(text).take(OPENING_WORDS).collect();
        (!words.is_empty()).then_some(Opening(words))
    }
}

/// The words of `text` as compared.
fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split_whitespace().filter_map(|word| {
        let word: String = word
            .chars()
            .filter(|letter| letter.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect();
        match word.chars().all(|letter| letter.is_numeric()) {
            _ if word.is_empty() => None,
            true => Some("#".to_owned()),
            false => Some(word),
        }
    })
}

/// How many of a plan's scenes are of each kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SceneKindCounts {
    /// Drawn by Bardo: composed scenes, product shots, the end card.
    pub composed: usize,
    /// A drawing, still.
    pub drawn: usize,
    pub found: usize,
    /// A drawing with its clip.
    pub animated: usize,
}

impl SceneKindCounts {
    pub fn of(scenes: &[Scene]) -> SceneKindCounts {
        let mut counts = SceneKindCounts::default();
        for scene in scenes {
            let count = if scene.is_found() {
                &mut counts.found
            } else if scene.is_undrawn() {
                &mut counts.composed
            } else if scene.clip().is_some() {
                &mut counts.animated
            } else {
                &mut counts.drawn
            };
            *count += 1;
        }
        counts
    }

    fn all(self) -> [usize; 4] {
        [self.composed, self.drawn, self.found, self.animated]
    }

    fn total(self) -> usize {
        self.all().iter().sum()
    }

    /// Whether at most a tenth of the scenes would have to change kind for
    /// the two shares to be the same.
    fn alike(self, other: SceneKindCounts) -> bool {
        let (ours, theirs) = (self.total(), other.total());
        let moved: usize = self
            .all()
            .into_iter()
            .zip(other.all())
            .map(|(a, b)| (a * theirs).abs_diff(b * ours))
            .sum();
        // Each scene that changes kind counts twice in `moved`.
        moved * 10 <= 2 * ours * theirs
    }
}

/// What is compared of a video. `None` where the video has nothing of it
/// yet, or never will: it is not compared then.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VideoTraits {
    pub template: Option<TemplateVersionId>,
    /// The script's length in words.
    pub words: Option<usize>,
    pub scenes: Option<usize>,
    pub look: Option<VideoLook>,
    pub opening: Option<Opening>,
    pub title: Option<Opening>,
    pub thumbnail: Option<(ThumbnailLook, TextPlacement)>,
    pub kinds: Option<SceneKindCounts>,
    /// The words of the music prompt.
    pub music: Option<BTreeSet<String>>,
}

impl VideoTraits {
    /// The traits of a video made of these. `look` is the one its pictures
    /// would be drawn in now: what is already drawn tells its own, so
    /// changing a channel's style does not change its past videos.
    pub fn of(
        script: Option<&Script>,
        plan: Option<&ScenePlan>,
        look: VideoLook,
        title: &str,
        thumbnail: Option<&Thumbnail>,
        music: Option<&str>,
    ) -> VideoTraits {
        let scenes = plan.map(ScenePlan::scenes).filter(|all| !all.is_empty());
        let look = match scenes {
            Some(scenes) => shown_look(scenes, look),
            None => script.is_some().then_some(look),
        };
        VideoTraits {
            template: script
                .and_then(Script::generation)
                .map(|generation| generation.template.id),
            words: script.map(|script| script.text().word_count()),
            scenes: scenes.map(<[Scene]>::len),
            look,
            opening: script.and_then(|script| Opening::of(script.text().as_str())),
            title: Opening::of(title),
            // One nobody saved a picture of is only a draft.
            thumbnail: thumbnail
                .filter(|thumbnail| thumbnail.file.is_some())
                .map(|thumbnail| (thumbnail.design.look, thumbnail.design.placement)),
            kinds: scenes.map(SceneKindCounts::of),
            music: music
                // Short words ("the", "and") say nothing of a music.
                .map(|prompt| {
                    words(prompt)
                        .filter(|word| word.chars().count() > 3)
                        .collect::<BTreeSet<_>>()
                })
                .filter(|words| !words.is_empty()),
        }
    }

    /// Whether the video has something to compare in `aspect`.
    fn has(&self, aspect: VarietyAspect) -> bool {
        match aspect {
            VarietyAspect::Template => self.template.is_some(),
            VarietyAspect::ScriptLength => self.words.is_some(),
            VarietyAspect::SceneCount => self.scenes.is_some(),
            VarietyAspect::VisualStyle => self.look.is_some(),
            VarietyAspect::ScriptOpening => self.opening.is_some(),
            VarietyAspect::TitleOpening => self.title.is_some(),
            VarietyAspect::ThumbnailLook => self.thumbnail.is_some(),
            VarietyAspect::SceneKinds => self.kinds.is_some(),
            VarietyAspect::Music => self.music.is_some(),
        }
    }

    /// Whether both videos have `aspect` and are the same in it.
    fn same(&self, other: &VideoTraits, aspect: VarietyAspect) -> bool {
        fn both<T>(a: &Option<T>, b: &Option<T>, alike: impl Fn(&T, &T) -> bool) -> bool {
            matches!((a, b), (Some(a), Some(b)) if alike(a, b))
        }
        match aspect {
            VarietyAspect::Template => both(&self.template, &other.template, PartialEq::eq),
            VarietyAspect::ScriptLength => both(&self.words, &other.words, |a, b| near(*a, *b, 0)),
            VarietyAspect::SceneCount => both(&self.scenes, &other.scenes, |a, b| near(*a, *b, 1)),
            VarietyAspect::VisualStyle => both(&self.look, &other.look, PartialEq::eq),
            VarietyAspect::ScriptOpening => both(&self.opening, &other.opening, PartialEq::eq),
            VarietyAspect::TitleOpening => both(&self.title, &other.title, PartialEq::eq),
            VarietyAspect::ThumbnailLook => both(&self.thumbnail, &other.thumbnail, PartialEq::eq),
            VarietyAspect::SceneKinds => both(&self.kinds, &other.kinds, |a, b| a.alike(*b)),
            VarietyAspect::Music => both(&self.music, &other.music, |a, b| {
                a.intersection(b).count() * 2 >= a.union(b).count()
            }),
        }
    }
}

/// Whether two counts are within a tenth of the larger, or `slack`.
fn near(a: usize, b: usize, slack: usize) -> bool {
    let apart = a.abs_diff(b);
    apart <= slack || apart * 10 <= a.max(b)
}

/// The look most of the drawn scenes were drawn in; `now` while none is
/// drawn, and `None` when no scene is a drawing.
fn shown_look(scenes: &[Scene], now: VideoLook) -> Option<VideoLook> {
    let mut drawings = scenes.iter().filter(|scene| !scene.is_undrawn()).peekable();
    drawings.peek()?;
    let mut looks: Vec<(VideoLook, usize)> = Vec::new();
    for image in drawings.filter_map(Scene::image) {
        let look = VideoLook::that_drew(&image.generation.prompt);
        match looks.iter_mut().find(|(known, _)| *known == look) {
            Some((_, scenes)) => *scenes += 1,
            None => looks.push((look, 1)),
        }
    }
    // The earliest of two that draw as many scenes.
    let most = looks.iter().map(|(_, scenes)| *scenes).max();
    Some(
        looks
            .into_iter()
            .find(|(_, scenes)| Some(*scenes) == most)
            .map_or(now, |(look, _)| look),
    )
}

/// An aspect most of the last videos share with the video.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Repeated {
    pub aspect: VarietyAspect,
    /// How many of the last videos are the same in it.
    pub videos: usize,
}

/// How a video compares with the channel's last ones.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Variety {
    /// What repeats, in [`VarietyAspect`]'s order.
    pub repeated: Vec<Repeated>,
    /// How many aspects the video has to compare.
    pub compared: usize,
    pub look_back: LookBack,
}

impl Variety {
    /// The fewest aspects that say something of a video: a script alone
    /// has its template, its length, its opening and a title.
    pub const MIN_COMPARED: usize = 4;

    /// `video` against `last`, the channel's other videos, newest first.
    /// `None` when they are fewer than `look_back`, or when `video` has
    /// too little to compare.
    pub fn of(video: &VideoTraits, last: &[VideoTraits], look_back: LookBack) -> Option<Variety> {
        let last = last.get(..look_back.videos())?;
        let compared: Vec<VarietyAspect> = VarietyAspect::ALL
            .into_iter()
            .filter(|aspect| video.has(*aspect))
            .collect();
        if compared.len() < Self::MIN_COMPARED {
            return None;
        }
        let repeated = compared
            .iter()
            .map(|&aspect| Repeated {
                aspect,
                videos: last.iter().filter(|past| video.same(past, aspect)).count(),
            })
            .filter(|repeated| repeated.videos * 2 > last.len())
            .collect();
        Some(Variety {
            repeated,
            compared: compared.len(),
            look_back,
        })
    }

    /// The share of the compared aspects that repeat, in whole percent,
    /// rounded.
    pub fn percent(&self) -> u8 {
        if self.compared == 0 {
            return 0;
        }
        ((self.repeated.len() * 100 + self.compared / 2) / self.compared).min(100) as u8
    }

    /// Whether the share, as [`Variety::percent`] shows it, is above
    /// `threshold`.
    pub fn over(&self, threshold: VarietyThreshold) -> bool {
        self.percent() > threshold.percent()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timeline::tests::{generation, image, plan, scene};
    use crate::{
        FoundShot, GeneratedScript, MediaAssetId, ProfileId, StyleChoice, ThumbnailDesign,
        VideoProjectId, VisualStyle,
    };
    use std::time::SystemTime;

    const MANGA: VideoLook = VideoLook::Chosen(StyleChoice::Catalog(VisualStyle::Manga));
    const CLAY: VideoLook = VideoLook::Chosen(StyleChoice::Catalog(VisualStyle::ClayStopMotion));

    fn counts(composed: usize, drawn: usize, found: usize, animated: usize) -> SceneKindCounts {
        SceneKindCounts {
            composed,
            drawn,
            found,
            animated,
        }
    }

    /// A finished video of a channel that never changes anything.
    fn formula(template: TemplateVersionId) -> VideoTraits {
        VideoTraits {
            template: Some(template),
            words: Some(150),
            scenes: Some(10),
            look: Some(MANGA),
            opening: Opening::of("Did you know that honey never spoils?"),
            title: Opening::of("7 facts about honey"),
            thumbnail: Some((ThumbnailLook::ALL[0], TextPlacement::ALL[0])),
            kinds: Some(counts(1, 9, 0, 0)),
            music: Some(
                ["slow", "piano", "strings", "warm"]
                    .map(String::from)
                    .into(),
            ),
        }
    }

    /// The same format on the same template, with its own words and music.
    fn same_format(template: TemplateVersionId, n: usize) -> VideoTraits {
        VideoTraits {
            opening: Opening::of(&format!("Opening{n}x is new")),
            title: Opening::of(&format!("Title{n}x is new")),
            music: Some([format!("music{n}x")].into()),
            ..formula(template)
        }
    }

    fn repeated(variety: &Variety) -> Vec<VarietyAspect> {
        variety.repeated.iter().map(|one| one.aspect).collect()
    }

    #[test]
    fn a_channel_that_never_changes_repeats_everything() {
        let template = TemplateVersionId::new();
        let last = vec![formula(template); 5];
        let variety = Variety::of(&formula(template), &last, LookBack::DEFAULT).unwrap();
        assert_eq!(repeated(&variety), VarietyAspect::ALL);
        assert!(variety.repeated.iter().all(|one| one.videos == 5));
        assert_eq!(variety.percent(), 100);
        assert!(variety.over(VarietyThreshold::new(90)));
    }

    #[test]
    fn a_kept_format_with_new_words_and_music_shows_no_notice() {
        let template = TemplateVersionId::new();
        let last: Vec<_> = (0..5).map(|n| same_format(template, n)).collect();
        let variety = Variety::of(&same_format(template, 9), &last, LookBack::DEFAULT).unwrap();
        assert_eq!(
            repeated(&variety),
            [
                VarietyAspect::Template,
                VarietyAspect::ScriptLength,
                VarietyAspect::SceneCount,
                VarietyAspect::VisualStyle,
                VarietyAspect::ThumbnailLook,
                VarietyAspect::SceneKinds
            ]
        );
        assert_eq!((variety.compared, variety.percent()), (9, 67));
        assert!(!variety.over(VarietyThreshold::DEFAULT));
        assert!(variety.over(VarietyThreshold::new(65)));
        // Nor on a channel with no music of its own and no thumbnails,
        // where the format weighs more.
        let plain = |n| VideoTraits {
            music: None,
            ..same_format(template, n)
        };
        let last: Vec<_> = (0..5).map(plain).collect();
        let variety = Variety::of(&plain(9), &last, LookBack::DEFAULT).unwrap();
        assert_eq!((variety.compared, variety.percent()), (8, 75));
        assert!(!variety.over(VarietyThreshold::DEFAULT));
    }

    #[test]
    fn a_varied_channel_repeats_nothing() {
        let last: Vec<_> = (0..5)
            .map(|n| VideoTraits {
                words: Some(300 + 100 * n),
                scenes: Some(20 + 5 * n),
                look: Some(CLAY),
                thumbnail: None,
                kinds: Some(counts(0, 0, 0, 10)),
                ..same_format(TemplateVersionId::new(), n)
            })
            .collect();
        let video = formula(TemplateVersionId::new());
        let variety = Variety::of(&video, &last, LookBack::DEFAULT).unwrap();
        assert_eq!(variety.repeated, []);
        assert_eq!(variety.percent(), 0);
    }

    #[test]
    fn fewer_videos_than_the_look_back_say_nothing() {
        let template = TemplateVersionId::new();
        let video = formula(template);
        let last = vec![video.clone(); 4];
        assert_eq!(Variety::of(&video, &last, LookBack::DEFAULT), None);
        assert!(Variety::of(&video, &last, LookBack::new(4)).is_some());
        assert_eq!(Variety::of(&video, &[], LookBack::new(0)), None);
    }

    #[test]
    fn only_the_last_videos_are_read() {
        let template = TemplateVersionId::new();
        let mut last = vec![same_format(TemplateVersionId::new(), 1); 3];
        last.extend(vec![formula(template); 7]);
        let variety = Variety::of(&formula(template), &last, LookBack::new(3)).unwrap();
        assert!(!repeated(&variety).contains(&VarietyAspect::Template));
        assert!(!repeated(&variety).contains(&VarietyAspect::Music));
    }

    #[test]
    fn half_of_the_videos_is_not_most() {
        let template = TemplateVersionId::new();
        let other = same_format(TemplateVersionId::new(), 1);
        let mut last = vec![formula(template), formula(template), other.clone(), other];
        let look_back = LookBack::new(4);
        let variety = Variety::of(&formula(template), &last, look_back).unwrap();
        assert!(!repeated(&variety).contains(&VarietyAspect::Template));
        last[2] = formula(template);
        let variety = Variety::of(&formula(template), &last, look_back).unwrap();
        assert_eq!(
            variety.repeated[0],
            Repeated {
                aspect: VarietyAspect::Template,
                videos: 3
            }
        );
    }

    #[test]
    fn what_a_video_has_nothing_of_is_not_compared() {
        let template = TemplateVersionId::new();
        let last = vec![formula(template); 5];
        let script_only = VideoTraits {
            scenes: None,
            look: None,
            thumbnail: None,
            kinds: None,
            music: None,
            ..formula(template)
        };
        let variety = Variety::of(&script_only, &last, LookBack::DEFAULT).unwrap();
        assert_eq!((variety.compared, variety.percent()), (4, 100));
        let less = VideoTraits {
            title: None,
            ..script_only.clone()
        };
        assert_eq!(Variety::of(&less, &last, LookBack::DEFAULT), None);
        // Nor is a past video without it the same in it.
        let past = vec![script_only; 5];
        let variety = Variety::of(&formula(template), &past, LookBack::DEFAULT).unwrap();
        assert_eq!((variety.compared, variety.repeated.len()), (9, 4));
    }

    #[test]
    fn lengths_and_counts_are_the_same_within_a_tenth() {
        assert!(near(150, 135, 0));
        assert!(!near(150, 134, 0));
        assert!(near(0, 0, 0));
        assert!(near(6, 7, 1), "one scene apart");
        assert!(!near(6, 8, 1));
        assert!(near(40, 44, 1));
    }

    #[test]
    fn openings_ignore_case_punctuation_and_the_number() {
        assert_eq!(
            Opening::of("7 Facts about honey"),
            Opening::of("\u{201c}10 facts, about bees\u{201d}")
        );
        assert_eq!(Opening::of("— O que é"), Opening::of("o QUE é isso"));
        assert_ne!(Opening::of("The truth"), Opening::of("The truth about"));
        assert_eq!(Opening::of(" … "), None);
    }

    #[test]
    fn shares_of_kinds_are_the_same_when_a_tenth_of_the_scenes_differ() {
        assert!(counts(1, 9, 0, 0).alike(counts(2, 8, 0, 0)));
        assert!(!counts(1, 9, 0, 0).alike(counts(3, 7, 0, 0)));
        assert!(counts(0, 5, 0, 5).alike(counts(0, 10, 0, 10)));
        assert!(!counts(0, 10, 0, 0).alike(counts(0, 0, 0, 10)));
    }

    #[test]
    fn a_video_is_read_from_what_it_holds() {
        let now = SystemTime::UNIX_EPOCH;
        let mut made = generation();
        made.output = "In 1969, a man walked on the Moon.".to_owned();
        let template = made.template.id;
        let script = Script::first(GeneratedScript::new(made).unwrap(), now);

        let mut drawn = scene(0, 2_000);
        let mut picture = image("one.png");
        picture.generation.prompt = MANGA.applied("the Moon");
        drawn.image = Some(picture);
        let undrawn_yet = scene(2_000, 4_000);
        let mut plan = plan(vec![drawn, undrawn_yet, scene(4_000, 6_000)]);
        plan.set_scene_found(2, FoundShot::picture(MediaAssetId::new(), "moon.jpg"), now)
            .unwrap();

        let design = ThumbnailDesign {
            text: "MOON".to_owned(),
            placement: TextPlacement::ALL[1],
            look: ThumbnailLook::ALL[1],
            background: None,
        };
        let mut thumbnail = Thumbnail::new(
            VideoProjectId::new(),
            ProfileId::new(),
            ThumbnailLook::ALL[1],
            now,
        );
        thumbnail.design = design;
        let traits = |thumbnail: &Thumbnail| {
            VideoTraits::of(
                Some(&script),
                Some(&plan),
                CLAY,
                "The Moon",
                Some(thumbnail),
                Some("A slow, warm piano for the end"),
            )
        };
        assert_eq!(traits(&thumbnail).thumbnail, None, "never saved");
        thumbnail.file = Some("thumbnail.jpg".to_owned());
        assert_eq!(
            traits(&thumbnail),
            VideoTraits {
                template: Some(template),
                words: Some(8),
                scenes: Some(3),
                look: Some(MANGA),
                opening: Opening::of("in 1970 a"),
                title: Opening::of("the moon"),
                thumbnail: Some((ThumbnailLook::ALL[1], TextPlacement::ALL[1])),
                kinds: Some(counts(0, 2, 1, 0)),
                music: Some(["slow", "warm", "piano"].map(String::from).into()),
            }
        );
        let nothing = VideoTraits::of(None, None, CLAY, "", None, None);
        assert_eq!(nothing, VideoTraits::default());
    }

    #[test]
    fn a_video_with_no_drawing_has_no_look() {
        let now = SystemTime::UNIX_EPOCH;
        let mut plan = plan(vec![scene(0, 2_000)]);
        assert_eq!(shown_look(plan.scenes(), CLAY), Some(CLAY));
        plan.set_scene_found(0, FoundShot::picture(MediaAssetId::new(), "a.jpg"), now)
            .unwrap();
        assert_eq!(shown_look(plan.scenes(), CLAY), None);
    }

    #[test]
    fn the_settings_stay_within_their_range() {
        assert_eq!(VarietyThreshold::default().percent(), 75);
        assert_eq!(VarietyThreshold::new(72).percent(), 70);
        assert_eq!(VarietyThreshold::new(73).percent(), 75);
        assert_eq!(VarietyThreshold::new(-1).percent(), VarietyThreshold::MIN);
        assert_eq!(VarietyThreshold::new(500).percent(), VarietyThreshold::MAX);
        assert_eq!(LookBack::default().videos(), 5);
        assert_eq!(LookBack::new(0).videos(), 3);
        assert_eq!(LookBack::new(99).videos(), 10);
    }
}
