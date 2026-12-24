//! Reading a page (docs/spec/custom-scenes.md, *Reading the page*;
//! ADR-0066): the text a model wrote is parsed as a browser parses it,
//! held to allow-lists ([`names`]) and written out again from what was
//! parsed. Only that writing ever reaches a browser, and [`Page`] can only
//! be made here, so nothing films a page that was not read.
//!
//! Nothing is dropped in silence but comments: an element, attribute,
//! property or function that is not known refuses the page and is named.

mod css;
pub mod names;
mod refusal;
mod shown;

use std::collections::BTreeSet;

use html5ever::tendril::TendrilSink as _;
use html5ever::{LocalName, ParseOpts, ns, parse_document};
use markup5ever_rcdom::{Handle, NodeData, RcDom};

pub use refusal::Refusal;
pub use shown::without_comments;

pub(super) use refusal::quoted;

/// The most characters a page has, as the model wrote it.
pub const MAX_CHARACTERS: usize = 12_000;

/// The most elements a page has.
pub const MAX_ELEMENTS: usize = 2_000;

/// How deep elements, or brackets in CSS, may be nested.
pub const MAX_DEPTH: usize = 64;

/// The most reasons given for one page: enough to correct it by.
const MAX_REASONS: usize = 20;

/// The variables that hold the colours of the video's graphics.
pub const COLOURS: [&str; 5] = ["--ground", "--ground2", "--ink", "--accent", "--muted"];

/// The words a page may wait for.
#[derive(Debug, Clone, Copy)]
pub enum Words<'a> {
    /// A page that just came in: `--w0` to the narration's last word.
    Count(usize),
    /// A page kept with its map: the slots the map holds.
    Slots(&'a BTreeSet<u32>),
}

/// A page Bardo read, as Bardo writes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    before: String,
    after: String,
    slots: BTreeSet<u32>,
}

impl Page {
    /// The page's text: what is sent back to a model, and what a browser
    /// gets with the filmer's own style in its head.
    pub fn text(&self) -> String {
        format!("{}{}", self.before, self.after)
    }

    /// The words it waits for: the `N` of each `--wN` it reads.
    pub fn slots(&self) -> &BTreeSet<u32> {
        &self.slots
    }

    /// Every text it shows, the numbers a list gives its lines included.
    pub fn texts(&self) -> Vec<String> {
        shown::texts(&self.text())
    }

    /// The page with `style` first in its head, ahead of the page's own.
    pub(super) fn with_style(&self, style: &str) -> String {
        format!("{}<style>{style}</style>{}", self.before, self.after)
    }

    /// A page nobody read, for the tests of what holds when reading fails.
    #[cfg(test)]
    pub(super) fn unread(head: &str, body: &str) -> Page {
        Page {
            before: "<!DOCTYPE html><html><head>".to_owned(),
            after: format!("{head}</head><body>{body}</body></html>"),
            slots: BTreeSet::new(),
        }
    }
}

/// What reading a page finds.
#[derive(Default)]
struct Found {
    reasons: Vec<Refusal>,
    /// Variables the page sets.
    set: BTreeSet<String>,
    /// Variables it reads with nothing to fall back on.
    read: BTreeSet<String>,
    /// Every variable it reads.
    named: BTreeSet<String>,
    /// Shapes `url(#…)` names.
    shapes: BTreeSet<String>,
    ids: BTreeSet<String>,
    elements: usize,
}

impl Found {
    fn refuse(&mut self, reason: Refusal) {
        if self.reasons.len() < MAX_REASONS && !self.reasons.contains(&reason) {
            self.reasons.push(reason);
        }
    }

    fn read(&mut self, variable: &str, fallback: bool) {
        if !fallback {
            self.read.insert(variable.to_owned());
        }
        self.named.insert(variable.to_owned());
    }

    /// Notes that the page draws with the shape `id`, and writes its
    /// address.
    fn shape(&mut self, id: &str) -> String {
        self.shapes.insert(id.to_owned());
        format!("url(#{id})")
    }
}

/// Reads `text`, the page a model wrote or one that was kept, or says
/// everything found in it that is not allowed.
pub fn read(text: &str, words: Words<'_>) -> Result<Page, Vec<Refusal>> {
    let characters = text.chars().count();
    if characters > MAX_CHARACTERS {
        return Err(vec![Refusal::TooLong { characters }]);
    }
    let (page, _) = parse(text, words)?;
    // What a browser gets has to read as it was read here. Written out and
    // read again it is the same, or HTML's rules move something about.
    match parse(&page.text(), words) {
        Ok((again, _)) if again == page => Ok(page),
        _ => Err(vec![Refusal::Unstable]),
    }
}

fn parse(text: &str, words: Words<'_>) -> Result<(Page, Found), Vec<Refusal>> {
    let document = parse_document(RcDom::default(), ParseOpts::default())
        .one(text)
        .document;
    let mut found = Found::default();
    let mut writer = Writer::default();
    for node in document.children.borrow().iter() {
        writer.node(node, 0, &mut found);
    }
    if found.elements > MAX_ELEMENTS {
        // The rest was not read, so its reasons would be of a part.
        return Err(vec![Refusal::TooManyElements {
            elements: count(&document),
        }]);
    }
    let mut slots = BTreeSet::new();
    let named = std::mem::take(&mut found.named);
    for variable in &named {
        match css::word(variable) {
            None => {}
            Some(Some(word)) if allowed(word, words) => {
                slots.insert(word);
            }
            Some(_) => found.refuse(Refusal::UnknownWord(quoted(variable))),
        }
    }
    let unknown: Vec<String> = css::unknown(&found.read, &found.set).cloned().collect();
    for variable in unknown {
        found.refuse(Refusal::UnknownVariable(quoted(&variable)));
    }
    let missing: Vec<String> = found.shapes.difference(&found.ids).cloned().collect();
    for id in missing {
        found.refuse(Refusal::Address(quoted(&format!("#{id}"))));
    }
    if !found.reasons.is_empty() {
        return Err(found.reasons);
    }
    let Some(head) = writer.head else {
        return Err(vec![Refusal::Unstable]);
    };
    let after = writer.text.split_off(head);
    Ok((
        Page {
            before: writer.text,
            after,
            slots,
        },
        found,
    ))
}

fn allowed(word: u32, words: Words<'_>) -> bool {
    match words {
        Words::Count(count) => usize::try_from(word).is_ok_and(|word| word < count),
        Words::Slots(slots) => slots.contains(&word),
    }
}

/// Every element under `root`, without recursion: a page refused for its
/// size may be deep too.
fn count(root: &Handle) -> usize {
    let mut waiting = vec![root.clone()];
    let mut elements = 0;
    while let Some(node) = waiting.pop() {
        elements += usize::from(matches!(node.data, NodeData::Element { .. }));
        waiting.extend(node.children.borrow().iter().cloned());
    }
    elements
}

#[derive(Default)]
struct Writer {
    text: String,
    /// Where the head's contents start.
    head: Option<usize>,
}

impl Writer {
    fn node(&mut self, node: &Handle, depth: usize, found: &mut Found) {
        match &node.data {
            // Bardo writes the one doctype there is, whatever came.
            NodeData::Doctype { .. } => {}
            NodeData::Comment { .. } => {}
            NodeData::Text { contents } => self.words(&contents.borrow(), found),
            NodeData::Element { .. } => {
                if depth > MAX_DEPTH {
                    found.refuse(Refusal::TooDeep);
                    return;
                }
                found.elements += 1;
                if found.elements > MAX_ELEMENTS {
                    return;
                }
                self.element(node, depth, found);
            }
            NodeData::Document | NodeData::ProcessingInstruction { .. } => {
                found.refuse(Refusal::Unstable);
            }
        }
    }

    fn words(&mut self, text: &str, found: &mut Found) {
        for c in text.chars() {
            if !(super::fonts::draws(c) || matches!(c, '\n' | '\t')) {
                found.refuse(Refusal::Character(c));
            }
        }
        escape(text, &mut self.text);
    }

    fn element(&mut self, node: &Handle, depth: usize, found: &mut Found) {
        let NodeData::Element { name, attrs, .. } = &node.data else {
            return;
        };
        let local: &LocalName = &name.local;
        let name_of = local.to_string();
        let html = name.ns == ns!(html);
        let known = if html { names::HTML } else { names::SVG };
        if !(html || name.ns == ns!(svg)) || !known.contains(&name_of.as_str()) {
            found.refuse(Refusal::Element(quoted(&name_of)));
            return;
        }
        if html && name_of == "html" {
            self.text.push_str("<!DOCTYPE html>");
        }
        self.text.push('<');
        self.text.push_str(&name_of);
        if html && name_of == "meta" {
            let attrs = attrs.borrow();
            match &attrs[..] {
                [one]
                    if &*one.name.local == "charset"
                        && one.value.trim().eq_ignore_ascii_case("utf-8") => {}
                _ => {
                    for one in attrs.iter().filter(|one| &*one.name.local != "charset") {
                        found.refuse(Refusal::Attribute {
                            element: "meta".to_owned(),
                            attribute: quoted(&one.name.local),
                        });
                    }
                    found.refuse(Refusal::Element("meta".to_owned()));
                }
            }
            self.text.push_str(" charset=\"utf-8\">");
            return;
        }
        // In one order, so that a page has one writing.
        let mut attributes: Vec<(String, String)> = attrs
            .borrow()
            .iter()
            .map(|one| {
                let name = match &one.name.prefix {
                    Some(prefix) if !prefix.is_empty() => format!("{prefix}:{}", one.name.local),
                    _ => one.name.local.to_string(),
                };
                (name, one.value.to_string())
            })
            .collect();
        attributes.sort();
        for (attribute, value) in attributes {
            // SVG inside HTML needs no namespace: this one says nothing.
            if name_of == "svg" && attribute == "xmlns" && value == "http://www.w3.org/2000/svg" {
                continue;
            }
            if let Some(value) = self.attribute(&name_of, html, &attribute, &value, found) {
                self.text.push(' ');
                self.text.push_str(&attribute);
                self.text.push_str("=\"");
                escape(&value, &mut self.text);
                self.text.push('"');
            }
        }
        self.text.push('>');
        if html && name_of == "head" {
            self.head = Some(self.text.len());
        }
        if html && name_of == "br" {
            return;
        }
        let children = node.children.borrow();
        if html && name_of == "style" {
            let mut sheet = String::new();
            for child in children.iter() {
                if let NodeData::Text { contents } = &child.data {
                    sheet.push_str(&contents.borrow());
                }
            }
            let written = css::sheet(&sheet, found);
            // Nothing Bardo writes in a sheet holds this sign. If it did,
            // the sheet could end early and the rest be read as elements.
            if written.contains('<') {
                found.refuse(Refusal::Unstable);
            }
            self.text.push_str(&written);
        } else {
            for child in children.iter() {
                self.node(child, depth + 1, found);
            }
        }
        self.text.push_str("</");
        self.text.push_str(&name_of);
        self.text.push('>');
    }

    /// The value to write, or none when the attribute is refused.
    fn attribute(
        &self,
        element: &str,
        html: bool,
        attribute: &str,
        value: &str,
        found: &mut Found,
    ) -> Option<String> {
        let bad = |found: &mut Found| {
            found.refuse(Refusal::AttributeValue {
                attribute: attribute.to_owned(),
                value: quoted(value),
            });
            None
        };
        match attribute {
            "style" => Some(css::attribute(value, found)),
            "class" => {
                let classes: Vec<&str> = value.split_ascii_whitespace().collect();
                if !classes.iter().all(|class| is_name(class)) {
                    return bad(found);
                }
                Some(classes.join(" "))
            }
            "id" => {
                if !is_name(value) {
                    return bad(found);
                }
                found.ids.insert(value.to_owned());
                Some(value.to_owned())
            }
            "lang" => {
                let plain = value.len() <= 20
                    && value
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-');
                if !plain {
                    return bad(found);
                }
                Some(value.to_owned())
            }
            "colspan" | "rowspan" if html && matches!(element, "td" | "th") => {
                if !value.parse::<u8>().is_ok_and(|n| (1..=50).contains(&n)) {
                    return bad(found);
                }
                Some(value.to_owned())
            }
            _ if !html && names::PAINT.contains(&attribute) => {
                Some(css::presentation(attribute, value, found))
            }
            _ if !html && names::GEOMETRY.contains(&attribute) => {
                let plain = value
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || " \n\t.,+-%()".contains(c));
                if !plain || value.to_ascii_lowercase().contains("url") {
                    return bad(found);
                }
                Some(one_line(value))
            }
            _ => {
                found.refuse(Refusal::Attribute {
                    element: element.to_owned(),
                    attribute: quoted(attribute),
                });
                None
            }
        }
    }
}

/// Whether `text` is a plain name for a class, an id or a shape.
fn is_name(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 64
        && text
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
}

/// Whether `text` is an outline as `d` holds: commands and numbers.
fn outline(text: &str) -> bool {
    text.chars().all(|c| {
        c.is_ascii_digit() || " \n\t.,+-".contains(c) || "MmLlHhVvCcSsQqTtAaZzeE".contains(c)
    })
}

/// `text` with every run of spaces and breaks as one space.
fn one_line(text: &str) -> String {
    text.split_ascii_whitespace().collect::<Vec<_>>().join(" ")
}

fn escape(text: &str, written: &mut String) {
    for c in text.chars() {
        match c {
            '&' => written.push_str("&amp;"),
            '<' => written.push_str("&lt;"),
            '>' => written.push_str("&gt;"),
            '"' => written.push_str("&quot;"),
            '\u{a0}' => written.push_str("&nbsp;"),
            c => written.push(c),
        }
    }
}

#[cfg(test)]
mod tests;
