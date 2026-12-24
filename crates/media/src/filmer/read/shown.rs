//! What a page says: the texts it shows, for *Numbers on screen*, and a
//! refused page fit to go back to the model that wrote it.

use html5ever::tendril::TendrilSink as _;
use html5ever::{ParseOpts, parse_document};
use markup5ever_rcdom::{Handle, NodeData, RcDom};

/// Elements that stand inside a line of text. Any other starts a text of
/// its own.
const INLINE: [&str; 6] = ["b", "em", "i", "span", "strong", "tspan"];

/// The texts of `page`, which was read and written by Bardo. A number split
/// among the parts of a line is one: `24<b>,9</b>` is `24,9`. Two parts with
/// nothing between them are two, since they are most often placed apart.
pub(super) fn texts(page: &str) -> Vec<String> {
    let document = parse_document(RcDom::default(), ParseOpts::default())
        .one(page)
        .document;
    let mut texts = Texts {
        plain_lists: ["none", "disc", "circle", "square"]
            .iter()
            .any(|mark| lists_marked(page, mark)),
        numbered_lists: lists_marked(page, "decimal"),
        ..Texts::default()
    };
    texts.node(&document, None);
    texts.end();
    texts.all
}

/// Whether the page gives any list the mark `mark`. Which list each rule
/// falls on is the browser's to say, so one rule speaks for all of them.
fn lists_marked(page: &str, mark: &str) -> bool {
    page.match_indices("list-style").any(|(at, _)| {
        page[at..]
            .split([';', '}', '"'])
            .next()
            .is_some_and(|rule| rule.contains(mark))
    })
}

#[derive(Default)]
struct Texts {
    all: Vec<String>,
    line: String,
    /// The last thing in the line was the end of a part.
    part_ended: bool,
    plain_lists: bool,
    numbered_lists: bool,
}

impl Texts {
    fn end(&mut self) {
        let line = std::mem::take(&mut self.line);
        self.part_ended = false;
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if !line.is_empty() {
            self.all.push(line);
        }
    }

    fn node(&mut self, node: &Handle, number: Option<usize>) {
        let name = match &node.data {
            NodeData::Text { contents } => {
                self.line.push_str(&contents.borrow());
                self.part_ended = false;
                return;
            }
            NodeData::Element { name, .. } => name.local.to_string(),
            NodeData::Document => String::new(),
            _ => return,
        };
        if matches!(name.as_str(), "style" | "title") {
            return;
        }
        // A `tspan` with a place of its own starts a line of its own.
        let placed = name == "tspan"
            && matches!(&node.data, NodeData::Element { attrs, .. }
            if attrs.borrow().iter().any(|attribute| {
                matches!(&*attribute.name.local, "x" | "y" | "dy")
            }));
        let inline = INLINE.contains(&name.as_str()) && !placed;
        if !inline {
            self.end();
        } else if self.part_ended {
            self.line.push(' ');
        }
        if let Some(number) = number {
            self.all.push(number.to_string());
        }
        let numbered = match name.as_str() {
            "ol" => !self.plain_lists || self.numbered_lists,
            "ul" => self.numbered_lists,
            _ => false,
        };
        let mut lines = 0;
        for child in node.children.borrow().iter() {
            let is_line = matches!(&child.data,
                NodeData::Element { name, .. } if &*name.local == "li");
            lines += usize::from(is_line);
            self.node(child, (numbered && is_line).then_some(lines));
        }
        if inline {
            self.part_ended = true;
        } else {
            self.end();
        }
    }
}

/// `page` as a model wrote it with no comment left in it, HTML's or CSS's:
/// a page Bardo refused was never written out again, and a comment is where
/// words meant for the next reader would hide. HTML also reads `<!…>` and
/// `<?…>` as comments, but for the document's type, and `</…>` with no name. At most `most`
/// characters.
pub fn without_comments(page: &str, most: usize) -> String {
    let mut text = page.to_owned();
    loop {
        // Taking one out may put another together.
        let less = cut_marked(&cut(&cut(&text, "<!--", "-->"), "/*", "*/"));
        if less == text {
            break;
        }
        text = less;
    }
    text.chars().take(most).collect()
}

fn cut(text: &str, open: &str, close: &str) -> String {
    let mut kept = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(open) {
        kept.push_str(&rest[..at]);
        let inside = &rest[at + open.len()..];
        rest = inside
            .find(close)
            .map_or("", |end| &inside[end + close.len()..]);
    }
    kept.push_str(rest);
    kept
}

/// `text` without `<!…>`, `<?…>` and `</…>` that closes no element.
fn cut_marked(text: &str) -> String {
    const TYPE: &str = "<!doctype html>";
    let mut kept = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('<') {
        kept.push_str(&rest[..at]);
        rest = &rest[at..];
        let mut next = rest.chars().skip(1);
        let comment = match next.next() {
            Some('!') => rest
                .get(..TYPE.len())
                .is_none_or(|start| !start.eq_ignore_ascii_case(TYPE)),
            Some('?') => true,
            Some('/') => next.next().is_none_or(|c| !c.is_ascii_alphabetic()),
            _ => false,
        };
        rest = if comment {
            rest.split_once('>').map_or("", |(_, after)| after)
        } else {
            kept.push('<');
            &rest[1..]
        };
    }
    kept.push_str(rest);
    kept
}
