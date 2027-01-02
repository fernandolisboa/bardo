//! A menu of models each named with what it costs (#573, #607): the
//! picture and text model pickers and the motion guide renderer's. A model
//! that cannot be picked is listed and says why.

use std::rc::Rc;

use bardo_app::bardo_domain::{Checker, Provider, TextModelRef};
use bardo_app::{Bardo, CheckerOption, Text, TextOption};
use gpui_kit::component::Disableable as _;
use gpui_kit::component::menu::DropdownMenu as _;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, SharedString, Window};

use crate::kit;

/// What picking a model does: `None` follows the default.
pub type OnPriced<M> = Rc<dyn Fn(Option<M>, &mut Window, &mut App)>;

/// One model of the menu.
pub struct PricedOption<M> {
    pub model: M,
    pub title: String,
    /// What it costs, as a sentence's end: "about $0.04 a picture".
    pub price: Option<String>,
    /// Why it cannot be picked now.
    pub held: Option<String>,
}

/// A menu's state for one render.
pub struct PricedPicker<M> {
    pub id: SharedString,
    pub options: Vec<PricedOption<M>>,
    /// The model picked; `None` follows the default.
    pub value: Option<M>,
    /// What a picked model nobody offers any more goes by.
    pub gone: SharedString,
    /// The choice that follows a default, worded. `None`: no default to
    /// follow.
    pub follow: Option<SharedString>,
    /// The model that choice is today, whose price it shows.
    pub followed: Option<M>,
    /// The closed button's words while following, where `follow` is too
    /// long for it. `None`: `follow`.
    pub closed: Option<SharedString>,
    pub on_pick: OnPriced<M>,
}

impl<M: Clone + PartialEq + 'static> PricedPicker<M> {
    /// The button naming the choice in force, that opens every model.
    pub fn render(self) -> AnyElement {
        self.render_held(false)
    }

    /// The same button, that opens nothing while `held`.
    pub fn render_held(self, held: bool) -> AnyElement {
        let following = self.value.is_none();
        let priced = |title: String, price: &Option<String>| match price {
            Some(price) => SharedString::from(format!("{title} — {price}")),
            None => SharedString::from(title),
        };
        let follow = self.follow;
        let label = match (&self.value, &follow) {
            (Some(model), _) => self
                .options
                .iter()
                .find(|option| option.model == *model)
                .map_or(self.gone, |option| SharedString::from(option.title.clone())),
            (None, Some(follow)) => self.closed.unwrap_or_else(|| follow.clone()),
            (None, None) => SharedString::default(),
        };
        let follow = follow.map(|follow| {
            let price = self
                .options
                .iter()
                .find(|option| Some(&option.model) == self.followed.as_ref())
                .and_then(|option| option.price.clone());
            priced(follow.to_string(), &price)
        });
        let items: Vec<(SharedString, bool, Option<SharedString>, M)> = self
            .options
            .into_iter()
            .map(|option| {
                (
                    priced(option.title, &option.price),
                    self.value.as_ref() == Some(&option.model),
                    option.held.map(SharedString::from),
                    option.model,
                )
            })
            .collect();
        let on_pick = self.on_pick;
        kit::choice_button(self.id, label)
            .disabled(held || (items.is_empty() && follow.is_none()))
            .dropdown_menu(move |menu, _, _| {
                // A row ends with its price: the library's 500 px cut it.
                let mut menu = menu.scrollable(true).max_w(kit::scaled_px(600.));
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
                        Some(reason) => menu.item(
                            kit::menu_item_held(title.clone(), reason.clone()).checked(*checked),
                        ),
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

/// `model` by name and provider: "GPT-6.2 Sol · OpenAI".
pub fn text_model_title(bardo: &Bardo, model: &TextModelRef) -> String {
    format!(
        "{} · {}",
        bardo_app::model_name(model.model()),
        bardo.text(Text::ProviderName(model.provider().provider()))
    )
}

/// What writing with `option` costs, worded.
pub fn text_price(bardo: &Bardo, option: &TextOption) -> Option<String> {
    if option.on_plan {
        return Some(bardo.text(Text::VideoModelsOnPlan).into_owned());
    }
    option.per_script.map(|price| {
        bardo.text_with(
            Text::VideoModelsPerScript,
            &[("price", &bardo.money(price))],
        )
    })
}

/// Why what `provider` would do cannot be picked: it has no key.
pub(crate) fn needs_key(bardo: &Bardo, provider: Provider) -> String {
    bardo.text_with(
        Text::PictureModelNeedsKey,
        &[("provider", &bardo.text(Text::ProviderName(provider)))],
    )
}

/// What checking one script with `option` costs, worded.
fn check_price(bardo: &Bardo, option: &CheckerOption) -> Option<String> {
    if option.on_plan {
        return Some(bardo.text(Text::VideoModelsOnPlan).into_owned());
    }
    option
        .per_check
        .map(|price| bardo.text_with(Text::CheckerPerCheck, &[("price", &bardo.money(price))]))
}

/// What one check of a script with `checker` costs, worded, where
/// `writer` writes.
pub fn checker_price(
    bardo: &Bardo,
    options: &[CheckerOption],
    checker: &Checker,
    writer: &TextModelRef,
) -> Option<String> {
    let model = checker.model().unwrap_or(writer);
    options
        .iter()
        .find(|option| option.model == *model)
        .and_then(|option| check_price(bardo, option))
}

/// The menu of who does the AI checks (#787): the writer first, then every
/// main model, each with what checking one script costs. `follow` words
/// the default of a channel or a video and names what it is today; Settings
/// has none to follow.
pub fn checker_picker(
    bardo: &Bardo,
    id: &'static str,
    options: Vec<CheckerOption>,
    value: Option<Checker>,
    follow: Option<(Text, &Checker)>,
    writer: &TextModelRef,
    on_pick: OnPriced<Checker>,
) -> AnyElement {
    let worded =
        |text: Text, name: &str| SharedString::from(bardo.text_with(text, &[("model", name)]));
    let followed = follow.map(|(text, checker)| (text, checker.clone()));
    let (follow, closed) = match &followed {
        None => (None, None),
        Some((text, Checker::SameAsWriter)) => {
            let name = bardo.text(Text::CheckerWriter);
            (Some(worded(*text, &name)), None)
        }
        Some((text, Checker::Model(model))) => (
            Some(worded(*text, &text_model_title(bardo, model))),
            Some(worded(*text, bardo_app::model_name(model.model()))),
        ),
    };
    let as_writer = PricedOption {
        title: bardo.text(Text::CheckerWriter).into_owned(),
        price: checker_price(bardo, &options, &Checker::SameAsWriter, writer),
        held: None,
        model: Checker::SameAsWriter,
    };
    PricedPicker {
        id: SharedString::from(id),
        gone: value
            .as_ref()
            .and_then(Checker::model)
            .map(|model| SharedString::from(model.model().to_owned()))
            .unwrap_or_default(),
        options: std::iter::once(as_writer)
            .chain(options.into_iter().map(|option| PricedOption {
                title: text_model_title(bardo, &option.model),
                price: check_price(bardo, &option),
                held: (!option.ready).then(|| needs_key(bardo, option.model.provider().provider())),
                model: Checker::Model(option.model),
            }))
            .collect(),
        value,
        follow,
        closed,
        followed: followed.map(|(_, checker)| checker),
        on_pick,
    }
    .render()
}

/// The menu of who writes custom scenes (#742): the text's model first,
/// then every main model, each with what a scene usually costs.
pub fn scene_writer_picker(
    bardo: &Bardo,
    id: &'static str,
    value: Option<TextModelRef>,
    on_pick: OnPriced<TextModelRef>,
) -> AnyElement {
    let followed = bardo.settings_text_model();
    let same = |model: &str| {
        SharedString::from(bardo.text_with(Text::SceneWritingSame, &[("model", model)]))
    };
    PricedPicker {
        id: SharedString::from(id),
        gone: (value.as_ref())
            .map(|model| SharedString::from(model.model().to_owned()))
            .unwrap_or_default(),
        options: bardo
            .scene_writer_options()
            .into_iter()
            .map(|option| PricedOption {
                title: text_model_title(bardo, &option.model),
                price: match option.on_plan {
                    true => Some(bardo.text(Text::VideoModelsOnPlan).into_owned()),
                    false => option.per_scene.map(|price| {
                        bardo.text_with(Text::SceneWritingPer, &[("price", &bardo.money(price))])
                    }),
                },
                held: (!option.ready).then(|| needs_key(bardo, option.model.provider().provider())),
                model: option.model,
            })
            .collect(),
        value,
        follow: Some(same(&text_model_title(bardo, &followed))),
        closed: Some(same(bardo_app::model_name(followed.model()))),
        followed: Some(followed),
        on_pick,
    }
    .render()
}

/// The text model's menu (#607): `follow` words the default and names the
/// model it is today.
pub fn text_model_picker(
    bardo: &Bardo,
    id: &'static str,
    options: Vec<TextOption>,
    value: Option<TextModelRef>,
    follow: (Text, &TextModelRef),
    on_pick: OnPriced<TextModelRef>,
) -> AnyElement {
    let (text, followed) = follow;
    let worded = |model: &str| SharedString::from(bardo.text_with(text, &[("model", model)]));
    PricedPicker {
        id: SharedString::from(id),
        gone: value
            .as_ref()
            .map(|model| SharedString::from(model.model().to_owned()))
            .unwrap_or_default(),
        options: options
            .into_iter()
            .map(|option| PricedOption {
                title: text_model_title(bardo, &option.model),
                price: text_price(bardo, &option),
                held: (!option.ready).then(|| needs_key(bardo, option.model.provider().provider())),
                model: option.model,
            })
            .collect(),
        value,
        follow: Some(worded(&text_model_title(bardo, followed))),
        closed: Some(worded(bardo_app::model_name(followed.model()))),
        followed: Some(followed.clone()),
        on_pick,
    }
    .render()
}
