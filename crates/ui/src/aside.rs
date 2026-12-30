//! What is typed on the Dossier stage and in no field now (#1011): an
//! editor that several records share opened on another of them. Its words
//! wait here, and are in the editor again when it is back on their record.

use bardo_app::KeptForm;
use bardo_app::bardo_domain::{DossierText, UnsavedText};
use gpui_kit::{Context, Entity, ScrollHandle, SharedString, Subscription};

use gpui_kit::component::input::{InputEvent, InputState};

/// Where a text not saved is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stands {
    /// In its field, on the stage.
    InField,
    /// Out of sight: its field opens on a click.
    Away,
    /// What it was typed for changed or is gone.
    Gone,
}

impl Stands {
    /// Of a text whose record is `there` and whose editor is `open` on it.
    pub(crate) fn of(there: bool, open: bool) -> Self {
        match (there, open) {
            (false, _) => Self::Gone,
            (true, true) => Self::InField,
            (true, false) => Self::Away,
        }
    }

    /// The same, on a tab that is `shown` or not.
    pub(crate) fn on(self, shown: bool) -> Self {
        match self {
            Self::InField if !shown => Self::Away,
            stands => stands,
        }
    }
}

/// Words, and what they were typed for.
pub(crate) type Words = (DossierText, UnsavedText);

/// The words of a form that is kept whole, made on `was`.
pub(crate) fn form_words<T: KeptForm>(of: DossierText, form: &T, was: Option<&T>) -> Words {
    let over = was.map(T::to_text).unwrap_or_default();
    let text = form.to_text();
    (of, UnsavedText { text, over })
}

#[derive(Default)]
pub(crate) struct Aside(Vec<Words>);

impl Aside {
    /// Puts the words of an editor aside, when it holds any.
    pub(crate) fn put(&mut self, words: Option<Words>) {
        if let Some(words) = words {
            self.forget(words.0);
            self.0.push(words);
        }
    }

    pub(crate) fn get(&self, of: DossierText) -> Option<&UnsavedText> {
        let words = self.0.iter().find(|(text, _)| *text == of);
        words.map(|(_, words)| words)
    }

    /// The words typed for `of`, which go in its field again.
    pub(crate) fn take(&mut self, of: DossierText) -> Option<String> {
        let at = self.0.iter().position(|(text, _)| *text == of)?;
        Some(self.0.remove(at).1.text)
    }

    /// The same of a form. One another version of Bardo kept, that this one
    /// cannot read, stays until it is discarded or the form is saved.
    pub(crate) fn take_form<T: KeptForm>(&mut self, of: DossierText) -> Option<T> {
        let form = T::read(&self.get(of)?.text)?;
        self.forget(of);
        Some(form)
    }

    /// `of` was saved, cancelled, discarded or removed.
    pub(crate) fn forget(&mut self, of: DossierText) {
        self.0.retain(|(text, _)| *text != of);
    }

    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }

    /// What is put aside, for each: its record.
    pub(crate) fn texts(&self) -> impl Iterator<Item = DossierText> {
        self.0.iter().map(|(text, _)| *text)
    }

    /// `open`, the words in the editors, and those put aside.
    pub(crate) fn with(&self, open: impl IntoIterator<Item = Option<Words>>) -> Vec<Words> {
        let mut all: Vec<Words> = open.into_iter().flatten().collect();
        for words in &self.0 {
            if all.iter().all(|(of, _)| *of != words.0) {
                all.push(words.clone());
            }
        }
        all
    }
}

/// Draws the panel again on every letter typed in `inputs`: who keeps its
/// words sees them then.
pub(crate) fn tells_of<T: 'static>(
    inputs: &[&Entity<InputState>],
    cx: &mut Context<T>,
) -> Vec<Subscription> {
    let of = |input: &&Entity<InputState>| {
        cx.subscribe(*input, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        })
    };
    inputs.iter().map(of).collect()
}

/// An editor opened for *Show*, still to be brought into view on the page.
pub(crate) type Reveal = (std::rc::Rc<std::cell::Cell<bool>>, ScrollHandle);

pub(crate) fn reveal(page: &ScrollHandle) -> Reveal {
    (std::rc::Rc::new(std::cell::Cell::new(true)), page.clone())
}

/// `text` as a name says it: its first words.
pub(crate) fn named(text: &str) -> SharedString {
    /// Beside the ellipsis.
    const MOST: usize = 47;
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match text.char_indices().nth(MOST) {
        Some((at, last)) if text.len() > at + last.len_utf8() => {
            format!("{}…", text[..at].trim_end()).into()
        }
        _ => text.into(),
    }
}

#[cfg(test)]
mod tests {
    use bardo_app::bardo_domain::{MediaTerm, Said};

    use super::*;

    fn term(text: &str) -> MediaTerm {
        MediaTerm {
            term: text.into(),
            shows: String::new(),
        }
    }

    #[test]
    fn words_wait_for_their_own_record() {
        let [one, two] = ["one", "two"].map(|text| DossierText::Term(Said::of(text)));
        let mut aside = Aside::default();
        aside.put(None);
        aside.put(Some(form_words(one, &term("first"), None)));
        aside.put(Some(form_words(one, &term("moon"), Some(&term("one")))));
        assert_eq!(aside.take_form::<MediaTerm>(two), None);
        // What the editor holds goes over what was put aside.
        let open = form_words(one, &term("sun"), None);
        assert_eq!(aside.with([Some(open.clone())]), [open]);
        assert_eq!(aside.take_form(one), Some(term("moon")));
        assert!(!aside.get(one).is_some());

        let unread = UnsavedText {
            text: "{}".into(),
            over: String::new(),
        };
        aside.put(Some((two, unread)));
        assert_eq!(aside.take_form::<MediaTerm>(two), None);
        assert!(aside.get(two).is_some());
    }

    #[test]
    fn a_name_is_its_first_words() {
        assert_eq!(named(" who\nwas  it? "), "who was it?");
        assert_eq!(named(&"água ".repeat(20)).chars().count(), 48);
    }
}
