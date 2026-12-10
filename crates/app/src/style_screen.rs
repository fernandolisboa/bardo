//! How the Styles screen lays a learned style out (#461): the tabs a
//! style shows under, the two ways into a new one, when *Save* is on and
//! what it says while it is off, how many texts wait, and why a learning
//! cannot start yet. Rules only: the screen draws them.

use bardo_domain::{PendingText, StyleField};

use crate::{Bardo, Control, MainSave, PendingReview, SaveBlock, Text};

/// The tabs a learned style shows under.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StyleTab {
    /// Name, render line, sections, names kept out, suggested settings.
    Text,
    /// The reference videos: the list, analyse, add.
    Reference,
    /// Where it is used, and sharing it with other projects.
    Sharing,
}

impl StyleTab {
    pub const ALL: [StyleTab; 3] = [StyleTab::Text, StyleTab::Reference, StyleTab::Sharing];

    /// The tab that holds a control a tour or a pointer lights; `None`
    /// for a control that shows on every tab or on another screen.
    pub fn holding(control: Control) -> Option<StyleTab> {
        match control {
            Control::StyleSections | Control::StyleRenderLine | Control::StyleActions => {
                Some(StyleTab::Text)
            }
            Control::StyleReferenceVideos => Some(StyleTab::Reference),
            Control::LibrarySharing => Some(StyleTab::Sharing),
            _ => None,
        }
    }
}

/// What *New learned style* shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewStyleStep {
    /// The two ways in, side by side: learn from videos, or write by hand.
    Ways,
    /// The name, the render line and the sections, to write by hand.
    Fields,
}

impl NewStyleStep {
    /// `can_learn`: a new style can be learned here (a project is open,
    /// or the list is the global library's). `by_hand`: the user chose to
    /// write. `marked`: a save marked a field the ways do not show, which
    /// must be in sight to be fixed.
    pub fn of(can_learn: bool, by_hand: bool, marked: bool) -> Self {
        if by_hand || marked || !can_learn {
            NewStyleStep::Fields
        } else {
            NewStyleStep::Ways
        }
    }
}

/// The bar at the foot of a style's text, with *Save*.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveBar {
    /// The form is as saved: *Save* is off.
    Unchanged,
    /// A new style with no name yet: *Create* is off until it has one.
    Unnamed,
    /// Something changed: *Save* is on.
    Changed,
    /// The form cannot be saved, whatever it holds.
    Blocked(SaveBlock),
}

impl SaveBar {
    /// `changed`: the form differs from what is saved. `new`: the style
    /// is not created yet; `named`: its name holds something.
    pub fn of(main: MainSave, changed: bool, new: bool, named: bool) -> Self {
        match main.blocked() {
            Some(block) => SaveBar::Blocked(block),
            None if new && !named => SaveBar::Unnamed,
            None if changed => SaveBar::Changed,
            None => SaveBar::Unchanged,
        }
    }

    /// Whether *Save* can be pressed.
    pub fn enabled(self) -> bool {
        self == SaveBar::Changed
    }

    /// What the bar says beside the button; `new` for a style not yet
    /// created. A disabled button always says why.
    pub fn note(self, new: bool) -> Text {
        match self {
            SaveBar::Unnamed => Text::LearnedStyleNameRequired,
            SaveBar::Unchanged => Text::StyleSaveUnchanged,
            SaveBar::Changed if new => Text::StyleNotCreated,
            SaveBar::Changed => Text::StyleSaveChanged,
            SaveBar::Blocked(block) => block.reason(),
        }
    }
}

/// The form a learning starts from, as far as its button cares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LearnForm {
    /// The run creates the style first (*Create and learn*).
    pub new_style: bool,
    /// The new style's name holds something.
    pub named: bool,
    /// Files and links on the form.
    pub videos: usize,
    /// Every one of them can be read and its start makes an excerpt.
    pub usable: bool,
    /// What the run can cost at most is known.
    pub priced: bool,
    /// At least one is a file, which asks for the confirmation.
    pub files: bool,
    pub confirmed: bool,
    /// A budget question about this run is open.
    pub asked: bool,
}

/// Why *Create and learn* or *Add and learn* is off: the button says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LearnBlock {
    Name,
    NoVideo,
    Unusable,
    NoCost,
    Unconfirmed,
    Asked,
}

impl LearnBlock {
    /// The first thing missing, in the order the form asks for them.
    pub fn of(form: &LearnForm) -> Option<Self> {
        if form.new_style && !form.named {
            Some(LearnBlock::Name)
        } else if form.videos == 0 {
            Some(LearnBlock::NoVideo)
        } else if !form.usable {
            Some(LearnBlock::Unusable)
        } else if !form.priced {
            Some(LearnBlock::NoCost)
        } else if form.files && !form.confirmed {
            Some(LearnBlock::Unconfirmed)
        } else if form.asked {
            Some(LearnBlock::Asked)
        } else {
            None
        }
    }

    pub fn reason(self) -> Text {
        match self {
            LearnBlock::Name => Text::LearnedStyleNameRequired,
            LearnBlock::NoVideo => Text::LearnBlockNoVideo,
            LearnBlock::Unusable => Text::LearnBlockUnusable,
            LearnBlock::NoCost => Text::LearnBlockNoCost,
            LearnBlock::Unconfirmed => Text::LearnBlockUnconfirmed,
            LearnBlock::Asked => Text::LearnBlockAsked,
        }
    }
}

/// The fields whose pending text waits, in the order the form shows them.
pub fn waiting_fields(pending: &[PendingReview]) -> Vec<StyleField> {
    PendingText::fields()
        .into_iter()
        .filter(|field| pending.iter().any(|review| review.pending.field == *field))
        .collect()
}

impl Bardo {
    /// A style tab's label; the Text tab counts the texts that wait, so
    /// they show from the other tabs too.
    pub fn style_tab_label(&self, tab: StyleTab, waiting: usize) -> String {
        match tab {
            StyleTab::Text if waiting > 0 => self.text_with(
                Text::StyleTabTextWaiting,
                &[("count", &waiting.to_string())],
            ),
            StyleTab::Text => self.text(Text::StyleTabText).into_owned(),
            StyleTab::Reference => self.text(Text::StyleTabReference).into_owned(),
            StyleTab::Sharing => self.text(Text::StyleTabSharing).into_owned(),
        }
    }

    /// The line over a style's text that counts the texts waiting; `None`
    /// when none does.
    pub fn style_waiting_line(&self, waiting: usize) -> Option<String> {
        match waiting {
            0 => None,
            1 => Some(self.text(Text::StylePendingOne).into_owned()),
            many => Some(self.text_with(Text::StylePendingMany, &[("count", &many.to_string())])),
        }
    }

    /// A style field's name, as its label on the form.
    pub fn style_field_name(&self, field: StyleField) -> String {
        let text = match field {
            StyleField::Name => Text::LearnedStyleName,
            StyleField::RenderLine => Text::LearnedStyleRenderLine,
            StyleField::Section(section) => Text::StyleSectionName(section),
        };
        self.text(text).into_owned()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::SystemTime;

    use bardo_domain::{StyleSection, UiLanguage};
    use bardo_storage::{Database, MemorySecretStore};

    use super::*;
    use crate::{Repositories, testing};

    fn app() -> Bardo {
        Bardo::start(
            Repositories::shared(
                Arc::new(Database::open_in_memory().unwrap()),
                Arc::new(MemorySecretStore::default()),
            ),
            testing::providers(),
            Some("en-US"),
        )
        .unwrap()
    }

    #[test]
    fn a_lit_control_opens_the_tab_that_holds_it() {
        assert_eq!(
            StyleTab::holding(Control::StyleSections),
            Some(StyleTab::Text)
        );
        assert_eq!(
            StyleTab::holding(Control::StyleRenderLine),
            Some(StyleTab::Text)
        );
        assert_eq!(
            StyleTab::holding(Control::StyleActions),
            Some(StyleTab::Text)
        );
        assert_eq!(
            StyleTab::holding(Control::StyleReferenceVideos),
            Some(StyleTab::Reference)
        );
        assert_eq!(
            StyleTab::holding(Control::LibrarySharing),
            Some(StyleTab::Sharing)
        );
        // The switch over the screen shows whatever tab is on.
        assert_eq!(StyleTab::holding(Control::StylesParts), None);
    }

    #[test]
    fn a_new_style_starts_on_the_two_ways() {
        assert_eq!(NewStyleStep::of(true, false, false), NewStyleStep::Ways);
        assert_eq!(NewStyleStep::of(true, true, false), NewStyleStep::Fields);
    }

    #[test]
    fn a_new_style_that_cannot_be_learned_is_written() {
        assert_eq!(NewStyleStep::of(false, false, false), NewStyleStep::Fields);
    }

    #[test]
    fn a_marked_hidden_field_brings_the_fields_back() {
        assert_eq!(NewStyleStep::of(true, false, true), NewStyleStep::Fields);
    }

    #[test]
    fn save_is_on_only_while_something_changed() {
        let bar = SaveBar::of(MainSave::Save, false, false, true);
        assert!(!bar.enabled());
        assert_eq!(bar.note(false), Text::StyleSaveUnchanged);
        let bar = SaveBar::of(MainSave::Save, true, false, true);
        assert!(bar.enabled());
        assert_eq!(bar.note(false), Text::StyleSaveChanged);
    }

    #[test]
    fn a_saved_style_with_its_name_wiped_still_saves_to_be_told() {
        // The save marks the field; the bar does not hide the button.
        assert!(SaveBar::of(MainSave::Save, true, false, false).enabled());
    }

    #[test]
    fn a_new_style_is_created_once_it_has_a_name() {
        let bar = SaveBar::of(MainSave::Save, false, true, false);
        assert!(!bar.enabled());
        assert_eq!(bar.note(true), Text::LearnedStyleNameRequired);
        // Text in a section does not stand in for the name.
        let bar = SaveBar::of(MainSave::Save, true, true, false);
        assert!(!bar.enabled());
        assert_eq!(bar.note(true), Text::LearnedStyleNameRequired);
        let bar = SaveBar::of(MainSave::Save, true, true, true);
        assert!(bar.enabled());
        assert_eq!(bar.note(true), Text::StyleNotCreated);
        assert!(SaveBar::of(MainSave::CreateGlobal, true, true, true).enabled());
    }

    #[test]
    fn a_linked_copy_never_saves_and_says_why() {
        let bar = SaveBar::of(MainSave::Blocked(SaveBlock::Linked), true, false, true);
        assert!(!bar.enabled());
        assert_eq!(bar.note(false), SaveBlock::Linked.reason());
    }

    fn ready() -> LearnForm {
        LearnForm {
            new_style: true,
            named: true,
            videos: 2,
            usable: true,
            priced: true,
            files: true,
            confirmed: true,
            asked: false,
        }
    }

    #[test]
    fn a_complete_form_can_start() {
        assert_eq!(LearnBlock::of(&ready()), None);
    }

    #[test]
    fn a_disabled_learning_names_the_first_thing_missing() {
        let cases = [
            (
                LearnForm {
                    named: false,
                    videos: 0,
                    ..ready()
                },
                LearnBlock::Name,
            ),
            (
                LearnForm {
                    videos: 0,
                    ..ready()
                },
                LearnBlock::NoVideo,
            ),
            (
                LearnForm {
                    usable: false,
                    priced: false,
                    ..ready()
                },
                LearnBlock::Unusable,
            ),
            (
                LearnForm {
                    priced: false,
                    ..ready()
                },
                LearnBlock::NoCost,
            ),
            (
                LearnForm {
                    confirmed: false,
                    ..ready()
                },
                LearnBlock::Unconfirmed,
            ),
            (
                LearnForm {
                    asked: true,
                    ..ready()
                },
                LearnBlock::Asked,
            ),
        ];
        for (form, block) in cases {
            assert_eq!(LearnBlock::of(&form), Some(block), "{form:?}");
        }
    }

    #[test]
    fn adding_to_a_style_needs_no_name_and_links_no_confirmation() {
        let form = LearnForm {
            new_style: false,
            named: false,
            files: false,
            confirmed: false,
            ..ready()
        };
        assert_eq!(LearnBlock::of(&form), None);
    }

    #[test]
    fn every_block_has_its_own_reason() {
        let blocks = [
            LearnBlock::Name,
            LearnBlock::NoVideo,
            LearnBlock::Unusable,
            LearnBlock::NoCost,
            LearnBlock::Unconfirmed,
            LearnBlock::Asked,
        ];
        for (ix, block) in blocks.iter().enumerate() {
            for other in &blocks[ix + 1..] {
                assert_ne!(block.reason(), other.reason());
            }
        }
    }

    fn review(field: StyleField) -> PendingReview {
        PendingReview {
            pending: PendingText {
                field,
                text: "Slow push-ins.".into(),
                written_at: SystemTime::UNIX_EPOCH,
            },
            problem: None,
            change: bardo_domain::PendingChange::New,
        }
    }

    #[test]
    fn waiting_fields_come_in_the_form_order() {
        let pending = [
            review(StyleField::Section(StyleSection::Music)),
            review(StyleField::RenderLine),
            review(StyleField::Section(StyleSection::Visual)),
        ];
        assert_eq!(
            waiting_fields(&pending),
            vec![
                StyleField::RenderLine,
                StyleField::Section(StyleSection::Visual),
                StyleField::Section(StyleSection::Music),
            ]
        );
        assert!(waiting_fields(&[]).is_empty());
    }

    #[test]
    fn the_text_tab_counts_the_texts_waiting() {
        let mut app = app();
        app.set_ui_language(UiLanguage::EnUs).unwrap();
        assert_eq!(app.style_tab_label(StyleTab::Text, 0), "Text");
        assert_eq!(app.style_tab_label(StyleTab::Text, 3), "Text · 3 waiting");
        assert_eq!(
            app.style_tab_label(StyleTab::Reference, 3),
            "Reference videos"
        );
        assert_eq!(app.style_tab_label(StyleTab::Sharing, 0), "Use and sharing");
        app.set_ui_language(UiLanguage::PtBr).unwrap();
        assert_eq!(
            app.style_tab_label(StyleTab::Text, 2),
            "Texto · 2 esperando"
        );
    }

    #[test]
    fn the_waiting_line_counts_one_or_many() {
        let mut app = app();
        app.set_ui_language(UiLanguage::EnUs).unwrap();
        assert_eq!(app.style_waiting_line(0), None);
        assert_eq!(
            app.style_waiting_line(1).as_deref(),
            Some("1 text waiting for you")
        );
        assert_eq!(
            app.style_waiting_line(3).as_deref(),
            Some("3 texts waiting for you")
        );
        app.set_ui_language(UiLanguage::PtBr).unwrap();
        assert_eq!(
            app.style_waiting_line(3).as_deref(),
            Some("3 textos esperando por você")
        );
    }

    #[test]
    fn a_waiting_field_is_called_as_on_the_form() {
        let mut app = app();
        app.set_ui_language(UiLanguage::EnUs).unwrap();
        assert_eq!(app.style_field_name(StyleField::RenderLine), "Render line");
        assert_eq!(
            app.style_field_name(StyleField::Section(StyleSection::Music)),
            "Music"
        );
    }
}
