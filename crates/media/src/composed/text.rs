//! Text of composed scenes: shaped by harfrust (a Rust port of HarfBuzz,
//! so kerning and accents come out as HarfBuzz sets them), measured in
//! pixels, broken into lines at spaces and fitted to a box. Each drawing
//! thread keeps its own [`Shaper`]; a string is shaped once per clip.

use std::collections::HashMap;
use std::sync::Arc;

use bardo_domain::TypePair;
use harfrust::{Buffer, Font, ShapeOptions, ShaperFont};

/// Which face of the type pair a text is set in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Face {
    /// Titles and big numbers.
    Display,
    /// Labels and lines.
    Text,
}

impl Face {
    pub const ALL: [Face; 2] = [Face::Display, Face::Text];

    /// The font file the face is in for `pair`.
    pub fn bytes(self, pair: TypePair) -> &'static [u8] {
        match (pair, self) {
            (TypePair::Poster, Face::Display) => {
                include_bytes!("../../fonts/Anton-Regular.ttf")
            }
            (TypePair::Poster, Face::Text) => include_bytes!("../../fonts/Poppins-Bold.ttf"),
            (TypePair::Clean, Face::Display) => {
                include_bytes!("../../fonts/Inter-ExtraBold.ttf")
            }
            (TypePair::Clean, Face::Text) => include_bytes!("../../fonts/Inter-SemiBold.ttf"),
            (TypePair::Editorial, Face::Display) => {
                include_bytes!("../../fonts/AbrilFatface-Regular.ttf")
            }
            (TypePair::Editorial, Face::Text) => {
                include_bytes!("../../fonts/Literata-SemiBold.ttf")
            }
            // The two files custom scenes and the interface draw in.
            (TypePair::Technical, Face::Display) => {
                include_bytes!("../../fonts/JetBrainsMono-Bold.ttf")
            }
            (TypePair::Technical, Face::Text) => {
                include_bytes!("../../fonts/JetBrainsMono-Regular.ttf")
            }
        }
    }

    /// From a line's top to its baseline, in ems: the letters' tops with
    /// room for an accent above a capital.
    pub fn ascent(self, pair: TypePair) -> f32 {
        match (pair, self) {
            (TypePair::Poster, Face::Display) => 1.0,
            (TypePair::Poster, Face::Text) => 0.95,
            (TypePair::Clean, Face::Display | Face::Text) => 0.96,
            (TypePair::Editorial, Face::Display) => 0.92,
            (TypePair::Editorial, Face::Text) => 0.95,
            (TypePair::Technical, Face::Display | Face::Text) => 0.97,
        }
    }

    /// From one line's baseline to the next, in ems.
    pub fn line_height(self, pair: TypePair) -> f32 {
        match (pair, self) {
            (TypePair::Poster, Face::Display) => 1.18,
            (TypePair::Poster, Face::Text) => 1.3,
            (TypePair::Clean, Face::Display) => 1.18,
            (TypePair::Clean, Face::Text) => 1.3,
            (TypePair::Editorial, Face::Display) => 1.18,
            (TypePair::Editorial, Face::Text) => 1.3,
            (TypePair::Technical, Face::Display) => 1.2,
            (TypePair::Technical, Face::Text) => 1.3,
        }
    }

    /// How far under a rule's floor the face may go. The floors are
    /// *Poster*'s, whose display is condensed: a wider face needs a lower
    /// one for the longest text of a field to hold. An ordinary text never
    /// gets near it.
    pub fn floor_share(self, pair: TypePair) -> f32 {
        match (pair, self) {
            (TypePair::Poster, _) => 1.0,
            (TypePair::Clean, Face::Display) => 0.66,
            (TypePair::Editorial, Face::Display) => 0.66,
            (TypePair::Technical, Face::Display) => 0.8,
            (TypePair::Clean | TypePair::Editorial | TypePair::Technical, Face::Text) => 0.9,
        }
    }
}

/// A glyph placed in font units: x from the run's start, y up.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placed {
    pub id: u32,
    pub x: f32,
    pub y: f32,
}

/// A shaped string.
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub glyphs: Vec<Placed>,
    /// The run's width, in font units.
    pub advance: f32,
}

impl Run {
    /// Whether every character found a glyph in the font.
    pub fn complete(&self) -> bool {
        self.glyphs.iter().all(|glyph| glyph.id != 0)
    }
}

/// A type pair's two fonts, shaping with a cache.
pub struct Shaper {
    pair: TypePair,
    fonts: [Font; 2],
    /// Runs by face (display, text) and string.
    cache: [HashMap<String, Arc<Run>>; 2],
    buffer: Option<Buffer>,
    /// Whether a string shaped so far had a letter its font lacks.
    missing_glyph: bool,
}

/// A font file Bardo ships that does not read as a font.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("a font Bardo ships cannot be read")]
pub struct BadFont;

impl Shaper {
    pub fn new(pair: TypePair) -> Result<Shaper, BadFont> {
        let font = |face: Face| Font::new(face.bytes(pair), 0).ok_or(BadFont);
        Ok(Shaper {
            pair,
            fonts: [font(Face::Display)?, font(Face::Text)?],
            cache: [HashMap::new(), HashMap::new()],
            buffer: Some(Buffer::new()),
            missing_glyph: false,
        })
    }

    pub fn pair(&self) -> TypePair {
        self.pair
    }

    pub fn font(&self, face: Face) -> &Font {
        match face {
            Face::Display => &self.fonts[0],
            Face::Text => &self.fonts[1],
        }
    }

    pub fn units_per_em(&self, face: Face) -> f32 {
        f32::from(self.font(face).units_per_em())
    }

    /// `text` shaped in `face`, cached.
    pub fn shape(&mut self, face: Face, text: &str) -> Arc<Run> {
        let slot = match face {
            Face::Display => 0,
            Face::Text => 1,
        };
        if let Some(run) = self.cache[slot].get(text) {
            return run.clone();
        }
        let run = Arc::new(self.shape_uncached(face, text));
        self.missing_glyph |= !run.complete();
        self.cache[slot].insert(text.to_owned(), run.clone());
        run
    }

    /// Whether a string shaped so far had a letter its font lacks: the
    /// drawable set keeps that from happening, and a clip refuses it.
    pub fn missing_glyph(&self) -> bool {
        self.missing_glyph
    }

    fn shape_uncached(&mut self, face: Face, text: &str) -> Run {
        let mut buffer = self.buffer.take().unwrap_or_default();
        buffer.clear();
        buffer.push_str(text);
        buffer.guess_segment_properties();
        let shaper = ShaperFont::new(self.font(face));
        let run = match harfrust::shape(&shaper, &mut buffer, ShapeOptions::new()) {
            Ok(()) => {
                let mut x = 0.0;
                let glyphs = buffer
                    .glyph_infos()
                    .iter()
                    .zip(buffer.glyph_positions())
                    .map(|(info, position)| {
                        let placed = Placed {
                            id: info.glyph_id,
                            x: x + position.x_offset as f32,
                            y: position.y_offset as f32,
                        };
                        x += position.x_advance as f32;
                        placed
                    })
                    .collect();
                Run { glyphs, advance: x }
            }
            Err(_) => Run {
                glyphs: Vec::new(),
                advance: 0.0,
            },
        };
        self.buffer = Some(buffer);
        run
    }

    /// The width in pixels of `text` in `face` at `size`.
    pub fn width(&mut self, face: Face, size: f32, text: &str) -> f32 {
        self.shape(face, text).advance * size / self.units_per_em(face)
    }

    /// Breaks `text` greedily at spaces into lines no wider than `width`
    /// at `size`. A word wider than a line has a line of its own.
    pub fn break_lines(&mut self, face: Face, size: f32, text: &str, width: f32) -> Vec<String> {
        let mut lines: Vec<String> = Vec::new();
        let mut line = String::new();
        for word in text.split(' ').filter(|word| !word.is_empty()) {
            if line.is_empty() {
                line.push_str(word);
                continue;
            }
            let longer = format!("{line} {word}");
            if self.width(face, size, &longer) <= width {
                line = longer;
            } else {
                lines.push(std::mem::take(&mut line));
                line.push_str(word);
            }
        }
        if !line.is_empty() {
            lines.push(line);
        }
        lines
    }

    /// `text` fitted to a box `width` wide of at most `lines` lines: at
    /// `nominal` size if it fits, else the largest size down to `floor`
    /// at which it does. At the floor it is set as it falls; what still
    /// overflows is cut by the room.
    pub fn fit(&mut self, face: Face, text: &str, rule: FitRule, width: f32) -> Fitted {
        let fits = |shaper: &mut Shaper, size: f32| {
            let lines = shaper.break_lines(face, size, text, width);
            let ok = lines.len() <= rule.lines
                && lines
                    .iter()
                    .all(|line| shaper.width(face, size, line) <= width);
            (ok, lines)
        };
        let (ok, lines) = fits(self, rule.nominal);
        if ok {
            return Fitted {
                size: rule.nominal,
                lines,
                fits: true,
            };
        }
        // Widths grow linearly with the size (outlines are not hinted), so
        // the largest size that fits lies between the floor and the
        // nominal: halve the gap a fixed number of times, the same way on
        // every machine.
        let (mut low, mut high) = (rule.floor, rule.nominal);
        let (ok, mut best) = fits(self, low);
        if !ok {
            return Fitted {
                size: rule.floor,
                lines: best,
                fits: false,
            };
        }
        for _ in 0..12 {
            let middle = (low + high) / 2.0;
            let (ok, lines) = fits(self, middle);
            if ok {
                low = middle;
                best = lines;
            } else {
                high = middle;
            }
        }
        Fitted {
            size: low,
            lines: best,
            fits: true,
        }
    }
}

/// How a text is fitted: its size, the smallest it may get and how many
/// lines it may take. Sizes in pixels of a frame 1080 on its short side.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FitRule {
    pub nominal: f32,
    pub floor: f32,
    pub lines: usize,
}

impl FitRule {
    pub const fn new(nominal: f32, floor: f32, lines: usize) -> FitRule {
        FitRule {
            nominal,
            floor,
            lines,
        }
    }

    /// The rule for a frame whose short side is `unit` × 1080.
    pub fn scaled(self, unit: f32) -> FitRule {
        FitRule {
            nominal: self.nominal * unit,
            floor: self.floor * unit,
            lines: self.lines,
        }
    }
}

/// A text set in its box.
#[derive(Debug, Clone, PartialEq)]
pub struct Fitted {
    pub size: f32,
    pub lines: Vec<String>,
    /// False when even the floor did not hold it.
    pub fits: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accented_letters_shape_to_glyphs_and_pairs_kern() {
        let mut shaper = Shaper::new(TypePair::Poster).unwrap();
        let composed = shaper.shape(Face::Text, "ação");
        assert_eq!(composed.glyphs.len(), 4);
        assert!(composed.complete());
        assert!(shaper.shape(Face::Text, "a\u{0303}").complete());
        for text in [
            "Até onde",
            "Júpiter",
            "Ênfase",
            "“naïve”",
            "São João",
            "Œuvre ß",
        ] {
            for face in Face::ALL {
                assert!(shaper.shape(face, text).complete(), "{face:?} {text}");
            }
        }
        // Anton kerns; Poppins Bold has no kerning to apply.
        let pair = shaper.width(Face::Display, 100.0, "AV");
        let apart =
            shaper.width(Face::Display, 100.0, "A") + shaper.width(Face::Display, 100.0, "V");
        assert!(pair < apart, "{pair} {apart}");
    }

    #[test]
    fn lines_break_at_spaces_and_a_long_word_keeps_its_own_line() {
        let mut shaper = Shaper::new(TypePair::Poster).unwrap();
        let word = shaper.width(Face::Text, 40.0, "word");
        let lines = shaper.break_lines(Face::Text, 40.0, "word word word", word * 2.5);
        assert_eq!(lines, ["word word", "word"]);
        let lines = shaper.break_lines(Face::Text, 40.0, "a extraordinarily b", word);
        assert_eq!(lines, ["a", "extraordinarily", "b"]);
    }

    #[test]
    fn text_keeps_its_size_when_it_fits_and_shrinks_to_its_floor() {
        let mut shaper = Shaper::new(TypePair::Poster).unwrap();
        let rule = FitRule::new(60.0, 20.0, 1);
        let short = shaper.fit(Face::Text, "Hi", rule, 1000.0);
        assert_eq!((short.size, short.fits), (60.0, true));
        let text = "A rather long line of text that needs to shrink";
        let fitted = shaper.fit(Face::Text, text, rule, 800.0);
        assert!(fitted.fits && fitted.size < 60.0 && fitted.size > 20.0);
        assert!(shaper.width(Face::Text, fitted.size, text) <= 800.0);
        assert!(shaper.width(Face::Text, fitted.size + 0.5, text) > 800.0);
        let two = shaper.fit(Face::Text, text, FitRule::new(60.0, 20.0, 2), 800.0);
        assert_eq!(two.lines.len(), 2);
        assert!(two.size > fitted.size);
        let never = shaper.fit(Face::Text, text, rule, 50.0);
        assert_eq!((never.size, never.fits), (20.0, false));
    }
}
