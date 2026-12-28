//! The bar that keeps *Save* in sight under a form that edits a record: a
//! channel, an item of the world, a narrator, a product, a learned style
//! (#871). *Save* is on only while there is something to save and nothing
//! required is missing, and a *Save* that is off says why beside it.

use crate::Text;
use crate::library::{MainSave, SaveBlock};

/// What a form's *Save* can do now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveBar {
    /// The form is as saved.
    Unchanged,
    /// A required field is empty: what the field itself would say.
    Missing(Text),
    /// Something changed: *Save* is on.
    Changed,
    /// Changed, with a question about the save open: it has buttons of its
    /// own.
    Asking,
    /// The form cannot be saved, whatever it holds.
    Blocked(SaveBlock),
}

/// What the bar says of the last action, beside the button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarSaid {
    Nothing,
    Done,
    Failed,
}

impl SaveBar {
    /// `missing`: what the first required field left empty says;
    /// `changed`: the form differs from what is saved, or from a blank one
    /// for a record not created yet.
    pub fn of(main: MainSave, missing: Option<Text>, changed: bool) -> Self {
        match (main.blocked(), missing) {
            (Some(block), _) => SaveBar::Blocked(block),
            (None, Some(why)) => SaveBar::Missing(why),
            (None, None) if changed => SaveBar::Changed,
            (None, None) => SaveBar::Unchanged,
        }
    }

    /// The same bar while a question about the save is open.
    pub fn asking(self, asks: bool) -> Self {
        match self {
            SaveBar::Changed if asks => SaveBar::Asking,
            bar => bar,
        }
    }

    /// Whether *Save* can be pressed; while it can, it leads the screen.
    pub fn enabled(self) -> bool {
        self == SaveBar::Changed
    }

    /// What the bar says beside the button; `new` for a record not yet
    /// created.
    pub fn note(self, new: bool) -> Text {
        match self {
            SaveBar::Missing(why) => why,
            SaveBar::Unchanged => Text::SaveUnchanged,
            SaveBar::Changed | SaveBar::Asking if new => Text::SaveNotCreated,
            SaveBar::Changed | SaveBar::Asking => Text::SaveChanged,
            SaveBar::Blocked(block) => block.reason(),
        }
    }

    /// Whether [`Self::note`] shows with what the last action `said`: a
    /// *Save* that is off says why, unless what was said tells it already
    /// (it was just saved).
    pub fn says_note(self, said: BarSaid) -> bool {
        match self {
            SaveBar::Blocked(_) | SaveBar::Missing(_) => true,
            SaveBar::Unchanged => said != BarSaid::Done,
            SaveBar::Changed | SaveBar::Asking => said == BarSaid::Nothing,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAME: Text = Text::LearnedStyleNameRequired;

    #[test]
    fn save_is_on_only_while_something_changed() {
        let bar = SaveBar::of(MainSave::Save, None, false);
        assert!(!bar.enabled());
        assert_eq!(bar.note(false), Text::SaveUnchanged);
        let bar = SaveBar::of(MainSave::Save, None, true);
        assert!(bar.enabled());
        assert_eq!(bar.note(false), Text::SaveChanged);
        assert_eq!(bar.note(true), Text::SaveNotCreated);
        assert!(SaveBar::of(MainSave::CreateGlobal, None, true).enabled());
    }

    #[test]
    fn save_is_off_while_a_required_field_is_empty_and_says_which() {
        for changed in [false, true] {
            let bar = SaveBar::of(MainSave::Save, Some(NAME), changed);
            assert!(!bar.enabled());
            assert_eq!(bar.note(true), NAME);
            assert_eq!(bar.note(false), NAME);
        }
    }

    #[test]
    fn a_linked_copy_never_saves_and_says_why() {
        let linked = MainSave::Blocked(SaveBlock::Linked);
        for missing in [None, Some(NAME)] {
            let bar = SaveBar::of(linked, missing, true).asking(true);
            assert!(!bar.enabled());
            assert_eq!(bar.note(false), SaveBlock::Linked.reason());
        }
    }

    #[test]
    fn a_question_about_the_save_holds_the_button() {
        let bar = SaveBar::of(MainSave::Save, None, true);
        assert!(bar.asking(false).enabled());
        assert!(!bar.asking(true).enabled());
        let same = SaveBar::of(MainSave::Save, None, false);
        assert_eq!(same.asking(true), same);
    }

    #[test]
    fn a_save_that_is_off_says_why_unless_it_was_just_saved() {
        use BarSaid::{Done, Failed, Nothing};
        let (same, changed) = (SaveBar::Unchanged, SaveBar::Changed);
        assert!(same.says_note(Nothing) && same.says_note(Failed));
        assert!(!same.says_note(Done));
        assert!(changed.says_note(Nothing));
        assert!(!changed.says_note(Failed));
        for said in [Nothing, Done, Failed] {
            assert!(SaveBar::Missing(NAME).says_note(said));
            assert!(SaveBar::Blocked(SaveBlock::Linked).says_note(said));
        }
    }
}
