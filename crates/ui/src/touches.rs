//! What the places that change a highlight's text and rhythm share (#713):
//! the form of a batch and the editor. The rules live in `bardo_app`.

use std::sync::Arc;

use bardo_app::bardo_domain::{ChannelId, OpeningLine, TouchChoice, WordList, listed_words};
use bardo_app::{Bardo, Text};
use gpui_kit::component::input::InputState;
use gpui_kit::prelude::*;
use gpui_kit::{App, Entity, Focusable as _, Image, ImageSource, Window};

/// One of the user's lists of words, as a field.
pub(crate) struct WordField {
    pub(crate) input: Entity<InputState>,
    /// The list it shows, and its words when they were put there.
    shown: Option<(WordList, String)>,
    pub(crate) changed: bool,
}

impl WordField {
    pub(crate) fn new(window: &mut Window, cx: &mut App) -> Self {
        Self {
            input: cx.new(|cx| InputState::new(window, cx)),
            shown: None,
            changed: false,
        }
    }

    /// Puts the user's `list` in the field, unless it is there: what is
    /// being typed stays.
    pub(crate) fn show(
        &mut self,
        list: WordList,
        bardo: &Entity<Bardo>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if self.shown.as_ref().is_some_and(|(shown, _)| *shown == list) {
            return;
        }
        let words = bardo.read(cx).word_list(list).unwrap_or_else(|error| {
            tracing::warn!("a list of words was not read: {error}");
            list.first()
        });
        self.show_words(list, &words, window, cx);
    }

    /// Puts `words` in the field as the words of `list`, unless they are
    /// what it was given last.
    pub(crate) fn show_words(
        &mut self,
        list: WordList,
        words: &[String],
        window: &mut Window,
        cx: &mut App,
    ) {
        let now = (list, words.join(", "));
        if self.shown.as_ref() == Some(&now) {
            return;
        }
        self.changed = words != list.first();
        self.input
            .update(cx, |input, cx| input.set_value(now.1.clone(), window, cx));
        self.shown = Some(now);
    }

    /// Reads the list again when it is next shown.
    pub(crate) fn forget(&mut self) {
        self.shown = None;
    }

    /// Whether the list it shows holds no word.
    pub(crate) fn is_empty(&self) -> bool {
        (self.shown.as_ref()).is_some_and(|(_, text)| text.trim().is_empty())
    }

    pub(crate) fn is_focused(&self, window: &Window, cx: &App) -> bool {
        self.input.focus_handle(cx).is_focused(window)
    }

    /// Saves what was typed, tidied. The list it was, when that changed it.
    pub(crate) fn keep(&mut self, bardo: &Bardo, cx: &App) -> Result<Option<WordList>, Text> {
        let Some((list, shown)) = &self.shown else {
            return Ok(None);
        };
        let typed = self.input.read(cx).value();
        if typed.as_ref() == shown.as_str() {
            return Ok(None);
        }
        let list = *list;
        self.save(list, &listed_words(&typed), bardo)
    }

    /// Puts the list back as it came.
    pub(crate) fn restore(&mut self, bardo: &Bardo) -> Result<Option<WordList>, Text> {
        let Some((list, _)) = self.shown else {
            return Ok(None);
        };
        self.save(list, &list.first(), bardo)
    }

    fn save(
        &mut self,
        list: WordList,
        words: &[String],
        bardo: &Bardo,
    ) -> Result<Option<WordList>, Text> {
        bardo.save_word_list(list, words).map_err(|error| {
            tracing::warn!("a list of words was not saved: {error}");
            Text::TouchesNotSaved
        })?;
        // Shown again as it was kept.
        self.shown = None;
        Ok(Some(list))
    }
}

/// A channel's mark, as a picture to draw.
pub(crate) fn mark_picture(bardo: &Bardo, channel: ChannelId) -> Option<ImageSource> {
    let picture = bardo.channel_mark(channel).unwrap_or_else(|error| {
        tracing::warn!("a channel's mark was not read: {error}");
        None
    })?;
    let image = Image::from_bytes(gpui_kit::ImageFormat::Png, picture);
    Some(ImageSource::Image(Arc::new(image)))
}

/// What is on of `choice`, by name, in the order the options are asked in.
pub(crate) fn touches_on(bardo: &Bardo, choice: &TouchChoice) -> String {
    [
        (choice.opening != OpeningLine::Off, Text::TouchesOpening),
        (choice.progress_bar, Text::TouchesProgressBar),
        (choice.mark, Text::TouchesMark),
        (choice.end_card, Text::TouchesEndCard),
        (choice.masks, Text::TouchesMasks),
        (choice.pauses, Text::TouchesPauses),
        (choice.fillers, Text::TouchesFillers),
        (choice.strongest, Text::TouchesStrongest),
        (choice.two_windows, Text::TouchesTwoWindows),
        (choice.closer, Text::TouchesCloser),
    ]
    .into_iter()
    .filter(|(on, _)| *on)
    .map(|(_, name)| bardo.text(name).to_lowercase())
    .collect::<Vec<_>>()
    .join(", ")
}
