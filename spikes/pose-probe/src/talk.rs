//! Which mouth shape shows at a moment of the narration: from the word
//! timings, from the loudness, or from both.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Shape {
    Closed,
    Small,
    Wide,
    Round,
}

impl Shape {
    pub fn id(self) -> &'static str {
        match self {
            Shape::Closed => "closed",
            Shape::Small => "small",
            Shape::Wide => "wide",
            Shape::Round => "round",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drive {
    /// Word timings alone: a word's letters say how many times the mouth
    /// opens and into which shape.
    Words,
    /// Loudness alone: the louder, the wider.
    Loudness,
    /// Word timings say when and which shape; loudness closes the mouth in
    /// a quiet stretch and keeps the wide shape for the loud ones.
    Both,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Word {
    pub text: String,
    pub start: f64,
    pub end: f64,
}

/// The mouth changes at most this many times a second, as drawn animation
/// does ("on twos" at 24 frames a second): faster reads as flicker.
pub const STEPS_PER_SECOND: f64 = 12.0;

/// One open shape per group of vowels: `a` opens wide, `o` and `u` round
/// the lips, the others open a little.
pub fn syllables(word: &str) -> Vec<Shape> {
    let mut shapes = Vec::new();
    let mut in_group = false;
    for letter in word.chars().flat_map(char::to_lowercase) {
        let shape = match letter {
            'a' | 'á' | 'à' | 'â' | 'ã' => Some(Shape::Wide),
            'o' | 'ó' | 'ô' | 'õ' | 'u' | 'ú' => Some(Shape::Round),
            'e' | 'é' | 'ê' | 'i' | 'í' | 'y' => Some(Shape::Small),
            _ => None,
        };
        if let (Some(shape), false) = (shape, in_group) {
            shapes.push(shape);
        }
        in_group = shape.is_some();
    }
    if shapes.is_empty() {
        shapes.push(Shape::Small);
    }
    shapes
}

fn by_words(words: &[Word], at: f64) -> Shape {
    let Some(word) = words.iter().find(|word| at >= word.start && at < word.end) else {
        return Shape::Closed;
    };
    let shapes = syllables(&word.text);
    let place = (at - word.start) / (word.end - word.start).max(1e-6) * shapes.len() as f64;
    let shape = shapes[(place as usize).min(shapes.len() - 1)];
    // Open for the vowel, half closed on the way to the next one.
    match (place.fract() < 0.6, shape) {
        (true, shape) => shape,
        (false, Shape::Small) => Shape::Closed,
        (false, _) => Shape::Small,
    }
}

fn by_loudness(level: f32) -> Shape {
    match level {
        level if level < 0.12 => Shape::Closed,
        level if level < 0.5 => Shape::Small,
        _ => Shape::Wide,
    }
}

/// Fewer shapes drawn: with two, every open shape is the small one; with
/// three, the rounded one is.
fn limit(shape: Shape, shapes: u8) -> Shape {
    match (shapes, shape) {
        (..=2, Shape::Wide | Shape::Round) | (3, Shape::Round) => Shape::Small,
        _ => shape,
    }
}

/// The loudness of the narration in steps of a sixtieth of a second, each
/// between 0 and 1 against the loud end (the 95th percentile) of the clip.
pub fn loudness(samples: &[i16], rate: usize) -> Vec<f32> {
    let window = (rate / 60).max(1);
    let mut levels: Vec<f32> = samples
        .chunks(window)
        .map(|chunk| {
            let sum: f64 = chunk.iter().map(|&s| f64::from(s) * f64::from(s)).sum();
            (sum / chunk.len() as f64).sqrt() as f32
        })
        .collect();
    let mut sorted = levels.clone();
    sorted.sort_by(f32::total_cmp);
    let loud = sorted
        .get(sorted.len() * 95 / 100)
        .copied()
        .unwrap_or(0.0)
        .max(1.0);
    for level in &mut levels {
        *level = (*level / loud).min(1.0);
    }
    levels
}

/// The shape at `at` seconds.
pub fn shape_at(drive: Drive, shapes: u8, words: &[Word], levels: &[f32], at: f64) -> Shape {
    let at = ((at * STEPS_PER_SECOND).floor() + 0.5) / STEPS_PER_SECOND;
    // The loudest of the step, so a short syllable is not missed.
    let first = ((at - 0.5 / STEPS_PER_SECOND) * 60.0).max(0.0) as usize;
    let level = levels
        .iter()
        .skip(first)
        .take(5)
        .copied()
        .fold(0.0, f32::max);
    let shape = match drive {
        Drive::Words => by_words(words, at),
        Drive::Loudness => by_loudness(level),
        Drive::Both => match by_words(words, at) {
            Shape::Closed => Shape::Closed,
            _ if level < 0.10 => Shape::Closed,
            Shape::Wide if level < 0.45 => Shape::Small,
            shape => shape,
        },
    };
    limit(shape, shapes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str, start: f64, end: f64) -> Word {
        Word {
            text: text.to_owned(),
            start,
            end,
        }
    }

    #[test]
    fn a_word_opens_the_mouth_once_per_group_of_vowels() {
        assert_eq!(syllables("banana"), [Shape::Wide; 3]);
        assert_eq!(syllables("Rome"), [Shape::Round, Shape::Small]);
        assert_eq!(syllables("queen"), [Shape::Round]);
        assert_eq!(syllables("hmm"), [Shape::Small]);
    }

    #[test]
    fn the_mouth_is_closed_between_words_and_open_inside_them() {
        let words = [word("map", 0.0, 0.5), word("of", 1.0, 1.25)];
        let none = [];
        assert_eq!(shape_at(Drive::Words, 4, &words, &none, 0.1), Shape::Wide);
        assert_eq!(shape_at(Drive::Words, 4, &words, &none, 0.7), Shape::Closed);
        assert_eq!(shape_at(Drive::Words, 4, &words, &none, 1.05), Shape::Round);
        assert_eq!(shape_at(Drive::Words, 3, &words, &none, 1.05), Shape::Small);
        assert_eq!(shape_at(Drive::Words, 2, &words, &none, 0.1), Shape::Small);
    }

    #[test]
    fn loudness_alone_opens_wider_the_louder_it_is() {
        let quiet = vec![0i16; 1600];
        let mut samples = quiet.clone();
        samples.extend(std::iter::repeat_n(3000i16, 1600));
        samples.extend(std::iter::repeat_n(12000i16, 1600));
        let levels = loudness(&samples, 16000);
        assert_eq!(
            shape_at(Drive::Loudness, 3, &[], &levels, 0.04),
            Shape::Closed
        );
        assert_eq!(
            shape_at(Drive::Loudness, 3, &[], &levels, 0.13),
            Shape::Small
        );
        assert_eq!(
            shape_at(Drive::Loudness, 3, &[], &levels, 0.26),
            Shape::Wide
        );
    }

    #[test]
    fn with_both_a_quiet_stretch_inside_a_word_closes_the_mouth() {
        let words = [word("banana", 0.0, 0.3)];
        let mut samples = vec![12000i16; 1600];
        samples.extend(vec![0i16; 3200]);
        let levels = loudness(&samples, 16000);
        assert_eq!(shape_at(Drive::Both, 4, &words, &levels, 0.02), Shape::Wide);
        assert_eq!(
            shape_at(Drive::Both, 4, &words, &levels, 0.2),
            Shape::Closed
        );
    }

    #[test]
    fn the_shape_holds_for_a_whole_step() {
        let words = [word("a", 0.0, 0.05)];
        let first = shape_at(Drive::Words, 4, &words, &[], 0.0);
        assert_eq!(first, shape_at(Drive::Words, 4, &words, &[], 0.08));
    }
}
