//! The picture model picker (#573): one menu of every picture model Bardo
//! offers, each named with its provider and what a picture with it costs.
//! A model whose provider has no key saved is listed and cannot be
//! picked; the menu says which key it needs. Settings › Who does the work picks the
//! default with it, and a channel its own.

use bardo_app::bardo_domain::ImageModelRef;
use bardo_app::{Bardo, PictureOption, Text};
use gpui_kit::{AnyElement, SharedString};

use crate::priced_picker::{OnPriced, PricedOption, PricedPicker};

/// What picking a model does: `None` follows the default.
pub type OnPicture = OnPriced<ImageModelRef>;

/// A picture model picker's state for one render.
pub struct PicturePicker {
    pub id: SharedString,
    /// Every model offered, the catalog's default first.
    pub options: Vec<PictureOption>,
    /// The model picked; `None` follows the default.
    pub value: Option<ImageModelRef>,
    /// The choice that follows a default: the text that names it, with
    /// `{model}`, and the model it is today. `None`: no default to follow
    /// (the picker sets the default itself).
    pub follow: Option<(Text, ImageModelRef)>,
    pub on_pick: OnPicture,
}

impl PicturePicker {
    pub fn new(
        id: impl Into<SharedString>,
        options: Vec<PictureOption>,
        value: Option<ImageModelRef>,
        on_pick: OnPicture,
    ) -> Self {
        Self {
            id: id.into(),
            options,
            value,
            follow: None,
            on_pick,
        }
    }

    /// Offers following `default`, named by `text`.
    pub fn follow(mut self, text: Text, default: ImageModelRef) -> Self {
        self.follow = Some((text, default));
        self
    }

    /// `model` by name and provider: "Nano Banana · 2 · Gemini". A model
    /// no longer offered goes by its id.
    fn title(&self, bardo: &Bardo, model: &ImageModelRef) -> String {
        self.options
            .iter()
            .find(|option| option.model.id == *model)
            .map_or_else(
                || model.model().to_owned(),
                |option| {
                    format!(
                        "{} · {}",
                        option.model.name,
                        bardo.text(Text::ProviderName(model.provider()))
                    )
                },
            )
    }

    /// The button naming what draws now, that opens every model.
    pub fn render(self, bardo: &Bardo) -> AnyElement {
        PricedPicker {
            id: self.id.clone(),
            options: self
                .options
                .iter()
                .map(|option| PricedOption {
                    model: option.model.id.clone(),
                    title: self.title(bardo, &option.model.id),
                    price: picture_price(bardo, option),
                    held: (!option.ready).then(|| {
                        let provider = bardo.text(Text::ProviderName(option.model.id.provider()));
                        bardo.text_with(Text::PictureModelNeedsKey, &[("provider", &provider)])
                    }),
                })
                .collect(),
            gone: self
                .value
                .as_ref()
                .map(|model| SharedString::from(model.model().to_owned()))
                .unwrap_or_default(),
            follow: self.follow.as_ref().map(|(text, default)| {
                SharedString::from(
                    bardo.text_with(*text, &[("model", &self.title(bardo, default))]),
                )
            }),
            closed: self.follow.as_ref().map(|(text, default)| {
                let name = self
                    .options
                    .iter()
                    .find(|option| option.model.id == *default)
                    .map_or_else(
                        || default.model().to_owned(),
                        |option| option.model.name.to_string(),
                    );
                SharedString::from(bardo.text_with(*text, &[("model", &name)]))
            }),
            followed: self.follow.map(|(_, default)| default),
            value: self.value,
            on_pick: self.on_pick,
        }
        .render()
    }
}

/// What a picture with `option` costs, worded.
pub fn picture_price(bardo: &Bardo, option: &PictureOption) -> Option<String> {
    option.per_picture.map(|price| {
        bardo.text_with(
            Text::PictureModelPerPicture,
            &[("price", &bardo.money(price))],
        )
    })
}
