//! The picture model picker (#573): one menu of every picture model Bardo
//! offers, each named with its provider and what a picture with it costs.
//! A model whose provider has no key saved is listed and cannot be
//! picked; the menu says which key it needs. Settings › API keys picks the
//! default with it, and a channel its own.

use std::rc::Rc;

use bardo_app::bardo_domain::ImageModelRef;
use bardo_app::{Bardo, PictureOption, Text};
use gpui_kit::component::menu::DropdownMenu as _;
use gpui_kit::component::{Disableable as _, Sizable as _};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, SharedString, Window};

use crate::kit;

/// What picking a model does: `None` follows the default.
pub type OnPicture = Rc<dyn Fn(Option<ImageModelRef>, &mut Window, &mut App)>;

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
        let following = self.value.is_none();
        let follow = self.follow.as_ref().map(|(text, default)| {
            SharedString::from(bardo.text_with(*text, &[("model", &self.title(bardo, default))]))
        });
        let label = match (&self.value, &follow) {
            (Some(model), _) => SharedString::from(self.title(bardo, model)),
            (None, Some(follow)) => follow.clone(),
            (None, None) => SharedString::default(),
        };
        // Each model: its title with its price, whether it is the one
        // picked, and why it cannot be picked when its key is missing.
        let items: Vec<(SharedString, bool, Option<SharedString>, ImageModelRef)> = self
            .options
            .iter()
            .map(|option| {
                let mut title = self.title(bardo, &option.model.id);
                if let Some(price) = option.per_picture {
                    title = format!(
                        "{title} — {}",
                        bardo.text_with(
                            Text::PictureModelPerPicture,
                            &[("price", &bardo.money(price))]
                        )
                    );
                }
                let held = (!option.ready).then(|| {
                    let provider = bardo.text(Text::ProviderName(option.model.id.provider()));
                    SharedString::from(
                        bardo.text_with(Text::PictureModelNeedsKey, &[("provider", &provider)]),
                    )
                });
                (
                    SharedString::from(title),
                    self.value.as_ref() == Some(&option.model.id),
                    held,
                    option.model.id.clone(),
                )
            })
            .collect();
        let on_pick = self.on_pick;
        kit::button(self.id.clone(), label, kit::Rank::Secondary)
            .small()
            .disabled(items.is_empty() && follow.is_none())
            .dropdown_caret(true)
            .dropdown_menu(move |menu, _, _| {
                let mut menu = menu.scrollable(true);
                if let Some(follow) = &follow {
                    let on_pick = Rc::clone(&on_pick);
                    menu = menu
                        .item(
                            kit::menu_item(follow.clone())
                                .checked(following)
                                .on_click(move |_, window, cx| on_pick(None, window, cx)),
                        )
                        .separator();
                }
                for (title, checked, held, model) in &items {
                    menu = match held {
                        Some(reason) => {
                            menu.item(kit::menu_item_held(title.clone(), reason.clone()))
                        }
                        None => {
                            let on_pick = Rc::clone(&on_pick);
                            let model = model.clone();
                            menu.item(kit::menu_item(title.clone()).checked(*checked).on_click(
                                move |_, window, cx| on_pick(Some(model.clone()), window, cx),
                            ))
                        }
                    };
                }
                menu
            })
            .into_any_element()
    }
}
