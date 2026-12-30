//! The forms of the Dossier stage kept as a text while they are not saved
//! (#1011): an entry's, a file's basis and a search term's, with all that
//! was typed, whether or not it can be saved.

use std::path::PathBuf;

use bardo_domain::{BasisKind, DeclarationDraft, EntryDraft, MediaTerm};
use serde_json::{Map, Value, json};

/// How the text is laid out. A new field needs no new number: one that is
/// missing reads as empty.
const LAYOUT: u64 = 1;

/// A form of the dossier that is kept whole.
pub trait KeptForm: Sized {
    fn to_text(&self) -> String;
    /// The form in `text`; `None` when this Bardo cannot read it.
    fn read(text: &str) -> Option<Self>;
    /// What was typed in it, a line each, to be read and copied.
    fn words(&self) -> String;
}

/// The declaration of a file, as it is kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptBasis {
    /// The file to import; `None` for one already imported.
    pub file: Option<PathBuf>,
    pub draft: DeclarationDraft,
}

fn layout(form: Value) -> String {
    let mut form = form;
    form["layout"] = json!(LAYOUT);
    form.to_string()
}

fn read(text: &str) -> Option<Map<String, Value>> {
    let Value::Object(map) = serde_json::from_str(text).ok()? else {
        return None;
    };
    (map.get("layout")?.as_u64()? <= LAYOUT).then_some(map)
}

fn said(map: &Map<String, Value>, key: &str) -> String {
    let text = map.get(key).and_then(Value::as_str);
    text.unwrap_or_default().to_owned()
}

fn lines(texts: &[&str]) -> String {
    let lines: Vec<&str> = (texts.iter().map(|text| text.trim()))
        .filter(|text| !text.is_empty())
        .collect();
    lines.join("\n")
}

impl KeptForm for EntryDraft {
    fn to_text(&self) -> String {
        layout(json!({
            "mark": self.mark.code(),
            "kind": self.kind.code(),
            "name": self.name,
            "when": self.when,
            "text": self.text,
            "address": self.address,
        }))
    }

    fn read(text: &str) -> Option<Self> {
        let map = read(text)?;
        Some(Self {
            mark: said(&map, "mark").parse().ok()?,
            kind: said(&map, "kind").parse().ok()?,
            name: said(&map, "name"),
            when: said(&map, "when"),
            text: said(&map, "text"),
            address: said(&map, "address"),
        })
    }

    fn words(&self) -> String {
        lines(&[&self.name, &self.when, &self.text, &self.address])
    }
}

impl KeptForm for KeptBasis {
    fn to_text(&self) -> String {
        let draft = &self.draft;
        let mut form = json!({
            "basis": draft.basis.code(),
            "detail": draft.detail,
            "credit_line": draft.credit_line,
            "notice": draft.notice,
            "confirmed": draft.confirmed,
        });
        // A path that is no text could not be found again by it.
        if let Some(file) = self.file.as_ref().and_then(|file| file.to_str()) {
            form["file"] = json!(file);
        }
        layout(form)
    }

    fn read(text: &str) -> Option<Self> {
        let map = read(text)?;
        Some(Self {
            file: (map.get("file").and_then(Value::as_str)).map(PathBuf::from),
            draft: DeclarationDraft {
                basis: BasisKind::from_code(&said(&map, "basis"))?,
                detail: said(&map, "detail"),
                credit_line: said(&map, "credit_line"),
                notice: said(&map, "notice"),
                confirmed: (map.get("confirmed").and_then(Value::as_bool)).unwrap_or(false),
            },
        })
    }

    fn words(&self) -> String {
        let draft = &self.draft;
        lines(&[&draft.detail, &draft.credit_line, &draft.notice])
    }
}

impl KeptForm for MediaTerm {
    fn to_text(&self) -> String {
        layout(json!({ "term": self.term, "shows": self.shows }))
    }

    fn read(text: &str) -> Option<Self> {
        let map = read(text)?;
        Some(Self {
            term: said(&map, "term"),
            shows: said(&map, "shows"),
        })
    }

    fn words(&self) -> String {
        lines(&[&self.term, &self.shows])
    }
}

#[cfg(test)]
mod tests {
    use bardo_domain::{EntryKind, Mark};

    use super::*;

    fn comes_back<T: KeptForm + PartialEq + std::fmt::Debug>(form: T) {
        assert_eq!(T::read(&form.to_text()), Some(form));
        for text in ["", "said", "{}", r#"{"layout":2,"mark":"fact"}"#] {
            assert_eq!(T::read(text), None, "{text}");
        }
    }

    #[test]
    fn a_form_comes_back_as_it_was_typed() {
        for (mark, kind) in Mark::ALL.into_iter().zip(EntryKind::ALL) {
            comes_back(EntryDraft {
                mark,
                kind,
                name: " Ana \"da\" água".into(),
                when: "1969".into(),
                text: "One\ntwo ".into(),
                address: "https:/".into(),
            });
        }
        for basis in BasisKind::ALL {
            for file in [None, Some(PathBuf::from("/tmp/a b.mp4"))] {
                comes_back(KeptBasis {
                    file,
                    draft: DeclarationDraft {
                        basis,
                        detail: "said".into(),
                        credit_line: "by".into(),
                        notice: String::new(),
                        confirmed: true,
                    },
                });
            }
        }
        comes_back(MediaTerm {
            term: "moon ".into(),
            shows: String::new(),
        });
    }

    #[test]
    fn the_words_leave_out_what_is_empty() {
        let term = MediaTerm {
            term: "moon ".into(),
            shows: "  ".into(),
        };
        assert_eq!(term.words(), "moon");
    }
}
