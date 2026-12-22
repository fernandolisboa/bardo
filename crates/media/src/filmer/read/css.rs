//! The CSS of a page, read with a real tokenizer into a tree of values,
//! held to the allow-lists and written out again. Whatever is written comes
//! from the tree, never from the page's text, and in one canonical form: a
//! browser cannot read it another way than Bardo did.

use std::collections::BTreeSet;

use cssparser::{ParseError, Parser, ToCss as _, Token};

use super::names;
use super::refusal::{Refusal, quoted};
use super::{Found, MAX_DEPTH};

/// A piece of CSS.
#[derive(Debug, Clone, PartialEq)]
enum Piece {
    Ident(String),
    Hash(String),
    Str(String),
    /// `url(…)` without quotes.
    Url(String),
    /// A number, percentage or dimension, as it is written out.
    Number(String),
    Comma,
    Colon,
    Semicolon,
    Delim(char),
    Space,
    At(String),
    Function(String, Vec<Piece>),
    Round(Vec<Piece>),
    Square,
    Curly(Vec<Piece>),
}

/// Reads `text` into pieces; the first thing that breaks the language's
/// own rules ends it. Comments go, with a space in their place.
fn pieces(text: &str) -> Result<Vec<Piece>, Refusal> {
    let mut parser = Parser::new(text);
    level(&mut parser, 0)
}

fn level(parser: &mut Parser<'_>, depth: usize) -> Result<Vec<Piece>, Refusal> {
    if depth > MAX_DEPTH {
        return Err(Refusal::TooDeep);
    }
    let mut found = Vec::new();
    // Every error here is the end of the block: a token that is itself an
    // error is given back as a token.
    while let Ok(token) = parser.next_including_whitespace_and_comments() {
        let token = token.clone();
        let nested = |parser: &mut Parser<'_>| {
            // Kept apart from the parser's own result, which is an error
            // for a block left before its end.
            let mut inside = Err(Refusal::TooDeep);
            let _ = parser.parse_nested_block(|inner| {
                inside = level(inner, depth + 1);
                Ok::<_, ParseError<()>>(())
            });
            inside
        };
        found.push(match token {
            Token::Ident(name) => Piece::Ident(name.to_string()),
            Token::Hash(name) | Token::IDHash(name) => Piece::Hash(name.to_string()),
            Token::QuotedString(text) => Piece::Str(text.to_string()),
            Token::UnquotedUrl(address) => Piece::Url(address.to_string()),
            Token::Number { .. } | Token::Percentage { .. } | Token::Dimension { .. } => {
                Piece::Number(token.to_css_string())
            }
            Token::Comma => Piece::Comma,
            Token::Colon => Piece::Colon,
            Token::Semicolon => Piece::Semicolon,
            Token::Delim(sign) => Piece::Delim(sign),
            Token::WhiteSpace(_) | Token::Comment(_) => Piece::Space,
            Token::AtKeyword(name) => Piece::At(name.to_string()),
            Token::Function(name) => Piece::Function(name.to_string(), nested(parser)?),
            Token::ParenthesisBlock => Piece::Round(nested(parser)?),
            Token::SquareBracketBlock => {
                nested(parser)?;
                Piece::Square
            }
            Token::CurlyBracketBlock => Piece::Curly(nested(parser)?),
            Token::IncludeMatch
            | Token::DashMatch
            | Token::PrefixMatch
            | Token::SuffixMatch
            | Token::SubstringMatch
            | Token::CDO
            | Token::CDC
            | Token::BadUrl(_)
            | Token::BadString(_)
            | Token::CloseParenthesis
            | Token::CloseSquareBracket
            | Token::CloseCurlyBracket => {
                return Err(Refusal::BrokenCss(quoted(&token.to_css_string())));
            }
        });
    }
    Ok(found)
}

/// Where a declaration stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    Rule,
    Keyframe,
}

/// The sheet of a `<style>`, written out again.
pub(super) fn sheet(text: &str, found: &mut Found) -> String {
    let pieces = match pieces(text) {
        Ok(pieces) => pieces,
        Err(refusal) => {
            found.refuse(refusal);
            return String::new();
        }
    };
    let mut written = String::new();
    let mut prelude: Vec<Piece> = Vec::new();
    for piece in pieces {
        match piece {
            Piece::Curly(body) => {
                let prelude = std::mem::take(&mut prelude);
                let rule = match first(&prelude) {
                    Some(Piece::At(name)) => at_rule(name, &prelude, &body, found),
                    _ => rule(&prelude, &body, found),
                };
                written.push_str(&rule);
                written.push('\n');
            }
            Piece::Semicolon if matches!(first(&prelude), Some(Piece::At(_))) => {
                if let Some(Piece::At(name)) = first(&prelude) {
                    found.refuse(Refusal::AtRule(quoted(name)));
                }
                prelude.clear();
            }
            piece => prelude.push(piece),
        }
    }
    if let Some(piece) = first(&prelude) {
        found.refuse(match piece {
            Piece::At(name) => Refusal::AtRule(quoted(name)),
            _ => Refusal::BrokenCss(quoted(&plain(&prelude))),
        });
    }
    written
}

/// The declarations of a `style` attribute, written out again.
pub(super) fn attribute(text: &str, found: &mut Found) -> String {
    match pieces(text) {
        Ok(pieces) => declarations(&pieces, Place::Rule, found),
        Err(refusal) => {
            found.refuse(refusal);
            String::new()
        }
    }
}

/// The value of an SVG attribute that is a CSS property, written out again.
pub(super) fn presentation(name: &str, text: &str, found: &mut Found) -> String {
    match pieces(text) {
        Ok(pieces) => value_of(name, &pieces, found),
        Err(refusal) => {
            found.refuse(refusal);
            String::new()
        }
    }
}

fn first(pieces: &[Piece]) -> Option<&Piece> {
    pieces.iter().find(|piece| **piece != Piece::Space)
}

fn trimmed(mut pieces: &[Piece]) -> &[Piece] {
    while let [Piece::Space, rest @ ..] = pieces {
        pieces = rest;
    }
    while let [rest @ .., Piece::Space] = pieces {
        pieces = rest;
    }
    pieces
}

fn at_rule(name: &str, prelude: &[Piece], body: &[Piece], found: &mut Found) -> String {
    if !name.eq_ignore_ascii_case("keyframes") {
        found.refuse(Refusal::AtRule(quoted(name)));
        return String::new();
    }
    let named: Vec<&Piece> = prelude
        .iter()
        .filter(|piece| **piece != Piece::Space)
        .skip(1)
        .collect();
    let [Piece::Ident(animation)] = named[..] else {
        found.refuse(Refusal::BrokenCss(quoted(&plain(prelude))));
        return String::new();
    };
    let mut written = format!("@keyframes {}{{", ident(animation));
    let mut at: Vec<Piece> = Vec::new();
    for piece in body {
        let Piece::Curly(inside) = piece else {
            at.push(piece.clone());
            continue;
        };
        let at = std::mem::take(&mut at);
        let Some(stops) = stops(&at) else {
            found.refuse(Refusal::Selector(quoted(&plain(&at))));
            continue;
        };
        written.push_str(&format!(
            "{stops}{{{}}}",
            declarations(inside, Place::Keyframe, found)
        ));
    }
    if first(&at).is_some() {
        found.refuse(Refusal::BrokenCss(quoted(&plain(&at))));
    }
    written.push('}');
    written
}

/// `from`, `to` and percentages, by commas.
fn stops(pieces: &[Piece]) -> Option<String> {
    let mut stops = Vec::new();
    for part in pieces.split(|piece| *piece == Piece::Comma) {
        stops.push(match trimmed(part) {
            [Piece::Ident(name)] if name.eq_ignore_ascii_case("from") => "from".to_owned(),
            [Piece::Ident(name)] if name.eq_ignore_ascii_case("to") => "to".to_owned(),
            [Piece::Number(text)] if text.ends_with('%') => text.clone(),
            _ => return None,
        });
    }
    Some(stops.join(","))
}

fn rule(prelude: &[Piece], body: &[Piece], found: &mut Found) -> String {
    let mut selectors = Vec::new();
    for part in prelude.split(|piece| *piece == Piece::Comma) {
        match selector(trimmed(part)) {
            Some(written) => selectors.push(written),
            None => found.refuse(Refusal::Selector(quoted(&plain(prelude)))),
        }
    }
    let body = declarations(body, Place::Rule, found);
    format!("{}{{{body}}}", selectors.join(","))
}

/// One selector of the few kinds a page needs, or none.
fn selector(pieces: &[Piece]) -> Option<String> {
    let mut written = String::new();
    // Whether the next piece starts a new compound, and may be a name.
    let mut fresh = true;
    let mut rest = pieces;
    loop {
        rest = match rest {
            [] => break,
            [Piece::Ident(name), rest @ ..] if fresh => {
                let known = names::HTML
                    .iter()
                    .chain(names::SVG)
                    .find(|known| known.eq_ignore_ascii_case(name))?;
                written.push_str(known);
                fresh = false;
                rest
            }
            [Piece::Delim('*'), rest @ ..] if fresh => {
                written.push('*');
                fresh = false;
                rest
            }
            [Piece::Delim('.'), Piece::Ident(name), rest @ ..] => {
                written.push('.');
                written.push_str(&ident(name));
                fresh = false;
                rest
            }
            [Piece::Hash(name), rest @ ..] => {
                written.push('#');
                written.push_str(&ident(name));
                fresh = false;
                rest
            }
            [Piece::Colon, Piece::Colon, Piece::Ident(name), rest @ ..]
            | [Piece::Colon, Piece::Ident(name), rest @ ..]
                if ["before", "after"]
                    .iter()
                    .any(|known| known.eq_ignore_ascii_case(name)) =>
            {
                // A pseudo-element ends its selector.
                if !rest.is_empty() {
                    return None;
                }
                written.push_str("::");
                written.push_str(&name.to_ascii_lowercase());
                fresh = false;
                rest
            }
            [Piece::Colon, Piece::Ident(name), rest @ ..] => {
                let name = name.to_ascii_lowercase();
                if !names::PSEUDO_CLASSES.contains(&name.as_str()) {
                    return None;
                }
                written.push(':');
                written.push_str(&name);
                fresh = false;
                rest
            }
            [Piece::Colon, Piece::Function(name, inside), rest @ ..] => {
                let name = name.to_ascii_lowercase();
                if !names::NTH_CLASSES.contains(&name.as_str()) {
                    return None;
                }
                written.push_str(&format!(":{name}({})", nth(inside)?));
                fresh = false;
                rest
            }
            // What joins two compounds, with any space around it.
            [Piece::Space | Piece::Delim('>' | '+' | '~'), ..] if !fresh => {
                let mut join = ' ';
                let mut after = rest;
                while let [piece @ (Piece::Space | Piece::Delim(_)), more @ ..] = after {
                    if let Piece::Delim(sign) = piece {
                        if !matches!(sign, '>' | '+' | '~') {
                            break;
                        }
                        if join != ' ' {
                            return None;
                        }
                        join = *sign;
                    }
                    after = more;
                }
                written.push(join);
                fresh = true;
                after
            }
            _ => return None,
        };
    }
    (!fresh).then_some(written)
}

/// The place inside `:nth-child()`: `odd`, `even`, `3`, `2n+1`.
fn nth(pieces: &[Piece]) -> Option<String> {
    let mut parts = Vec::new();
    for piece in pieces {
        parts.push(match piece {
            Piece::Space => continue,
            Piece::Number(text) => text.to_ascii_lowercase(),
            Piece::Delim(sign @ ('+' | '-')) => sign.to_string(),
            Piece::Ident(name) => name.to_ascii_lowercase(),
            _ => return None,
        });
    }
    let written = parts.join(" ");
    let plain = written
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, 'n' | '+' | '-' | ' '));
    (!written.is_empty() && (plain || written == "odd" || written == "even")).then_some(written)
}

fn declarations(pieces: &[Piece], place: Place, found: &mut Found) -> String {
    let mut written = Vec::new();
    for part in pieces.split(|piece| *piece == Piece::Semicolon) {
        let part = trimmed(part);
        if part.is_empty() {
            continue;
        }
        let [Piece::Ident(name), rest @ ..] = part else {
            found.refuse(Refusal::BrokenCss(quoted(&plain(part))));
            continue;
        };
        let [Piece::Colon, value @ ..] = trimmed(rest) else {
            found.refuse(Refusal::BrokenCss(quoted(&plain(part))));
            continue;
        };
        if let Some(text) = declaration(name, trimmed(value), place, found) {
            written.push(text);
        }
    }
    written.join(";")
}

fn declaration(name: &str, value: &[Piece], place: Place, found: &mut Found) -> Option<String> {
    if value.contains(&Piece::Delim('!')) {
        found.refuse(Refusal::Important(quoted(name)));
        return None;
    }
    if name.starts_with("--") {
        if place == Place::Keyframe {
            found.refuse(Refusal::InKeyframes(quoted(name)));
            return None;
        }
        if reserved(name) {
            found.refuse(Refusal::OwnVariable(quoted(name)));
            return None;
        }
        found.set.insert(name.to_owned());
        return Some(format!("{}:{}", ident(name), value_of("--", value, found)));
    }
    let name = name.to_ascii_lowercase();
    if name == "animation-play-state" {
        found.refuse(Refusal::Clock(name));
        return None;
    }
    if !names::PROPERTIES.contains(&name.as_str()) {
        found.refuse(Refusal::Property(quoted(&name)));
        return None;
    }
    if place == Place::Keyframe
        && (name == "display"
            || name == "content"
            || (name.starts_with("animation") && name != "animation-timing-function"))
    {
        found.refuse(Refusal::InKeyframes(name));
        return None;
    }
    Some(format!("{name}:{}", value_of(&name, value, found)))
}

/// Whether a variable is Bardo's to set: a word's time, the scene's end or
/// a colour of the graphics. Every spelling that looks like a word is.
fn reserved(name: &str) -> bool {
    word_digits(name).is_some() || name == "--end" || super::COLOURS.contains(&name)
}

/// The digits of `--w12`.
fn word_digits(name: &str) -> Option<&str> {
    let digits = name.strip_prefix("--w")?;
    (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())).then_some(digits)
}

/// A property's value, held to what that property may hold.
fn value_of(property: &str, pieces: &[Piece], found: &mut Found) -> String {
    if property == "content" {
        let written = match &pieces
            .iter()
            .filter(|p| **p != Piece::Space)
            .collect::<Vec<_>>()[..]
        {
            [Piece::Str(text)] if text.is_empty() => "\"\"",
            [Piece::Ident(word)] if word.eq_ignore_ascii_case("none") => "none",
            [Piece::Ident(word)] if word.eq_ignore_ascii_case("normal") => "normal",
            _ => {
                found.refuse(Refusal::Content);
                "none"
            }
        };
        return written.to_owned();
    }
    // Other markers write characters no reading of the page's text sees.
    if property.starts_with("list-style")
        && !pieces.iter().all(|piece| match piece {
            Piece::Space => true,
            Piece::Ident(word) => MARKERS.iter().any(|known| known.eq_ignore_ascii_case(word)),
            _ => false,
        })
    {
        found.refuse(Refusal::Marker);
    }
    if matches!(property, "font" | "font-family") {
        typefaces(pieces, found);
    }
    let written = value(property, pieces, found);
    if written.is_empty() {
        found.refuse(Refusal::BrokenCss(format!("{property}: with no value")));
    }
    written
}

/// Writes a value, its pieces a space apart: between two pieces of a value
/// a space never changes what CSS reads, and leaving one out can.
fn value(property: &str, pieces: &[Piece], found: &mut Found) -> String {
    let mut written = String::new();
    for piece in pieces {
        let text = match piece {
            Piece::Space => continue,
            Piece::Comma => {
                written.push(',');
                continue;
            }
            Piece::Ident(word) => {
                // Held back by the filmer whatever a page says; refused so
                // that no page counts on it.
                let runs = ["running", "paused"]
                    .iter()
                    .any(|state| state.eq_ignore_ascii_case(word));
                if runs && (property.starts_with("animation") || property == "--") {
                    found.refuse(Refusal::Clock(format!("{property}: {word}")));
                }
                ident(word)
            }
            Piece::Hash(name) if name.bytes().all(|b| b.is_ascii_hexdigit()) => format!("#{name}"),
            Piece::Number(text) => text.clone(),
            Piece::Str(text) => match family(text) {
                Some(family) if matches!(property, "font" | "font-family" | "--") => {
                    format!("'{family}'")
                }
                _ => {
                    found.refuse(Refusal::BrokenCss(quoted(&format!("\"{text}\""))));
                    continue;
                }
            },
            Piece::Url(address) => match shape(address) {
                Some(id) => found.shape(id),
                None => {
                    found.refuse(Refusal::Address(quoted(address)));
                    continue;
                }
            },
            Piece::Delim(sign @ ('/' | '*' | '+' | '-')) => sign.to_string(),
            Piece::Round(inside) => format!("({})", value(property, inside, found)),
            Piece::Function(name, inside) => function(property, name, inside, found),
            Piece::Hash(_)
            | Piece::Delim(_)
            | Piece::Colon
            | Piece::Semicolon
            | Piece::At(_)
            | Piece::Square
            | Piece::Curly(_) => {
                found.refuse(Refusal::BrokenCss(quoted(&plain(pieces))));
                continue;
            }
        };
        if !written.is_empty() && !written.ends_with(',') {
            written.push(' ');
        }
        written.push_str(&text);
    }
    written
}

fn function(property: &str, name: &str, inside: &[Piece], found: &mut Found) -> String {
    let name = name.to_ascii_lowercase();
    let spare: Vec<&Piece> = inside.iter().filter(|p| **p != Piece::Space).collect();
    if name == "url" {
        return match spare[..] {
            [Piece::Str(address)] if shape(address).is_some() => {
                found.shape(shape(address).unwrap_or_default())
            }
            _ => {
                found.refuse(Refusal::Address(quoted(&plain(inside))));
                String::new()
            }
        };
    }
    if !names::FUNCTIONS.contains(&name.as_str()) {
        found.refuse(Refusal::Function(quoted(&name)));
        return String::new();
    }
    if name == "path" {
        // A fill rule may come first; the outline is a string of its own
        // few signs.
        let (rule, outline) = match spare[..] {
            [Piece::Str(outline)] => ("", outline),
            [Piece::Ident(rule), Piece::Comma, Piece::Str(outline)]
                if rule.eq_ignore_ascii_case("evenodd") =>
            {
                ("evenodd,", outline)
            }
            [Piece::Ident(rule), Piece::Comma, Piece::Str(outline)]
                if rule.eq_ignore_ascii_case("nonzero") =>
            {
                ("nonzero,", outline)
            }
            _ => {
                found.refuse(Refusal::BrokenCss(quoted(&plain(inside))));
                return String::new();
            }
        };
        if !super::outline(outline) {
            found.refuse(Refusal::BrokenCss(quoted(outline)));
            return String::new();
        }
        return format!("path({rule}\"{}\")", super::one_line(outline));
    }
    if name == "var" {
        let [Piece::Ident(variable), rest @ ..] = &spare[..] else {
            found.refuse(Refusal::BrokenCss(quoted(&plain(inside))));
            return String::new();
        };
        let fallback = !rest.is_empty();
        found.read(variable, fallback);
    }
    format!("{name}({})", value(property, inside, found))
}

/// The id in `#id`.
fn shape(address: &str) -> Option<&str> {
    let id = address.trim().strip_prefix('#')?;
    super::is_name(id).then_some(id)
}

/// The contract's family `name` is, in the contract's spelling.
fn family(name: &str) -> Option<&'static str> {
    super::super::fonts::FONTS
        .iter()
        .map(|font| font.family)
        .find(|family| family.eq_ignore_ascii_case(name.trim()))
}

/// Words of the `font` shorthand that name no family.
const FONT_WORDS: &[&str] = &[
    "normal",
    "italic",
    "oblique",
    "bold",
    "bolder",
    "lighter",
    "inherit",
    "initial",
    "unset",
    "xx-small",
    "x-small",
    "small",
    "medium",
    "large",
    "x-large",
    "xx-large",
    "xxx-large",
    "larger",
    "smaller",
    "small-caps",
    "ultra-condensed",
    "extra-condensed",
    "condensed",
    "semi-condensed",
    "semi-expanded",
    "expanded",
    "extra-expanded",
    "ultra-expanded",
];

/// Marks of a list that every typeface has, and words that ask for them.
const MARKERS: &[&str] = &[
    "none", "disc", "circle", "square", "decimal", "inside", "outside", "inherit", "initial",
    "unset",
];

/// Refuses a typeface that is not the contract's, in `font` and
/// `font-family`. A variable is let through: what it draws in is seen when
/// the page is filmed.
fn typefaces(pieces: &[Piece], found: &mut Found) {
    for part in pieces.split(|piece| *piece == Piece::Comma) {
        let words: Vec<&str> = part
            .iter()
            .filter_map(|piece| match piece {
                Piece::Ident(word) => Some(word.as_str()),
                _ => None,
            })
            .filter(|word| {
                !FONT_WORDS
                    .iter()
                    .any(|known| known.eq_ignore_ascii_case(word))
            })
            .collect();
        let named = words.join(" ");
        if !named.is_empty() && family(&named).is_none() {
            found.refuse(Refusal::Typeface(quoted(&named)));
        }
        for piece in part {
            if let Piece::Str(name) = piece
                && family(name).is_none()
            {
                found.refuse(Refusal::Typeface(quoted(name)));
            }
        }
    }
}

fn ident(name: &str) -> String {
    let mut written = String::new();
    let _ = cssparser::serialize_identifier(name, &mut written);
    written
}

/// Pieces as text, for a reason only: never for the browser.
fn plain(pieces: &[Piece]) -> String {
    let mut text = String::new();
    for piece in pieces {
        match piece {
            Piece::Ident(name) => text.push_str(name),
            Piece::Hash(name) => text.push_str(&format!("#{name}")),
            Piece::Str(value) => text.push_str(&format!("\"{value}\"")),
            Piece::Url(address) => text.push_str(&format!("url({address})")),
            Piece::Number(value) => text.push_str(value),
            Piece::Comma => text.push(','),
            Piece::Colon => text.push(':'),
            Piece::Semicolon => text.push(';'),
            Piece::Delim(sign) => text.push(*sign),
            Piece::Space => text.push(' '),
            Piece::At(name) => text.push_str(&format!("@{name}")),
            Piece::Function(name, inside) => {
                text.push_str(&format!("{name}({})", plain(inside)));
            }
            Piece::Round(inside) => text.push_str(&format!("({})", plain(inside))),
            Piece::Square => text.push_str("[…]"),
            Piece::Curly(inside) => text.push_str(&format!("{{{}}}", plain(inside))),
        }
    }
    text.trim().to_owned()
}

/// The word a variable waits for, if it is one: `--w12`, never `--w012`.
pub(super) fn word(variable: &str) -> Option<Option<u32>> {
    let digits = word_digits(variable)?;
    let plain = digits == "0" || !digits.starts_with('0');
    Some(digits.parse().ok().filter(|_| plain))
}

/// Variables a page reads that neither it nor the filmer sets.
pub(super) fn unknown<'a>(
    read: &'a BTreeSet<String>,
    set: &'a BTreeSet<String>,
) -> impl Iterator<Item = &'a String> {
    read.iter()
        .filter(move |name| !set.contains(*name) && !reserved(name))
}
