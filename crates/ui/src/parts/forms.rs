//! A form as parts (issue #402): the item's heading with its *more*
//! menu, then named groups of fields. A screen says what each field is
//! (its label, its control, what is wrong with it, what explains it); an
//! interface style lays the fields in one column or two, by the room it
//! has, and shapes the labels and the group names.

use std::cell::Cell;
use std::rc::Rc;

use bardo_app::bardo_domain::Provider;
use bardo_app::{AiChoiceError, Bardo, GuideRef, Text, TourAnchor, WayOut};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, SharedString};

use super::{More, OnClick};

/// The record a screen edits, as a form.
#[derive(Default)]
pub struct Form {
    pub heading: Option<FormHeading>,
    /// About the whole item, under the heading: where a new one goes, a
    /// copy that follows another, a confirmation that waits.
    pub notices: Vec<AnyElement>,
    pub groups: Vec<FormGroup>,
}

/// The head of the item: its picture when it has one, its name, with the
/// item's own actions behind its *more* menu at the line's end, and what is
/// said about it.
pub struct FormHeading {
    pub title: SharedString,
    /// What tells it apart at a glance, beside the name, or under it where
    /// the column is narrow ([`crate::kit::head_picture`]).
    pub picture: Option<AnyElement>,
    /// After the title: a tag (*Global*).
    pub marks: Vec<AnyElement>,
    /// Quiet lines under the title: where the item is used.
    pub notes: Vec<SharedString>,
    /// The item's actions: import, open an item file, duplicate, export,
    /// make global, unlink, archive, delete.
    pub more: Option<More>,
    /// What a tour or a pointer lights the *more* button as.
    pub more_anchor: Option<TourAnchor>,
}

impl FormHeading {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            picture: None,
            marks: Vec::new(),
            notes: Vec::new(),
            more: None,
            more_anchor: None,
        }
    }

    /// The heading of a record the user names: the name as `typed`, or the
    /// `saved` one while the field is empty; `new` for one not made yet.
    pub fn of_record(saved: Option<&str>, typed: &str, new: SharedString) -> Self {
        Self::new(match (saved, typed.trim()) {
            (None, _) => new,
            (Some(saved), "") => SharedString::from(saved.to_owned()),
            (Some(_), typed) => SharedString::from(typed.to_owned()),
        })
    }

    pub fn picture(mut self, picture: Option<AnyElement>) -> Self {
        self.picture = picture;
        self
    }

    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.notes.push(note.into());
        self
    }

    pub fn more(mut self, more: Option<More>, anchor: Option<TourAnchor>) -> Self {
        self.more = more;
        self.more_anchor = anchor;
        self
    }
}

/// Fields that belong together, under a name.
#[derive(Default)]
pub struct FormGroup {
    pub name: Option<SharedString>,
    /// After the name: an info mark that stays (money, what cannot be
    /// undone, a network's rule).
    pub beside: Vec<AnyElement>,
    /// Beside the name: the guide's words and the section that says more
    /// about all the group's fields, so no field has a link of its own.
    pub more: Option<(SharedString, GuideRef)>,
    /// Under the name: what the group is for, with the guide's link when
    /// it took an info mark's place.
    pub note: Option<FieldHint>,
    pub fields: Vec<FormField>,
    /// What the group holds that is no field, under its fields and as
    /// wide as the group: a list, a panel of its own.
    pub body: Vec<AnyElement>,
    /// What a tour or a pointer lights the whole group as.
    pub anchor: Option<TourAnchor>,
    /// What a tour or a pointer lights the group's name and its note as,
    /// where the group is too long to light whole: a list of keys.
    pub head_anchor: Option<TourAnchor>,
    /// It opens and closes by its name, and opens by its values: a group a new record can do
    /// without (#871). `None` stands open, with nothing to press.
    pub fold: Option<Fold>,
    /// Set while the group still has to scroll into view, once: a save was
    /// refused for what it holds.
    pub reveal: Option<Rc<Cell<bool>>>,
}

/// How a group that opens and closes stands.
pub struct Fold {
    /// The button's id.
    pub id: SharedString,
    pub open: bool,
    /// The values its fields hold, in one line, while it is closed.
    pub said: SharedString,
    pub on_toggle: OnClick,
}

impl FormGroup {
    pub fn new(name: impl Into<SharedString>) -> Self {
        Self {
            name: Some(name.into()),
            ..Self::default()
        }
    }

    /// A group that needs no name: the fields that say what the item is.
    pub fn unnamed() -> Self {
        Self::default()
    }

    pub fn beside(mut self, element: impl IntoElement) -> Self {
        self.beside.push(element.into_any_element());
        self
    }

    /// [`Self::beside`] for one there may not be.
    pub fn besides<E: IntoElement>(mut self, elements: impl IntoIterator<Item = E>) -> Self {
        self.beside
            .extend(elements.into_iter().map(IntoElement::into_any_element));
        self
    }

    pub fn more(mut self, more: (SharedString, GuideRef)) -> Self {
        self.more = Some(more);
        self
    }

    pub fn note(mut self, note: FieldHint) -> Self {
        self.note = Some(note);
        self
    }

    pub fn field(mut self, field: FormField) -> Self {
        self.fields.push(field);
        self
    }

    pub fn fields(mut self, fields: impl IntoIterator<Item = FormField>) -> Self {
        self.fields.extend(fields);
        self
    }

    pub fn body(mut self, element: impl IntoElement) -> Self {
        self.body.push(element.into_any_element());
        self
    }

    /// [`Self::body`] for each of `elements`: what may not be there.
    pub fn bodies<E: IntoElement>(mut self, elements: impl IntoIterator<Item = E>) -> Self {
        self.body
            .extend(elements.into_iter().map(IntoElement::into_any_element));
        self
    }

    pub fn anchor(mut self, anchor: TourAnchor) -> Self {
        self.anchor = Some(anchor);
        self
    }

    pub fn fold(mut self, fold: Option<Fold>) -> Self {
        self.fold = fold;
        self
    }

    pub fn reveal(mut self, pending: Option<Rc<Cell<bool>>>) -> Self {
        self.reveal = pending;
        self
    }

    pub fn head_anchor(mut self, anchor: TourAnchor) -> Self {
        self.head_anchor = Some(anchor);
        self
    }
}

impl FluentBuilder for FormGroup {}

/// One field: its label, its control, and under it what is wrong with
/// what was typed, else what explains it.
pub struct FormField {
    /// `None` for a control that names itself (a checkbox).
    pub label: Option<SharedString>,
    /// What the setting is, in the label's tooltip: the hint under the
    /// control says what the choice made does.
    pub tip: Option<SharedString>,
    /// After the label: an info mark that stays.
    pub info: Option<AnyElement>,
    pub control: AnyElement,
    /// Why the last change to a setting saved at once was not saved: a
    /// notice over the control. The hint stays, since nothing typed is
    /// wrong.
    pub failed: Option<SharedString>,
    /// What is wrong with what was typed; it takes the hint's place.
    pub error: Option<SharedString>,
    pub hint: Option<FieldHint>,
    /// What belongs to the field, under its error or its hint: a way out
    /// of what is wrong with it, text that waits to become the field's.
    pub after: Vec<AnyElement>,
    /// Takes a row of its own in two columns: a text area, a picker of
    /// several parts.
    pub wide: bool,
    /// What a tour or a pointer lights the field as.
    pub anchor: Option<TourAnchor>,
    /// Set while the field still has to scroll into view, once, with what
    /// is wrong with it: a save was refused for it.
    pub reveal: Option<Rc<Cell<bool>>>,
}

impl FormField {
    pub fn new(label: impl Into<SharedString>, control: impl IntoElement) -> Self {
        Self {
            label: Some(label.into()),
            tip: None,
            info: None,
            control: control.into_any_element(),
            failed: None,
            error: None,
            hint: None,
            after: Vec::new(),
            wide: false,
            anchor: None,
            reveal: None,
        }
    }

    /// A field whose control says what it is.
    pub fn unlabeled(control: impl IntoElement) -> Self {
        Self {
            label: None,
            tip: None,
            info: None,
            control: control.into_any_element(),
            failed: None,
            error: None,
            hint: None,
            after: Vec::new(),
            wide: false,
            anchor: None,
            reveal: None,
        }
    }

    pub fn tip(mut self, tip: impl Into<SharedString>) -> Self {
        self.tip = Some(tip.into());
        self
    }

    pub fn info(mut self, info: impl IntoElement) -> Self {
        self.info = Some(info.into_any_element());
        self
    }

    pub fn failed(mut self, why: Option<SharedString>) -> Self {
        self.failed = why;
        self
    }

    /// [`Self::failed`] with the button that goes where it is solved.
    #[track_caller]
    pub fn refused(self, why: Option<Text>, bardo: &Bardo) -> Self {
        let Some(why) = why.filter(|why| !bardo.is_over(*why)) else {
            return self;
        };
        self.failed(Some(crate::kit::words(why, bardo)))
            .after(crate::kit::ways_out(why, bardo))
    }

    /// [`Self::refused`] for a choice of who does the AI work (#570), with
    /// the way to the key it takes.
    #[track_caller]
    pub fn choice(self, said: Option<AiChoiceError>, bardo: &Bardo) -> Self {
        match said {
            // Saved since: the choice can be made.
            Some(AiChoiceError::NeedsKey(provider)) if bardo.app_key_saved(provider) => self,
            Some(error @ AiChoiceError::NeedsKey(provider)) => {
                let name = bardo.text(Text::ProviderName(provider));
                let says = bardo.text_with(error.message(), &[("provider", &name)]);
                self.refused_key(says.into(), provider, bardo)
            }
            None => self,
            Some(error) => self.refused(Some(error.message()), bardo),
        }
    }

    /// [`Self::refused`] for a sentence that names the provider whose key
    /// is missing.
    #[track_caller]
    pub fn refused_key(self, words: SharedString, provider: Provider, bardo: &Bardo) -> Self {
        let ways = crate::kit::ways_to([WayOut::Key(provider)], &words, bardo);
        self.failed(Some(words)).after(ways)
    }

    pub fn error(mut self, error: Option<SharedString>) -> Self {
        self.error = error;
        self
    }

    pub fn hint(mut self, hint: impl Into<Option<FieldHint>>) -> Self {
        self.hint = hint.into();
        self
    }

    /// Adds each of `elements` under the field's error or hint.
    pub fn after<E: IntoElement>(mut self, elements: impl IntoIterator<Item = E>) -> Self {
        self.after
            .extend(elements.into_iter().map(IntoElement::into_any_element));
        self
    }

    pub fn reveal(mut self, pending: Option<Rc<Cell<bool>>>) -> Self {
        self.reveal = pending;
        self
    }

    pub fn wide(mut self) -> Self {
        self.wide = true;
        self
    }

    pub fn anchor(mut self, anchor: TourAnchor) -> Self {
        self.anchor = Some(anchor);
        self
    }
}

/// What explains a field, under it. A hint that took an info mark's
/// place shows while the field holds the focus and ends with *More in
/// the guide*; a short one about what to type ("One theme per line")
/// always shows.
#[derive(Clone)]
pub struct FieldHint {
    pub text: SharedString,
    /// The link's words and the guide section it opens.
    pub more: Option<(SharedString, GuideRef)>,
    /// Whether it shows now.
    pub shown: bool,
}

impl FieldHint {
    /// A hint that always shows.
    pub fn always(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            more: None,
            shown: true,
        }
    }

    /// A hint that shows while `focused`, with the guide's link.
    pub fn while_focused(
        text: impl Into<SharedString>,
        more: impl Into<SharedString>,
        section: GuideRef,
        focused: bool,
    ) -> Self {
        Self {
            text: text.into(),
            more: Some((more.into(), section)),
            shown: focused,
        }
    }
}
