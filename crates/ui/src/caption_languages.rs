//! The other language of a highlight's captions (#718), as the form of a
//! batch and the highlight's stage ask for it: as spoken, translated or
//! both, and into which. The rules live in `bardo_app`.

use bardo_app::bardo_domain::{CaptionLanguage, ContentLanguage, TranslationShown, UiLanguage};
use bardo_app::{Bardo, Text};
use gpui_kit::component::searchable_list::SearchableVec;
use gpui_kit::component::select::SelectEvent;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{Entity, EventEmitter, Subscription, Window};

use crate::highlights::{Choice, Picker};
use crate::kit;
use crate::shell::tr;
use crate::sound::{fill, language_choices, picker};

/// The user asks for the captions in another way.
pub(crate) struct CaptionsAsked(pub(crate) CaptionLanguage);

pub(crate) struct CaptionFields {
    bardo: Entity<Bardo>,
    choice: CaptionLanguage,
    language: Picker<ContentLanguage>,
    /// The interface language the picker is in; `None` when it shows
    /// something else than what is chosen.
    shown_in: Option<UiLanguage>,
    _picked: Subscription,
}

impl EventEmitter<CaptionsAsked> for CaptionFields {}

impl CaptionFields {
    pub(crate) fn new(bardo: Entity<Bardo>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let language = picker(window, cx);
        let picked = cx.subscribe(
            &language,
            |this: &mut Self,
             _,
             event: &SelectEvent<SearchableVec<Choice<ContentLanguage>>>,
             cx| {
                if let SelectEvent::Confirm(Some(language)) = event {
                    let language = *language;
                    this.ask(|choice| choice.language = language, cx);
                }
            },
        );
        Self {
            bardo,
            choice: CaptionLanguage::default(),
            language,
            shown_in: None,
            _picked: picked,
        }
    }

    /// Shows `choice`; its language counts while they are off, too: it is
    /// the one they start in.
    pub(crate) fn show(&mut self, choice: CaptionLanguage, cx: &mut Context<Self>) {
        if self.choice == choice {
            return;
        }
        self.choice = choice;
        self.shown_in = None;
        cx.notify();
    }

    fn ask(&mut self, change: impl FnOnce(&mut CaptionLanguage), cx: &mut Context<Self>) {
        change(&mut self.choice);
        self.shown_in = None;
        cx.emit(CaptionsAsked(self.choice));
        cx.notify();
    }

    fn relabel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        let ui = bardo.ui_language();
        if self.shown_in == Some(ui) {
            return;
        }
        let languages = language_choices(bardo);
        self.shown_in = Some(ui);
        fill(
            &self.language,
            languages,
            Some(&self.choice.language),
            window,
            cx,
        );
    }
}

impl Render for CaptionFields {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.relabel(window, cx);
        let bardo = self.bardo.read(cx);
        let shown = self.choice.shown;
        let how = kit::segmented(
            "captions-language-shown",
            TranslationShown::ALL.map(|shown| tr(bardo, Text::CaptionsShown(shown))),
            TranslationShown::ALL
                .into_iter()
                .position(|choice| choice == shown),
            cx.listener(|this, picked: &usize, _, cx| {
                if let Some(shown) = TranslationShown::ALL.get(*picked).copied() {
                    this.ask(|choice| choice.shown = shown, cx);
                }
            }),
            cx,
        );
        let captions = kit::field(
            tr(bardo, Text::CaptionsShow),
            None,
            h_flex().child(how).into_any_element(),
            Some(kit::field_note(tr(bardo, Text::CaptionsShownHint(shown)), cx).into_any_element()),
        );
        let language = (shown != TranslationShown::Off).then(|| {
            kit::field(
                tr(bardo, Text::CaptionsLanguage),
                None,
                kit::select(&self.language).into_any_element(),
                None,
            )
        });
        v_flex().gap_3().child(captions).children(language)
    }
}
