//! The typefaces a page may name, given inside the page as data.

use std::fmt::Write as _;
use std::sync::OnceLock;

use base64::Engine as _;

/// A font file: its family, its weight and its bytes.
pub struct FontFile {
    pub family: &'static str,
    pub weight: u32,
    pub bytes: &'static [u8],
}

/// The families the page contract names. All under the SIL Open Font
/// License, whose text sits beside the files. Barlow and JetBrains Mono are
/// the interface's too: `bardo-ui` embeds the same files.
pub static FONTS: [FontFile; 6] = [
    FontFile {
        family: "Anton",
        weight: 400,
        bytes: include_bytes!("../../fonts/Anton-Regular.ttf"),
    },
    FontFile {
        family: "Poppins",
        weight: 700,
        bytes: include_bytes!("../../fonts/Poppins-Bold.ttf"),
    },
    FontFile {
        family: "Barlow",
        weight: 400,
        bytes: include_bytes!("../../fonts/Barlow-Regular.ttf"),
    },
    FontFile {
        family: "Barlow",
        weight: 600,
        bytes: include_bytes!("../../fonts/Barlow-SemiBold.ttf"),
    },
    FontFile {
        family: "JetBrains Mono",
        weight: 400,
        bytes: include_bytes!("../../fonts/JetBrainsMono-Regular.ttf"),
    },
    FontFile {
        family: "JetBrains Mono",
        weight: 700,
        bytes: include_bytes!("../../fonts/JetBrainsMono-Bold.ttf"),
    },
];

/// Letters the composed scenes draw that Barlow or JetBrains Mono lacks.
const MISSING: &str = "ĔĕĬĿŎ";

/// Signs and letters beyond the composed scenes' that all six files have.
const ALSO: &str = "ȘșȚț‹›†‡‰™−√∞≈≠≤≥π∑∏∆∂∫℮ℓ₽ƒ⁄";

/// Whether every typeface a page may name has a glyph for `c`: the letters
/// and signs of composed scenes ([`bardo_domain::is_drawable`]), but for
/// five, and some more. A test holds the list to the files.
pub fn draws(c: char) -> bool {
    (bardo_domain::is_drawable(c) && !MISSING.contains(c)) || ALSO.contains(c)
}

/// `@font-face` for every file, as data inside the page.
pub fn faces() -> &'static str {
    static FACES: OnceLock<String> = OnceLock::new();
    FACES.get_or_init(|| {
        let mut style = String::new();
        for font in &FONTS {
            let data = base64::engine::general_purpose::STANDARD.encode(font.bytes);
            let _ = write!(
                style,
                "@font-face{{font-family:'{}';font-weight:{};src:url(data:font/ttf;base64,{data})}}",
                font.family, font.weight
            );
        }
        style
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use harfrust::{Buffer, Font, ShapeOptions, ShaperFont};

    fn has(font: &Font, c: char) -> bool {
        let mut buffer = Buffer::new();
        buffer.push_str(&c.to_string());
        buffer.guess_segment_properties();
        harfrust::shape(&ShaperFont::new(font), &mut buffer, ShapeOptions::new())
            .expect("a character is shaped");
        buffer.glyph_infos().iter().all(|glyph| glyph.glyph_id != 0)
    }

    #[test]
    fn every_typeface_draws_every_character_a_page_may_hold() {
        let all: Vec<char> = (0x21u32..=0x2fff)
            .filter_map(char::from_u32)
            .filter(|c| draws(*c))
            .collect();
        assert!(all.len() > 300, "{}", all.len());
        for font in &FONTS {
            let file = Font::new(font.bytes, 0).expect("the font reads");
            let missing: String = all.iter().filter(|c| !has(&file, **c)).collect();
            assert_eq!(missing, "", "{} {}", font.family, font.weight);
        }
    }
}
