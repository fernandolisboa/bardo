//! The typefaces a page may name, given inside the page as data.

use std::sync::OnceLock;

use base64::Engine as _;

/// A font file: its family, its weight and its bytes.
pub struct FontFile {
    pub family: &'static str,
    pub weight: u32,
    pub bytes: &'static [u8],
}

/// The families the page contract names: the faces of every type pair of
/// the graphics ([`bardo_domain::TypePair`]), Barlow and JetBrains Mono.
/// All under the SIL Open Font License, whose text sits beside the files.
/// Barlow and JetBrains Mono are the interface's too: `bardo-ui` embeds the
/// same files.
pub static FONTS: [FontFile; 10] = [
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
        family: "Inter",
        weight: 800,
        bytes: include_bytes!("../../fonts/Inter-ExtraBold.ttf"),
    },
    FontFile {
        family: "Inter",
        weight: 600,
        bytes: include_bytes!("../../fonts/Inter-SemiBold.ttf"),
    },
    FontFile {
        family: "Abril Fatface",
        weight: 400,
        bytes: include_bytes!("../../fonts/AbrilFatface-Regular.ttf"),
    },
    FontFile {
        family: "Literata",
        weight: 600,
        bytes: include_bytes!("../../fonts/Literata-SemiBold.ttf"),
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

/// Signs and letters beyond the composed scenes' that every family draws.
const ALSO: &str = "ȘșȚț‹›†‡‰™−√∞≈≠≤≥π∑∏∆∂∫℮ℓ₽ƒ⁄";

/// The signs some of the families lack: every one of them draws these with
/// Barlow's, so that no sign falls to a typeface of the computer.
const SIGNS: &str = "π‡‰℮∂∆∏∑√∞∫≈≠≤≥₽ℓ";

/// The families that lack some of [`SIGNS`].
const LACK_SIGNS: [&str; 3] = ["Inter", "Abril Fatface", "Literata"];

/// Whether every typeface a page may name has a glyph for `c`: the letters
/// and signs of composed scenes ([`bardo_domain::is_drawable`]), but for
/// five, and some more. A test holds the list to the files.
pub fn draws(c: char) -> bool {
    (bardo_domain::is_drawable(c) && !MISSING.contains(c)) || ALSO.contains(c)
}

/// The rule that names `font` in a page, with the one of its stand-in for
/// the signs it lacks. Of two faces of one family and weight a browser asks
/// the last first, for the characters of its range alone.
fn rule(font: &FontFile) -> String {
    let face = |bytes: &[u8], range: &str| {
        let data = base64::engine::general_purpose::STANDARD.encode(bytes);
        format!(
            "@font-face{{font-family:'{}';font-weight:{};{range}src:url(data:font/ttf;base64,{data})}}",
            font.family, font.weight
        )
    };
    let mut rule = face(font.bytes, "");
    if LACK_SIGNS.contains(&font.family) {
        let signs = FONTS
            .iter()
            .find(|other| other.family == "Barlow" && other.weight == 600)
            .expect("Barlow is there");
        let range: Vec<String> = SIGNS
            .chars()
            .map(|sign| format!("U+{:X}", u32::from(sign)))
            .collect();
        rule.push_str(&face(
            signs.bytes,
            &format!("unicode-range:{};", range.join(",")),
        ));
    }
    rule
}

/// `@font-face` for every file of a family `page` names, as data inside
/// the page: ten files in every page would only slow its tabs.
pub fn faces(page: &str) -> String {
    static FACES: OnceLock<Vec<String>> = OnceLock::new();
    let faces = FACES.get_or_init(|| FONTS.iter().map(rule).collect());
    // A family is matched whatever its case, as a style sheet does.
    let page = page.to_lowercase();
    FONTS
        .iter()
        .zip(faces)
        .filter(|(font, _)| page.contains(&font.family.to_lowercase()))
        .map(|(_, face)| face.as_str())
        .collect()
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
            // What it lacks is drawn with the stand-in's.
            assert!(
                missing.is_empty()
                    || (LACK_SIGNS.contains(&font.family)
                        && missing.chars().all(|c| SIGNS.contains(c))),
                "{} {}: {missing}",
                font.family,
                font.weight
            );
        }
    }
}
