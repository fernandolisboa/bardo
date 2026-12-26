//! How long a script runs once it is read aloud, and how that stands
//! against what its video aims at (#853). An estimate from the text, made
//! before the narration is paid for: nothing is held back on it.

use std::time::Duration;

/// Words a narrator says a minute at the ordinary speed, as the target
/// lengths assume ([`crate::VideoFormat::target_length`]).
const WORDS_A_MINUTE: f64 = 150.;

/// Characters a second of a script that puts no spaces between its words.
/// A Chinese character or a kana is about a syllable.
const IDEOGRAMS_A_SECOND: f64 = 5.;
/// Thai, Lao, Burmese and Khmer spell each syllable with several.
const LETTERS_A_SECOND: f64 = 10.;

/// Off its target by this share or more, a script is well outside it.
const WELL_OUTSIDE: f64 = 0.25;

/// How long a script should run, read aloud.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TargetRange {
    pub from: Duration,
    pub to: Duration,
}

/// Where a length stands against its target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LengthFit {
    /// Inside it, or not far enough outside to say so.
    Near,
    /// A quarter or more under its shortest: by how much.
    Short(Duration),
    /// A quarter or more over its longest: by how much.
    Long(Duration),
}

impl TargetRange {
    pub(crate) const fn seconds(from: u64, to: u64) -> Self {
        Self {
            from: Duration::from_secs(from),
            to: Duration::from_secs(to),
        }
    }

    /// `runs` as it is shown: to five seconds, or to one where the target
    /// is so short that five would hide the difference. Never zero
    /// for a script that says something.
    pub fn shown(self, runs: Duration) -> Duration {
        if runs.is_zero() {
            return runs;
        }
        let step = if self.from >= Duration::from_secs(40) {
            5.
        } else {
            1.
        };
        let steps = (runs.as_secs_f64() / step).round().max(1.);
        Duration::from_secs((steps * step) as u64)
    }

    /// Where `runs` stands. By how much is counted from the length as
    /// shown, so that the figures on screen add up.
    pub fn fit(self, runs: Duration) -> LengthFit {
        let shown = self.shown(runs);
        if runs <= self.from.mul_f64(1. - WELL_OUTSIDE) {
            LengthFit::Short(self.from.saturating_sub(shown))
        } else if runs >= self.to.mul_f64(1. + WELL_OUTSIDE) {
            LengthFit::Long(shown.saturating_sub(self.to))
        } else {
            LengthFit::Near
        }
    }
}

/// How long `text` takes to read aloud, by a narrator whose speed preset
/// is `speed` percent.
pub fn spoken_length(text: &str, speed: u8) -> Duration {
    let (mut words, mut ideograms, mut letters) = (0_u32, 0_u32, 0_u32);
    for token in text.split_whitespace() {
        // One token may hold a whole sentence of a language without
        // spaces, and a name in Latin letters in the middle of it.
        let mut in_word = false;
        let mut spaceless = false;
        for c in token.chars() {
            let rate = if is_ideogram(c) {
                &mut ideograms
            } else if is_spaceless_letter(c) {
                &mut letters
            } else {
                if c.is_alphanumeric() && !in_word {
                    words += 1;
                    in_word = true;
                }
                continue;
            };
            *rate += 1;
            spaceless = true;
            in_word = false;
        }
        // A lone dash counts as in the word count beside it.
        if !spaceless && !in_word {
            words += 1;
        }
    }
    let seconds = f64::from(words) * 60. / WORDS_A_MINUTE
        + f64::from(ideograms) / IDEOGRAMS_A_SECOND
        + f64::from(letters) / LETTERS_A_SECOND;
    Duration::from_secs_f64(seconds * 100. / f64::from(speed.max(1)))
}

/// Chinese characters and Japanese kana.
fn is_ideogram(c: char) -> bool {
    matches!(c,
        '\u{3005}'..='\u{3007}'
        | '\u{3041}'..='\u{30ff}'
        | '\u{31f0}'..='\u{31ff}'
        | '\u{3400}'..='\u{4dbf}'
        | '\u{4e00}'..='\u{9fff}'
        | '\u{f900}'..='\u{faff}'
        | '\u{20000}'..='\u{3ffff}')
}

/// Thai, Lao, Burmese and Khmer, their marks included.
fn is_spaceless_letter(c: char) -> bool {
    matches!(c, '\u{0e00}'..='\u{0eff}' | '\u{1000}'..='\u{109f}' | '\u{1780}'..='\u{17ff}')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{VideoFormat, VideoLength};

    fn secs(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    fn words(n: usize) -> String {
        vec!["word"; n].join(" ")
    }

    #[test]
    fn a_script_runs_at_150_words_a_minute_and_at_the_narrators_speed() {
        assert_eq!(spoken_length("", 100), Duration::ZERO);
        assert_eq!(spoken_length(&words(150), 100), secs(60));
        assert_eq!(spoken_length(&words(150), 120), secs(50));
        assert_eq!(spoken_length(&words(150), 75), secs(80));
        assert_eq!(spoken_length("It is well-known, isn't it?", 100), secs(2));
        // As the word count beside it, which a lone dash is part of.
        assert_eq!(spoken_length("one — two\nthree four", 100), secs(2));
    }

    #[test]
    fn a_language_without_spaces_is_counted_by_its_characters() {
        // Twenty kana and kanji, punctuation not counted.
        let japanese = "それは静かな夜だった。誰もが眠っていた。";
        let read = japanese.chars().filter(|c| *c != '。').count() as u32;
        assert_eq!(spoken_length(japanese, 100), secs(1) * read / 5);
        assert_eq!(spoken_length(&"中".repeat(300), 100), secs(60));
        assert_eq!(spoken_length(&"ก".repeat(600), 100), secs(60));
        // A name in Latin letters inside it is a word.
        assert_eq!(
            spoken_length("中中中中中NASA中中中中中", 100),
            Duration::from_millis(2_400)
        );
        // Korean puts spaces between words.
        assert_eq!(
            spoken_length("그날 밤은 조용했다 정말로 그랬다", 100),
            secs(2)
        );
    }

    #[test]
    fn the_scripts_of_the_review_read_as_short() {
        let runs = spoken_length(&words(48), 100);
        let short = VideoFormat::Short.target_range(false);
        assert_eq!(short.shown(runs), secs(20));
        assert_eq!(short.fit(runs), LengthFit::Short(secs(25)));
        let long = VideoFormat::Long.target_range(false);
        assert_eq!(long.fit(runs), LengthFit::Short(secs(460)));
    }

    #[test]
    fn a_quarter_outside_the_target_is_well_outside_and_less_is_near() {
        let target = TargetRange::seconds(40, 60);
        let near = |seconds| target.fit(secs(seconds)) == LengthFit::Near;
        assert_eq!(target.fit(secs(30)), LengthFit::Short(secs(10)));
        assert!(near(31) && near(40) && near(60) && near(74));
        assert_eq!(target.fit(secs(75)), LengthFit::Long(secs(15)));
    }

    #[test]
    fn every_length_a_video_can_have_reads_short_on_target_and_long() {
        let ranges = [false, true].into_iter().flat_map(|ad| {
            VideoFormat::ALL
                .map(|format| format.target_range(ad))
                .into_iter()
                .chain(VideoLength::ALL.map(|length| length.target_range(ad)))
        });
        for range in ranges {
            assert_eq!(range.fit(range.from), LengthFit::Near, "{range:?}");
            assert_eq!(range.fit(range.to), LengthFit::Near, "{range:?}");
            // By how much is never nothing.
            let short = range.fit(range.from.mul_f64(0.75));
            let long = range.fit(range.to.mul_f64(1.25));
            assert!(
                matches!(short, LengthFit::Short(by) if by > Duration::ZERO),
                "{range:?}: {short:?}"
            );
            assert!(
                matches!(long, LengthFit::Long(by) if by > Duration::ZERO),
                "{range:?}: {long:?}"
            );
        }
    }

    #[test]
    fn a_short_target_is_shown_to_the_second() {
        let ad = VideoLength::Seconds15.target_range(true);
        assert_eq!(ad.shown(Duration::from_millis(17_400)), secs(17));
        assert_eq!(ad.shown(Duration::from_millis(200)), secs(1));
        let short = VideoFormat::Short.target_range(false);
        assert_eq!(short.shown(Duration::from_millis(200)), secs(5));
        assert_eq!(short.shown(Duration::ZERO), Duration::ZERO);
    }
}
