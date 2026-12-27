//! Video format (issue #179): whether a video is a Short or a long video.
//! A channel has a default format and a video project may pick the other.
//! The format says how long the script runs, which shape the pictures are
//! drawn in, the shape the rough cut starts in and which YouTube preset a
//! render uses (ADR-0018).
//!
//! A project may also pick a length (issue #253), which overrides only how
//! long its script runs: the format keeps the shape, the cut and the
//! preset.

use std::fmt;
use std::str::FromStr;
use std::time::Duration;

use crate::{AspectRatio, TargetRange};

/// What kind of video a project makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum VideoFormat {
    /// A vertical video of under a minute or so: a YouTube Short, a TikTok,
    /// a Reel. Fits every network.
    #[default]
    Short,
    /// A landscape video of several minutes, for YouTube (and Kick).
    Long,
}

const SHORT_SHAPE: &str = "\
- Open inside the story: the first sentence is already the moment, the fact or the question that \
makes someone stay. No greeting, no channel name, no \"in this video\", no background first.
- Short sentences first: the first ten seconds (about 25 words) are told in sentences of about 5 \
to 10 words, each with something new to see, because the picture changes with them.
- One idea: everything that does not serve it stays out.
- A turn: past the middle, something changes what the viewer thought was going on.
- An ending that lands: the last sentence is the answer, the consequence or the image that closes \
the story, and the script stops there. No summary, no moral, no goodbye.";

const LONG_SHAPE: &str = "\
- A promise: the first two or three sentences put the viewer in front of what is at stake and \
what they will know by the end. No greeting and no \"in this video\".
- Parts: each part answers a question of its own, and opens the next one before it closes. They \
are felt in the telling, never announced as parts.
- Something new about every one to two minutes (150 to 300 words): a turn, a piece of evidence, a \
person, a place, a higher stake. No stretch only repeats or prepares.
- A payoff: the end delivers in full what the title and the opening promised, and stops there \
instead of summing up what was said.";

/// A Short plays before its title is read.
const SHORT_TITLE: &str = "\
a Short: a vertical video people swipe to in the Shorts feed. It is already playing when they see \
its title, a line or two over the picture, so the title is short (about 40 characters), starts \
with what matters and adds to the first seconds instead of describing them";

/// A long video is chosen by its title and thumbnail.
const LONG_TITLE: &str = "\
a long video: a wide video people pick from a list by its title and thumbnail. Its title is cut \
after about 60 characters in most places, so what makes them choose it comes first";

const SHORT_PACE: &str = "\
The first ten seconds decide whether anyone stays. For the sentences spoken before second 10, \
change scene about every 2 to 4 seconds of narration, which is at almost every sentence, and make \
the first scene show exactly what the first words say. From second 10 on, change scene when the \
subject, place or moment changes, about every 4 to 8 seconds of narration. A sentence that lasts \
longer holds a scene on its own.";

const LONG_PACE: &str = "\
Change scene when the subject, place or moment changes, about every 4 to 8 seconds of narration; \
a long sentence may hold a scene on its own.";

impl VideoFormat {
    pub const ALL: [VideoFormat; 2] = [VideoFormat::Short, VideoFormat::Long];

    /// The stable code it is stored under.
    pub fn code(self) -> &'static str {
        match self {
            VideoFormat::Short => "short",
            VideoFormat::Long => "long",
        }
    }

    /// The frame shape its pictures are drawn in and its cut starts in.
    pub fn aspect(self) -> AspectRatio {
        match self {
            VideoFormat::Short => AspectRatio::Vertical,
            VideoFormat::Long => AspectRatio::Landscape,
        }
    }

    /// How long its script runs, as the script template's
    /// `{{target_length}}` says it to the model. About 150 spoken words a
    /// minute.
    pub fn target_length(self) -> &'static str {
        match self {
            VideoFormat::Short => "about 110 to 150 words (45 to 60 seconds spoken)",
            VideoFormat::Long => "about 1,200 to 1,500 words (8 to 10 minutes spoken)",
        }
    }

    /// How its script is built, as the script template's
    /// `{{script_shape}}` says it to the model (#852). A Short holds one
    /// idea; minutes on a single tension sag in the middle, so a long
    /// video keeps opening the next question.
    pub fn script_shape(self) -> &'static str {
        match self {
            VideoFormat::Short => SHORT_SHAPE,
            VideoFormat::Long => LONG_SHAPE,
        }
    }

    /// When a plan of its scenes changes the picture, as the scene
    /// template's `{{scene_pace}}` says it to the model (#862). Whether
    /// anyone stays with a Short is decided in its first ten seconds, so
    /// there the picture changes about twice as often.
    pub fn scene_pace(self) -> &'static str {
        match self {
            VideoFormat::Short => SHORT_PACE,
            VideoFormat::Long => LONG_PACE,
        }
    }

    /// What it is and what that asks of its title, as the metadata
    /// template's `{{video_format}}` says it to the model (#861).
    pub fn title_context(self) -> &'static str {
        match self {
            VideoFormat::Short => SHORT_TITLE,
            VideoFormat::Long => LONG_TITLE,
        }
    }

    /// How long an ad's script runs when its project follows the format:
    /// 2 seconds under the format's length, as [`VideoLength::ad_target_length`].
    pub fn ad_target_length(self) -> &'static str {
        match self {
            VideoFormat::Short => "about 105 to 145 words (42 to 58 seconds spoken)",
            VideoFormat::Long => {
                "about 1,200 to 1,495 words (8 minutes to 9 minutes 58 seconds spoken)"
            }
        }
    }

    /// The seconds `target_length` says, or `ad_target_length` for an ad.
    pub fn target_range(self, ad: bool) -> TargetRange {
        match (self, ad) {
            (VideoFormat::Short, false) => TargetRange::seconds(45, 60),
            (VideoFormat::Short, true) => TargetRange::seconds(42, 58),
            (VideoFormat::Long, false) => TargetRange::seconds(480, 600),
            (VideoFormat::Long, true) => TargetRange::seconds(480, 598),
        }
    }

    /// The shape of its pictures, as the scene template's `{{frame_shape}}`
    /// says it to the model.
    pub fn frame_shape(self) -> &'static str {
        match self {
            VideoFormat::Short => "tall (9:16, vertical)",
            VideoFormat::Long => "wide (16:9)",
        }
    }
}

impl fmt::Display for VideoFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown video format: {0}")]
pub struct UnknownVideoFormat(pub String);

impl FromStr for VideoFormat {
    type Err = UnknownVideoFormat;

    fn from_str(code: &str) -> Result<Self, Self::Err> {
        VideoFormat::ALL
            .into_iter()
            .find(|format| format.code() == code)
            .ok_or_else(|| UnknownVideoFormat(code.to_owned()))
    }
}

/// How long a video runs, when its project picks a length instead of its
/// format's. Every length stays under the 3:00 that YouTube Shorts and
/// Instagram Reels take.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VideoLength {
    /// The shortest ad or teaser: a hook, one thing said and what to do
    /// next.
    Seconds15,
    /// A quick Reel or Short.
    Seconds30,
    /// A Short or Reel that fits every network.
    Minute1,
    /// The longest Short or Reel, or a short landscape video.
    Minutes3,
}

/// What an ad's script leaves of its length to the end card's tail.
pub const AD_TAIL: Duration = Duration::from_secs(2);

impl VideoLength {
    pub const ALL: [VideoLength; 4] = [
        VideoLength::Seconds15,
        VideoLength::Seconds30,
        VideoLength::Minute1,
        VideoLength::Minutes3,
    ];

    /// The stable code it is stored under.
    pub fn code(self) -> &'static str {
        match self {
            VideoLength::Seconds15 => "15s",
            VideoLength::Seconds30 => "30s",
            VideoLength::Minute1 => "1m",
            VideoLength::Minutes3 => "3m",
        }
    }

    /// How long it runs at most.
    pub fn duration(self) -> Duration {
        Duration::from_secs(match self {
            VideoLength::Seconds15 => 15,
            VideoLength::Seconds30 => 30,
            VideoLength::Minute1 => 60,
            VideoLength::Minutes3 => 180,
        })
    }

    /// How long its script runs, as the script template's
    /// `{{target_length}}` says it to the model: about 150 spoken words a
    /// minute, under the length so a slower voice still fits; three
    /// minutes keeps a margin under the 3:00 Shorts and Reels take.
    pub fn target_length(self) -> &'static str {
        match self {
            VideoLength::Seconds15 => "about 30 to 38 words (12 to 15 seconds spoken)",
            VideoLength::Seconds30 => "about 60 to 75 words (25 to 30 seconds spoken)",
            VideoLength::Minute1 => "about 130 to 150 words (50 to 60 seconds spoken)",
            VideoLength::Minutes3 => {
                "about 360 to 400 words (2 minutes 25 seconds to 2 minutes 40 seconds spoken)"
            }
        }
    }

    /// How long an ad's script runs: the length less `AD_TAIL`, so that
    /// the end card's tail fits inside the length.
    pub fn ad_target_length(self) -> &'static str {
        match self {
            VideoLength::Seconds15 => "about 26 to 32 words (10 to 13 seconds spoken)",
            VideoLength::Seconds30 => "about 58 to 70 words (23 to 28 seconds spoken)",
            VideoLength::Minute1 => "about 125 to 145 words (50 to 58 seconds spoken)",
            VideoLength::Minutes3 => {
                "about 355 to 395 words (2 minutes 22 seconds to 2 minutes 38 seconds spoken)"
            }
        }
    }
}

impl VideoLength {
    /// The seconds `target_length` says, or `ad_target_length` for an ad.
    pub fn target_range(self, ad: bool) -> TargetRange {
        match (self, ad) {
            (VideoLength::Seconds15, false) => TargetRange::seconds(12, 15),
            (VideoLength::Seconds15, true) => TargetRange::seconds(10, 13),
            (VideoLength::Seconds30, false) => TargetRange::seconds(25, 30),
            (VideoLength::Seconds30, true) => TargetRange::seconds(23, 28),
            (VideoLength::Minute1, false) => TargetRange::seconds(50, 60),
            (VideoLength::Minute1, true) => TargetRange::seconds(50, 58),
            (VideoLength::Minutes3, false) => TargetRange::seconds(145, 160),
            (VideoLength::Minutes3, true) => TargetRange::seconds(142, 158),
        }
    }
}

impl fmt::Display for VideoLength {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown video length: {0}")]
pub struct UnknownVideoLength(pub String);

impl FromStr for VideoLength {
    type Err = UnknownVideoLength;

    fn from_str(code: &str) -> Result<Self, Self::Err> {
        VideoLength::ALL
            .into_iter()
            .find(|length| length.code() == code)
            .ok_or_else(|| UnknownVideoLength(code.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_target_range_is_the_one_its_text_asks_the_writer_for() {
        let mut targets = Vec::new();
        for format in VideoFormat::ALL {
            targets.push((format.target_length(), format.target_range(false)));
            targets.push((format.ad_target_length(), format.target_range(true)));
        }
        for length in VideoLength::ALL {
            targets.push((length.target_length(), length.target_range(false)));
            targets.push((length.ad_target_length(), length.target_range(true)));
        }
        for (text, range) in targets {
            let words = text.trim_start_matches("about ").replace(',', "");
            let least: u64 = words.split(' ').next().unwrap().parse().unwrap();
            // At 150 words a minute, within the two seconds the texts
            // round by.
            for (words, says) in [(least, range.from), (most_words(text), range.to)] {
                let says = says.as_secs();
                assert!((words * 60 / 150).abs_diff(says) <= 2, "{text}: {says} s");
            }
        }
    }

    #[test]
    fn codes_round_trip() {
        for format in VideoFormat::ALL {
            assert_eq!(format.code().parse::<VideoFormat>(), Ok(format));
        }
        assert!("reel".parse::<VideoFormat>().is_err());
    }

    #[test]
    fn a_short_is_vertical_and_a_long_video_landscape() {
        assert_eq!(VideoFormat::Short.aspect(), AspectRatio::Vertical);
        assert_eq!(VideoFormat::Long.aspect(), AspectRatio::Landscape);
    }

    #[test]
    fn a_short_script_runs_under_a_minute_and_a_long_one_minutes() {
        assert!(VideoFormat::Short.target_length().contains("60 seconds"));
        assert!(VideoFormat::Long.target_length().contains("10 minutes"));
        assert!(VideoFormat::Short.frame_shape().contains("9:16"));
        assert!(VideoFormat::Long.frame_shape().contains("16:9"));
    }

    #[test]
    fn a_short_and_a_long_script_are_built_differently() {
        let short = VideoFormat::Short.script_shape();
        for part in [
            "Open inside the story",
            "Short sentences first",
            "One idea",
            "A turn",
            "lands",
        ] {
            assert!(short.contains(part), "{part}");
        }
        let long = VideoFormat::Long.script_shape();
        for part in [
            "A promise",
            "opens the next one",
            "one to two minutes",
            "A payoff",
        ] {
            assert!(long.contains(part), "{part}");
        }
        assert!(!long.contains("One idea"));
        assert!(!long.contains("Short sentences first"));
    }

    #[test]
    fn a_short_changes_the_picture_faster_in_its_first_ten_seconds() {
        let (short, long) = (
            VideoFormat::Short.scene_pace(),
            VideoFormat::Long.scene_pace(),
        );
        assert!(short.contains("every 2 to 4 seconds"));
        assert!(short.contains("what the first words say"));
        assert!(!long.contains("2 to 4"));
        for pace in [short, long] {
            assert!(pace.contains("about every 4 to 8 seconds of narration"));
        }
    }

    #[test]
    fn lengths_round_trip_and_stay_under_three_minutes() {
        for length in VideoLength::ALL {
            assert_eq!(length.code().parse::<VideoLength>(), Ok(length));
            assert!(length.duration() <= Duration::from_secs(180));
        }
        assert!("2m".parse::<VideoLength>().is_err());
        assert!(
            VideoLength::Seconds30
                .target_length()
                .contains("30 seconds")
        );
        // At 150 words a minute, the most words three minutes asks for
        // leave a margin under 3:00 for a slower voice.
        let most_words: u64 = VideoLength::Minutes3
            .target_length()
            .split(" to ")
            .nth(1)
            .and_then(|rest| rest.split(' ').next())
            .and_then(|words| words.parse().ok())
            .unwrap();
        assert!(most_words * 60 / 150 <= 165, "{most_words} words");
    }

    /// The most words a target asks for: the number after " to ".
    fn most_words(target: &str) -> u64 {
        target
            .split(" to ")
            .nth(1)
            .and_then(|rest| rest.split(' ').next())
            .and_then(|words| words.replace(',', "").parse().ok())
            .unwrap()
    }

    #[test]
    fn fifteen_seconds_is_a_length_like_the_others() {
        assert_eq!("15s".parse::<VideoLength>(), Ok(VideoLength::Seconds15));
        assert_eq!(VideoLength::Seconds15.duration(), Duration::from_secs(15));
        assert_eq!(VideoLength::ALL[0], VideoLength::Seconds15);
        assert_eq!(
            VideoLength::Seconds15.target_length(),
            "about 30 to 38 words (12 to 15 seconds spoken)"
        );
    }

    #[test]
    fn no_network_refuses_a_video_of_fifteen_seconds() {
        let fifteen = VideoLength::Seconds15.duration();
        // The only network with a shortest length is Instagram, for Reels.
        assert!(fifteen >= crate::REEL_MIN_DURATION);
        assert!(fifteen <= crate::REEL_MAX_DURATION);
        assert!(fifteen <= crate::TIKTOK_MAX_DURATION);
    }

    #[test]
    fn an_ads_script_leaves_two_seconds_of_its_length_to_the_end_card() {
        assert_eq!(
            VideoLength::Seconds15.ad_target_length(),
            "about 26 to 32 words (10 to 13 seconds spoken)"
        );
        // At 150 words a minute, the most words an ad is asked for end
        // two seconds before the length does, and it asks for fewer than
        // any other video of that length.
        for length in VideoLength::ALL {
            let most = most_words(length.ad_target_length());
            let room = (length.duration() - AD_TAIL).as_secs();
            assert!(most * 60 <= room * 150, "{length}: {most} words");
            assert!(most < most_words(length.target_length()), "{length}");
        }
        for (format, seconds) in [(VideoFormat::Short, 58), (VideoFormat::Long, 598)] {
            let most = most_words(format.ad_target_length());
            assert!(most * 60 <= seconds * 150, "{format}: {most} words");
            assert!(most < most_words(format.target_length()), "{format}");
        }
    }
}
