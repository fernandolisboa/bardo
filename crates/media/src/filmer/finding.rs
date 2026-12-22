//! What the free checks find in a page that was filmed: faults a layout or
//! a picture shows with no model. They are told to the model that looks at
//! the frames and, if they stay, to the user; none refuses the page.

use std::fmt;

use image::RgbImage;
use serde::Deserialize;

use super::read::quoted;

/// One fault. The text in it is the page's own, so it is data wherever it
/// goes.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize)]
#[serde(tag = "kind")]
pub enum Finding {
    /// Text outside the room captions and buttons leave free.
    #[serde(rename = "outside")]
    Outside { text: String },
    #[serde(rename = "over")]
    TextOverText { text: String, other: String },
    /// Text under 34 px as seen.
    #[serde(rename = "small")]
    Small { text: String, pixels: u32 },
    /// An animation that ends in the scene's last 0.3 s or after it.
    #[serde(rename = "late")]
    Late {
        animation: String,
        milliseconds: u64,
    },
    /// Motion that goes on for ever on an element that holds text.
    #[serde(rename = "endless")]
    Endless { animation: String, text: String },
    /// Nothing on screen by 0.5 s.
    #[serde(skip)]
    EmptyStart,
    /// Text drawn in a typeface that is not Bardo's.
    #[serde(skip)]
    Typeface { family: String },
}

impl Finding {
    /// The same with the page's text cut short.
    pub(super) fn short(self) -> Finding {
        let cut = |text: String| quoted(&text);
        match self {
            Finding::Outside { text } => Finding::Outside { text: cut(text) },
            Finding::TextOverText { text, other } => Finding::TextOverText {
                text: cut(text),
                other: cut(other),
            },
            Finding::Small { text, pixels } => Finding::Small {
                text: cut(text),
                pixels,
            },
            Finding::Late {
                animation,
                milliseconds,
            } => Finding::Late {
                animation: cut(animation),
                milliseconds,
            },
            Finding::Endless { animation, text } => Finding::Endless {
                animation: cut(animation),
                text: cut(text),
            },
            Finding::Typeface { family } => Finding::Typeface {
                family: cut(family),
            },
            Finding::EmptyStart => Finding::EmptyStart,
        }
    }
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Finding::Outside { text } => write!(f, "text outside the room: \"{text}\""),
            Finding::TextOverText { text, other } => {
                write!(f, "text over text: \"{text}\" and \"{other}\"")
            }
            Finding::Small { text, pixels } => write!(
                f,
                "text too small: \"{text}\" is {pixels} px high as seen; at least 34 px is needed"
            ),
            Finding::Late {
                animation,
                milliseconds,
            } => write!(
                f,
                "the animation {animation} ends at {:.2} s, after everything should have settled",
                *milliseconds as f64 / 1000.0
            ),
            Finding::Endless { animation, text } => write!(
                f,
                "the animation {animation} never ends on an element that holds text: \"{text}\""
            ),
            Finding::EmptyStart => write!(f, "nothing is on screen by 0.5 s"),
            Finding::Typeface { family } => {
                write!(f, "text is drawn in {family}, a typeface not allowed")
            }
        }
    }
}

/// Whether a frame shows only its ground: one colour or a gradient, which
/// has no edges. Even one short word has thousands of pixels on its edges.
pub(super) fn is_empty(frame: &RgbImage) -> bool {
    const EDGE: u8 = 14;
    let (width, height) = frame.dimensions();
    let differ = |a: &image::Rgb<u8>, b: &image::Rgb<u8>| {
        a.0.iter().zip(b.0).any(|(a, b)| a.abs_diff(b) > EDGE)
    };
    let edges = (1..height)
        .flat_map(|y| (1..width).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let here = frame.get_pixel(x, y);
            differ(here, frame.get_pixel(x - 1, y)) || differ(here, frame.get_pixel(x, y - 1))
        })
        .count();
    // One pixel in five thousand: a dot 120 px across is over it.
    edges as u64 * 5_000 < u64::from(width) * u64::from(height)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    #[test]
    fn a_ground_alone_is_empty_and_a_word_is_not() {
        let flat = RgbImage::from_pixel(1080, 1920, Rgb([14, 20, 36]));
        assert!(is_empty(&flat));
        let gradient = RgbImage::from_fn(1080, 1920, |_, y| Rgb([14, 20, 36 + (y / 12) as u8]));
        assert!(is_empty(&gradient));
        let mut word = flat;
        for (x, y) in (200..320).flat_map(|x| (300..420).map(move |y| (x, y))) {
            word.put_pixel(x, y, Rgb([240, 240, 240]));
        }
        assert!(!is_empty(&word));
    }
}
