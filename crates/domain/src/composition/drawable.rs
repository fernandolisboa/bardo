//! The text rules of a composition (docs/spec/composed-scenes.md § *Text*):
//! NFC, one line, no control or invisible character, and every character
//! in the **drawable set**, the letters and signs every shipped type pair
//! has a glyph for.

use icu_normalizer::ComposingNormalizerBorrowed;

/// The letters of Latin Extended-A (U+0100 to U+017F) that *Poster*'s two
/// fonts (Anton Regular, Poppins Bold) do not both have, measured from
/// their character maps: Esperanto's circumflexed consonants, Maltese
/// and Sámi letters, the ligature ĳ, kra, ŉ and the long s.
const EXTENDED_A_MISSING: &str = "ĈĉĜĝĤĥĦħĲĳĴĵĸŉŊŋŜŝŦŧſ";

/// Signs outside Latin-1 that every type pair draws. The primes (′ ″) the
/// spec first listed are not here: Anton has no glyph for them.
pub const DRAWABLE_SIGNS: &str = "–—‘’‚“”„…•€";

/// Whether `c` is in the drawable set: the printable characters of Basic
/// Latin and Latin-1 Supplement (the soft hyphen, which is invisible, left
/// out), the letters of Latin Extended-A that *Poster*'s fonts both have,
/// and [`DRAWABLE_SIGNS`]. A type pair joins the catalog only if it covers
/// all of it, so the set never shrinks; a test in `bardo-media` holds every
/// type pair to it.
pub fn is_drawable(c: char) -> bool {
    match u32::from(c) {
        0x20..=0x7e => true,
        0xa0..=0xff => c != '\u{ad}',
        0x100..=0x17f => !EXTENDED_A_MISSING.contains(c),
        _ => DRAWABLE_SIGNS.contains(c),
    }
}

/// Every character of the drawable set, in code point order.
pub fn drawable_set() -> impl Iterator<Item = char> {
    (0x20u32..=0x2122)
        .filter_map(char::from_u32)
        .filter(|c| is_drawable(*c))
}

/// Why a text cannot be part of a composition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextRefusal {
    /// Empty once trimmed.
    Empty,
    /// More characters than its field allows, counted after NFC.
    TooLong,
    /// A line break: a field is one line as typed.
    LineBreak,
    /// A control character or an invisible one (zero-width characters,
    /// bidirectional marks and isolates, the soft hyphen).
    Invisible,
    /// More than two combining marks on one letter.
    TooManyMarks,
    /// A character outside the drawable set.
    NotDrawable(char),
}

/// Whether `c` draws nothing and could hide or reorder text: a format
/// character (zero-width spaces and joiners, bidirectional marks,
/// embeddings and isolates, the word joiner and the invisible operators,
/// the byte order mark, the soft hyphen) or a control character.
fn is_invisible(c: char) -> bool {
    c.is_control()
        || matches!(
            u32::from(c),
            0xad | 0x34f
                | 0x61c
                | 0x115f..=0x1160
                | 0x17b4..=0x17b5
                | 0x180b..=0x180f
                | 0x200b..=0x200f
                | 0x202a..=0x202e
                | 0x2060..=0x206f
                | 0x3164
                | 0xfe00..=0xfe0f
                | 0xfeff
                | 0xffa0
                | 0xfff0..=0xfff8
                | 0x1d173..=0x1d17a
                | 0xe0000..=0xe0fff
        )
}

fn is_combining(c: char) -> bool {
    matches!(
        u32::from(c),
        0x300..=0x36f | 0x1ab0..=0x1aff | 0x1dc0..=0x1dff | 0x20d0..=0x20ff | 0xfe20..=0xfe2f
    )
}

fn is_line_break(c: char) -> bool {
    matches!(
        c,
        '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}'
    )
}

/// `text` as a composition keeps it: NFC, trimmed, one line, no invisible
/// character, at most two combining marks on a letter, every character
/// drawable and at most `max` characters. Never cut: a text that breaks a
/// rule is refused whole.
pub fn composition_text(text: &str, max: usize) -> Result<String, TextRefusal> {
    let normalized = ComposingNormalizerBorrowed::new_nfc().normalize(text);
    let trimmed = normalized.trim();
    if trimmed.is_empty() {
        return Err(TextRefusal::Empty);
    }
    if trimmed.chars().any(is_line_break) {
        return Err(TextRefusal::LineBreak);
    }
    if trimmed.chars().any(is_invisible) {
        return Err(TextRefusal::Invisible);
    }
    let mut marks = 0;
    for c in trimmed.chars() {
        marks = if is_combining(c) { marks + 1 } else { 0 };
        if marks > 2 {
            return Err(TextRefusal::TooManyMarks);
        }
    }
    if let Some(c) = trimmed.chars().find(|c| !is_drawable(*c)) {
        return Err(TextRefusal::NotDrawable(c));
    }
    if trimmed.chars().count() > max {
        return Err(TextRefusal::TooLong);
    }
    Ok(trimmed.to_owned())
}
