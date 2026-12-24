//! Why a page is refused, in words the model that wrote it can act on.

use std::fmt;

use crate::filmer::fonts::FONTS;

/// How much of a page's own text a reason repeats.
const QUOTED: usize = 60;

/// One thing in a page that Bardo does not let through. The text it quotes
/// is the page's, so it is data wherever it goes.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Refusal {
    /// More characters than a page may have.
    TooLong {
        characters: usize,
    },
    TooManyElements {
        elements: usize,
    },
    /// Elements or brackets inside one another beyond any use.
    TooDeep,
    /// Not the page Bardo would write: it reads one way and, written out,
    /// another.
    Unstable,
    Element(String),
    Attribute {
        element: String,
        attribute: String,
    },
    AttributeValue {
        attribute: String,
        value: String,
    },
    /// An `@` rule other than `@keyframes`.
    AtRule(String),
    Property(String),
    Function(String),
    Selector(String),
    /// CSS that breaks the language's own rules.
    BrokenCss(String),
    /// `url()` that names anything but a shape of the page.
    Address(String),
    /// Text written by a style.
    Content,
    /// A list's mark that is not one of the plain ones.
    Marker,
    /// `!important`.
    Important(String),
    /// A property that holds or starts an animation's clock.
    Clock(String),
    /// A variable that is Bardo's to set.
    OwnVariable(String),
    /// A variable nothing in the page sets.
    UnknownVariable(String),
    /// A word the narration does not have, or, for a page already kept,
    /// one its map does not hold.
    UnknownWord(String),
    /// A property that may not change inside `@keyframes`.
    InKeyframes(String),
    Typeface(String),
    /// A character not every typeface has.
    Character(char),
}

/// `text` short enough to repeat, on one line.
pub(in crate::filmer) fn quoted(text: &str) -> String {
    let mut short: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(QUOTED)
        .collect();
    if text.chars().count() > QUOTED {
        short.push('…');
    }
    short
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refusal::TooLong { characters } => write!(
                f,
                "the page has {characters} characters; at most {} are allowed",
                super::MAX_CHARACTERS
            ),
            Refusal::TooManyElements { elements } => write!(
                f,
                "the page has {elements} elements; at most {} are allowed",
                super::MAX_ELEMENTS
            ),
            Refusal::TooDeep => write!(
                f,
                "elements or brackets are nested more than {} deep",
                super::MAX_DEPTH
            ),
            Refusal::Unstable => write!(
                f,
                "the elements are nested in a way HTML does not allow, such as a block inside a paragraph or text loose in a table"
            ),
            Refusal::Element(name) => write!(f, "the element <{name}> is not allowed"),
            Refusal::Attribute { element, attribute } => {
                write!(f, "the attribute {attribute} on <{element}> is not allowed")
            }
            Refusal::AttributeValue { attribute, value } => {
                write!(f, "the attribute {attribute} may not hold \"{value}\"")
            }
            Refusal::AtRule(name) => {
                write!(f, "@{name} is not allowed; @keyframes is the only at-rule")
            }
            Refusal::Property(name) => write!(f, "the CSS property {name} is not allowed"),
            Refusal::Function(name) => write!(f, "the CSS function {name}() is not allowed"),
            Refusal::Selector(text) => write!(f, "the selector \"{text}\" is not allowed"),
            Refusal::BrokenCss(text) => write!(f, "this CSS cannot be read: \"{text}\""),
            Refusal::Address(text) => write!(
                f,
                "url({text}) is not allowed; url() may only name a shape of the page, as url(#id)"
            ),
            Refusal::Marker => f.write_str(
                "list-style may only be none, disc, circle, square or decimal, with inside or outside",
            ),
            Refusal::Content => write!(f, "the CSS property content may only be empty (\"\")"),
            Refusal::Important(name) => write!(f, "!important is not allowed (on {name})"),
            Refusal::Clock(name) => write!(
                f,
                "{name} is not allowed: the filmer holds and moves every animation"
            ),
            Refusal::OwnVariable(name) => {
                write!(f, "{name} is set by the filmer; the page may only read it")
            }
            Refusal::UnknownVariable(name) => {
                write!(f, "var({name}) names a variable nothing sets")
            }
            Refusal::UnknownWord(name) => {
                write!(f, "var({name}) names a word the narration does not have")
            }
            Refusal::InKeyframes(name) => {
                write!(f, "{name} may not change inside @keyframes")
            }
            Refusal::Typeface(name) => {
                let mut families: Vec<&str> = FONTS.iter().map(|font| font.family).collect();
                families.dedup();
                write!(
                    f,
                    "the typeface \"{name}\" is not allowed; use one of {}, with no other after it",
                    families.join(", ")
                )
            }
            Refusal::Character(c) => write!(
                f,
                "the character \"{c}\" (U+{:04X}) is missing from a typeface; draw it as a shape",
                u32::from(*c)
            ),
        }
    }
}
