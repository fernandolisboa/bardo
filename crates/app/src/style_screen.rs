//! How the Styles screen lays a learned style out (#461): the tabs a
//! style shows under, the two ways into a new one, when *Save* is on and
//! what it says while it is off, how many texts wait, and why a learning
//! cannot start yet. Rules only: the screen draws them.

use bardo_domain::{PendingText, StyleField};

use crate::{Bardo, BoardView, Control, MainSave, PendingReview, SaveBlock, Text};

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

/// Whether a control a tour or a pointer lights is one of the learned
/// styles': the screen then shows that part, whichever was on.
pub fn learned_part_holds(control: Control) -> bool {
    StyleTab::holding(control).is_some() || control == Control::StyleMenu
}

/// What the Styles place has on screen, as far as its help cares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StylesView {
    /// The catalog of visual styles.
    Catalog,
    /// *New learned style*, on its two ways or on its fields.
    New(NewStyleStep),
    /// A learned style, under one of its tabs.
    Style(StyleTab),
}

/// What a learned style shows now that a sentence of the help explains:
/// each was an info mark beside a title that is not always there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StyleShown {
    /// Text Bardo wrote waits on a field.
    pub waiting: bool,
    /// The style has names kept out.
    pub names: bool,
    /// The style has suggested settings.
    pub suggested: bool,
    /// An open reference video shows what Bardo measured of its file.
    pub measures: bool,
    /// An open reference video shows the model's estimates of a link.
    pub estimates: bool,
    /// An open reference video shows its frame board.
    pub board: bool,
    /// An open reference video shows its moments board.
    pub moments_board: bool,
}

impl StyleShown {
    /// With what an open reference video shows: its file's measures, or
    /// a link's estimates in their place; its frame board, or the reason
    /// it has none; a link's moments board, shown with the moments of
    /// its analysis.
    pub fn with_video(
        mut self,
        measured: bool,
        estimated: bool,
        analysed: bool,
        board: &BoardView,
    ) -> Self {
        self.measures = measured;
        self.estimates = !measured && estimated;
        self.board = !matches!(board, BoardView::NotAsked | BoardView::Moments(_));
        self.moments_board = analysed && matches!(board, BoardView::Moments(_));
        self
    }
}

/// A sentence of the Styles place's help menu (#554): what the info mark
/// beside a title said, while that title is on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StyleHelp {
    /// The two kinds of style: always the first.
    Parts,
    /// What Bardo adds to every image of a catalog style.
    CatalogWords,
    /// What a learned style is and how it is put to use.
    Form,
    /// The check for names on every save.
    NamesCheck,
    /// Text Bardo wrote, waiting below its field.
    Pending,
    /// The names kept out of the style.
    NamesKept,
    /// The settings the writing suggested.
    Suggested,
    /// What Bardo keeps of a reference video.
    ReferenceVideos,
    /// A reference file's measures.
    Measures,
    /// A reference link's estimates.
    Estimates,
    /// A reference file's frame board.
    Board,
    /// A reference link's moments board.
    MomentsBoard,
}

impl StyleHelp {
    /// The sentence: the text the info mark held.
    pub fn text(self) -> Text {
        match self {
            StyleHelp::Parts => Text::StylesHint,
            StyleHelp::CatalogWords => Text::StylesCatalogWordsHint,
            StyleHelp::Form => Text::LearnedStyleFormHint,
            StyleHelp::NamesCheck => Text::LearnedStyleNamesHint,
            StyleHelp::Pending => Text::StylePendingNote,
            StyleHelp::NamesKept => Text::StyleNamesHint,
            StyleHelp::Suggested => Text::StyleSuggestedHint,
            StyleHelp::ReferenceVideos => Text::ReferenceVideosHint,
            StyleHelp::Measures => Text::ReferenceVideoMeasuresHint,
            StyleHelp::Estimates => Text::ReferenceVideoEstimatesHint,
            StyleHelp::Board => Text::ReferenceVideoBoardHint,
            StyleHelp::MomentsBoard => Text::ReferenceVideoBoardMomentsHint,
        }
    }

    /// The help menu's sentences for what is on screen, in the order the
    /// screen shows what they explain.
    pub fn of(view: StylesView, shown: StyleShown) -> Vec<StyleHelp> {
        let mut help = vec![StyleHelp::Parts];
        let when = |on: bool, sentence: StyleHelp| on.then_some(sentence);
        match view {
            StylesView::Catalog => help.push(StyleHelp::CatalogWords),
            StylesView::New(NewStyleStep::Ways) => {}
            StylesView::New(NewStyleStep::Fields) => {
                help.extend([StyleHelp::Form, StyleHelp::NamesCheck]);
            }
            StylesView::Style(StyleTab::Text) => {
                help.extend([StyleHelp::Form, StyleHelp::NamesCheck]);
                help.extend(when(shown.waiting, StyleHelp::Pending));
                help.extend(when(shown.names, StyleHelp::NamesKept));
                help.extend(when(shown.suggested, StyleHelp::Suggested));
            }
            StylesView::Style(StyleTab::Reference) => {
                help.extend([StyleHelp::Form, StyleHelp::ReferenceVideos]);
                help.extend(when(shown.measures, StyleHelp::Measures));
                help.extend(when(shown.estimates, StyleHelp::Estimates));
                help.extend(when(shown.board, StyleHelp::Board));
                help.extend(when(shown.moments_board, StyleHelp::MomentsBoard));
            }
            StylesView::Style(StyleTab::Sharing) => help.push(StyleHelp::Form),
        }
        help
    }
}

/// An action of a learned style's own, behind the *more* button beside
/// its name (#554), after what brings a style in and before its sharing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StyleItemAction {
    /// *Bring into the project*: a copy of a global style.
    Bring,
    /// *Delete*, which first shows where the style is used.
    Delete,
}

impl StyleItemAction {
    /// The actions of the edited style and why each is held, if it is.
    /// `global_here`: a global style on the open project's list;
    /// `bringing` and `deleting`: that action's form or question is open
    /// already, under the style's name.
    pub fn of(
        editing: bool,
        global_here: bool,
        bringing: bool,
        deleting: bool,
    ) -> Vec<(StyleItemAction, Option<Text>)> {
        if !editing {
            return Vec::new();
        }
        let held = |open: bool| open.then_some(Text::StyleActionAsked);
        let mut actions = Vec::new();
        if global_here {
            actions.push((StyleItemAction::Bring, held(bringing)));
        }
        actions.push((StyleItemAction::Delete, held(deleting)));
        actions
    }

    pub fn label(self) -> Text {
        match self {
            StyleItemAction::Bring => Text::LibraryBring,
            StyleItemAction::Delete => Text::LearnedStyleDelete,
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
        // So does the style's menu, beside its name over the tabs.
        assert_eq!(StyleTab::holding(Control::StyleMenu), None);
    }

    #[test]
    fn a_lit_control_of_a_learned_style_shows_the_learned_styles() {
        for control in [
            Control::StyleSections,
            Control::StyleRenderLine,
            Control::StyleActions,
            Control::StyleReferenceVideos,
            Control::LibrarySharing,
            Control::StyleMenu,
        ] {
            assert!(learned_part_holds(control), "{control:?}");
        }
        assert!(!learned_part_holds(Control::StylesParts));
        assert!(!learned_part_holds(Control::WorldActions));
    }

    #[test]
    fn the_help_always_opens_on_the_two_kinds_of_style() {
        let everything = StyleShown {
            waiting: true,
            names: true,
            suggested: true,
            measures: true,
            estimates: true,
            board: true,
            moments_board: true,
        };
        let views = [
            StylesView::Catalog,
            StylesView::New(NewStyleStep::Ways),
            StylesView::New(NewStyleStep::Fields),
            StylesView::Style(StyleTab::Text),
            StylesView::Style(StyleTab::Reference),
            StylesView::Style(StyleTab::Sharing),
        ];
        for view in views {
            for shown in [StyleShown::default(), everything] {
                let help = StyleHelp::of(view, shown);
                assert_eq!(help[0], StyleHelp::Parts, "{view:?}");
                // No sentence twice.
                for (ix, sentence) in help.iter().enumerate() {
                    assert!(!help[..ix].contains(sentence), "{view:?}: {sentence:?}");
                }
            }
        }
    }

    #[test]
    fn a_view_never_explains_a_part_it_does_not_draw() {
        // Whatever the style holds, only its Text and Reference videos
        // tabs draw those parts.
        let everything = StyleShown {
            waiting: true,
            names: true,
            suggested: true,
            measures: true,
            estimates: true,
            board: true,
            moments_board: true,
        };
        for view in [
            StylesView::Catalog,
            StylesView::New(NewStyleStep::Ways),
            StylesView::New(NewStyleStep::Fields),
            StylesView::Style(StyleTab::Sharing),
        ] {
            assert_eq!(
                StyleHelp::of(view, everything),
                StyleHelp::of(view, StyleShown::default()),
                "{view:?}"
            );
        }
        let text = StyleHelp::of(StylesView::Style(StyleTab::Text), everything);
        let reference = StyleHelp::of(StylesView::Style(StyleTab::Reference), everything);
        for sentence in [
            StyleHelp::ReferenceVideos,
            StyleHelp::Measures,
            StyleHelp::Estimates,
            StyleHelp::Board,
            StyleHelp::MomentsBoard,
        ] {
            assert!(!text.contains(&sentence), "{sentence:?}");
        }
        for sentence in [
            StyleHelp::NamesCheck,
            StyleHelp::Pending,
            StyleHelp::NamesKept,
            StyleHelp::Suggested,
        ] {
            assert!(!reference.contains(&sentence), "{sentence:?}");
        }
    }

    #[test]
    fn the_catalog_explains_the_words_bardo_adds() {
        assert_eq!(
            StyleHelp::of(StylesView::Catalog, StyleShown::default()),
            [StyleHelp::Parts, StyleHelp::CatalogWords]
        );
    }

    #[test]
    fn a_styles_text_explains_what_it_shows_and_no_more() {
        let view = StylesView::Style(StyleTab::Text);
        assert_eq!(
            StyleHelp::of(view, StyleShown::default()),
            [StyleHelp::Parts, StyleHelp::Form, StyleHelp::NamesCheck]
        );
        let shown = StyleShown {
            waiting: true,
            names: true,
            suggested: true,
            // What an open reference video shows is on another tab.
            measures: true,
            board: true,
            ..StyleShown::default()
        };
        assert_eq!(
            StyleHelp::of(view, shown),
            [
                StyleHelp::Parts,
                StyleHelp::Form,
                StyleHelp::NamesCheck,
                StyleHelp::Pending,
                StyleHelp::NamesKept,
                StyleHelp::Suggested,
            ]
        );
    }

    #[test]
    fn the_reference_videos_explain_what_an_open_video_shows() {
        let view = StylesView::Style(StyleTab::Reference);
        assert_eq!(
            StyleHelp::of(view, StyleShown::default()),
            [
                StyleHelp::Parts,
                StyleHelp::Form,
                StyleHelp::ReferenceVideos
            ]
        );
        let file = StyleShown {
            measures: true,
            board: true,
            waiting: true,
            ..StyleShown::default()
        };
        assert_eq!(
            StyleHelp::of(view, file),
            [
                StyleHelp::Parts,
                StyleHelp::Form,
                StyleHelp::ReferenceVideos,
                StyleHelp::Measures,
                StyleHelp::Board,
            ]
        );
        let link = StyleShown {
            estimates: true,
            moments_board: true,
            ..StyleShown::default()
        };
        assert_eq!(
            StyleHelp::of(view, link),
            [
                StyleHelp::Parts,
                StyleHelp::Form,
                StyleHelp::ReferenceVideos,
                StyleHelp::Estimates,
                StyleHelp::MomentsBoard,
            ]
        );
    }

    #[test]
    fn an_open_reference_video_explains_what_it_shows() {
        let none = StyleShown::default();
        // A file: measures, and its board once asked for, made or not.
        let file = none.with_video(true, true, true, &BoardView::NoStills);
        assert!(file.measures && !file.estimates && file.board && !file.moments_board);
        for board in [
            BoardView::Waiting,
            BoardView::LeftBehind,
            BoardView::Frames(Vec::new()),
        ] {
            assert!(none.with_video(true, false, false, &board).board);
        }
        assert!(
            !none
                .with_video(true, false, true, &BoardView::NotAsked)
                .board
        );
        // A link: estimates in the measures' place, and its moments
        // board among the moments of its analysis.
        let link = none.with_video(false, true, true, &BoardView::Moments(Vec::new()));
        assert!(!link.measures && link.estimates && !link.board && link.moments_board);
        // Not analysed yet: no moments to show a board with.
        let waiting = none.with_video(false, false, false, &BoardView::Moments(Vec::new()));
        assert_eq!(waiting, none);
        // What the Text tab shows stays as it was.
        let kept = StyleShown {
            waiting: true,
            names: true,
            suggested: true,
            ..none
        };
        let seen = kept.with_video(true, false, true, &BoardView::NotAsked);
        assert!(seen.waiting && seen.names && seen.suggested);
    }

    #[test]
    fn a_new_style_explains_the_fields_once_they_show() {
        assert_eq!(
            StyleHelp::of(StylesView::New(NewStyleStep::Ways), StyleShown::default()),
            [StyleHelp::Parts]
        );
        assert_eq!(
            StyleHelp::of(StylesView::New(NewStyleStep::Fields), StyleShown::default()),
            [StyleHelp::Parts, StyleHelp::Form, StyleHelp::NamesCheck]
        );
        assert_eq!(
            StyleHelp::of(StylesView::Style(StyleTab::Sharing), StyleShown::default()),
            [StyleHelp::Parts, StyleHelp::Form]
        );
    }

    #[test]
    fn every_sentence_of_the_help_has_its_own_text() {
        let all = [
            StyleHelp::Parts,
            StyleHelp::CatalogWords,
            StyleHelp::Form,
            StyleHelp::NamesCheck,
            StyleHelp::Pending,
            StyleHelp::NamesKept,
            StyleHelp::Suggested,
            StyleHelp::ReferenceVideos,
            StyleHelp::Measures,
            StyleHelp::Estimates,
            StyleHelp::Board,
            StyleHelp::MomentsBoard,
        ];
        let app = app();
        for (ix, sentence) in all.iter().enumerate() {
            let text = app.text(sentence.text()).into_owned();
            assert!(!text.is_empty(), "{sentence:?}");
            for other in &all[..ix] {
                assert_ne!(app.text(other.text()), text, "{sentence:?} and {other:?}");
            }
        }
    }

    #[test]
    fn a_new_style_has_no_actions_of_its_own() {
        assert_eq!(StyleItemAction::of(false, false, false, false), []);
        assert_eq!(StyleItemAction::of(false, true, false, false), []);
    }

    #[test]
    fn a_style_can_be_deleted_and_a_global_one_brought_in() {
        assert_eq!(
            StyleItemAction::of(true, false, false, false),
            [(StyleItemAction::Delete, None)]
        );
        assert_eq!(
            StyleItemAction::of(true, true, false, false),
            [
                (StyleItemAction::Bring, None),
                (StyleItemAction::Delete, None)
            ]
        );
    }

    #[test]
    fn an_action_whose_question_is_open_is_held_and_says_why() {
        assert_eq!(
            StyleItemAction::of(true, true, false, true),
            [
                (StyleItemAction::Bring, None),
                (StyleItemAction::Delete, Some(Text::StyleActionAsked))
            ]
        );
        assert_eq!(
            StyleItemAction::of(true, true, true, false),
            [
                (StyleItemAction::Bring, Some(Text::StyleActionAsked)),
                (StyleItemAction::Delete, None)
            ]
        );
        let app = app();
        assert!(!app.text(Text::StyleActionAsked).is_empty());
        assert_eq!(
            app.text(StyleItemAction::Delete.label()),
            app.text(Text::LearnedStyleDelete)
        );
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
