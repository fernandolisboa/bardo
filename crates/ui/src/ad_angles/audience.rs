//! Loose audiences on the Ad angles tab (#692): the form that describes
//! one (new or edited), the confirmation before one is deleted, and the
//! *Settings from* question asked when an audience's angle is approved
//! into a loose ad. The rules live in `bardo_app` (`create_audience`,
//! `edit_audience`, `delete_audience`, `approve_loose_ad_angle`).

use bardo_app::bardo_domain::{
    AdAngleId, ChannelId, ContentLanguage, Country, LooseAudience, LooseAudienceFieldError,
    LooseAudienceId, PersonaId,
};
use std::cell::Cell;
use std::rc::Rc;

use bardo_app::{Bardo, Text};
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::component::searchable_list::{SearchableListItem, SearchableVec};
use gpui_kit::component::select::SelectState;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, ClickEvent, Entity, SharedString, Subscription, Window, div};

use super::AnglesSection;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::parts::{More, MoreItem};
use crate::shell::tr;

/// One option of a select: a domain value and its translated name.
#[derive(Clone)]
pub(super) struct Choice<T> {
    value: T,
    title: SharedString,
}

impl<T: Clone + PartialEq> SearchableListItem for Choice<T> {
    type Value = T;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn render(&self, _: &mut Window, _: &mut App) -> impl IntoElement {
        kit::option_name(self.title())
    }

    fn value(&self) -> &T {
        &self.value
    }
}

type ChoiceSelect<T> = Entity<SelectState<SearchableVec<Choice<T>>>>;

/// Field errors each control shows, and clears once the user edits it.
const NAME_ERRORS: &[LooseAudienceFieldError] = &[
    LooseAudienceFieldError::NameRequired,
    LooseAudienceFieldError::NameTooLong,
    LooseAudienceFieldError::NameTaken,
];
const WHO_ERRORS: &[LooseAudienceFieldError] = &[
    LooseAudienceFieldError::WhoRequired,
    LooseAudienceFieldError::WhoTooLong,
];

/// *New audience…* or *Edit the audience*, while open.
pub(super) struct AudienceForm {
    /// The audience edited; `None` for a new one.
    editing: Option<LooseAudienceId>,
    name: Entity<InputState>,
    who: Entity<TextareaState>,
    /// What the two said as the form opened.
    opened: (String, String),
    language: ChoiceSelect<ContentLanguage>,
    country: ChoiceSelect<Country>,
    narrator: ChoiceSelect<Option<PersonaId>>,
    errors: Vec<LooseAudienceFieldError>,
    error: Option<Text>,
    /// Set as the form opens: its first frame scrolls it into view.
    reveal: Rc<Cell<bool>>,
    _subscriptions: Vec<Subscription>,
}

impl AudienceForm {
    /// Whether it describes a new audience (else it edits the one on
    /// show).
    pub(super) fn is_new(&self) -> bool {
        self.editing.is_none()
    }

    /// Whether its name or its description was typed in.
    pub(super) fn typed(&self, cx: &App) -> bool {
        let (name, who) = &self.opened;
        self.name.read(cx).value() != name.as_str() || self.who.read(cx).value() != who.as_str()
    }

    /// The first field typed in.
    pub(super) fn to_save(&self, cx: &App) -> kit::LeadTo {
        match self.name.read(cx).value() == self.opened.0.as_str() {
            true => kit::LeadTo::field(&self.who, cx),
            false => kit::LeadTo::field(&self.name, cx),
        }
    }
}

/// *Start a loose ad*: the angle approved, and the channel whose
/// settings the loose ad starts with.
pub(super) struct ApproveForm {
    pub(super) angle: AdAngleId,
    copy_from: ChoiceSelect<Option<ChannelId>>,
}

/// A select of `choices`; `searchable` for a long list (countries,
/// narrators), with a search box the caller names.
fn select<T: Clone + PartialEq + 'static>(
    choices: Vec<Choice<T>>,
    selected: &T,
    searchable: bool,
    window: &mut Window,
    cx: &mut Context<AnglesSection>,
) -> ChoiceSelect<T> {
    cx.new(|cx| {
        let mut select =
            SelectState::new(SearchableVec::new(choices), None, window, cx).searchable(searchable);
        select.set_selected_value(selected, window, cx);
        select
    })
}

/// *From the video's settings* first, then the global narrators by name.
fn narrator_choices(bardo: &Bardo) -> Vec<Choice<Option<PersonaId>>> {
    std::iter::once(Choice {
        value: None,
        title: tr(bardo, Text::LooseAudienceNarratorFollow),
    })
    .chain(
        bardo
            .audience_narrators()
            .unwrap_or_default()
            .into_iter()
            .map(|persona| Choice {
                value: Some(persona.id),
                title: SharedString::from(persona.details.name().to_owned()),
            }),
    )
    .collect()
}

/// A muted line of text under a heading.
fn muted(text: SharedString, cx: &App) -> gpui_kit::Div {
    div()
        .text_body()
        .text_color(cx.theme().muted_foreground)
        .child(text)
}

impl AnglesSection {
    /// Opens *New audience…* for the product on show, or *Edit the
    /// audience* for `audience`.
    pub(super) fn open_audience_form(
        &mut self,
        audience: Option<&LooseAudience>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(product) = self.product else {
            return;
        };
        let bardo = self.bardo.read(cx);
        let draft = match audience {
            Some(audience) => audience.draft(),
            None => match bardo.new_audience_draft(product) {
                Ok(draft) => draft,
                Err(error) => {
                    self.error = Some(error.message());
                    self.error_on = None;
                    cx.notify();
                    return;
                }
            },
        };
        let placeholder = tr(bardo, Text::LooseAudienceNamePlaceholder);
        let languages: Vec<_> = ContentLanguage::ALL
            .into_iter()
            .map(|value| Choice {
                value,
                title: tr(bardo, Text::ContentLanguageName(value)),
            })
            .collect();
        let countries: Vec<_> = Country::ALL
            .into_iter()
            .map(|value| Choice {
                value,
                title: tr(bardo, Text::CountryName(value)),
            })
            .collect();
        let narrators = narrator_choices(bardo);
        let name = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let who = cx.new(|cx| TextareaState::new(window, cx).auto_grow(3, 8));
        let opened = (draft.name.clone(), draft.who.clone());
        name.update(cx, |input, cx| input.set_value(draft.name, window, cx));
        who.update(cx, |input, cx| input.set_value(draft.who, window, cx));
        // A handful of languages needs no search box; countries and
        // narrators do.
        let language = select(languages, &draft.language, false, window, cx);
        let country = select(countries, &draft.country, true, window, cx);
        let narrator = select(narrators, &draft.narrator, true, window, cx);
        let subscriptions = vec![
            cx.subscribe(&name, |this, _, event: &InputEvent, cx| {
                this.audience_typed(event, NAME_ERRORS, cx)
            }),
            cx.subscribe(&who, |this, _, event: &InputEvent, cx| {
                this.audience_typed(event, WHO_ERRORS, cx)
            }),
        ];
        name.update(cx, |input, cx| input.focus(window, cx));
        self.deleting = false;
        self.approving = None;
        self.audience_form = Some(AudienceForm {
            editing: audience.map(|audience| audience.id),
            name,
            who,
            opened,
            language,
            country,
            narrator,
            errors: Vec::new(),
            error: None,
            reveal: Rc::new(Cell::new(true)),
            _subscriptions: subscriptions,
        });
        cx.notify();
    }

    fn audience_typed(
        &mut self,
        event: &InputEvent,
        fields: &[LooseAudienceFieldError],
        cx: &mut Context<Self>,
    ) {
        if matches!(event, InputEvent::Change)
            && let Some(form) = self.audience_form.as_mut()
            && form.errors.iter().any(|error| fields.contains(error))
        {
            form.errors.retain(|error| !fields.contains(error));
            cx.notify();
        }
    }

    fn save_audience(&mut self, cx: &mut Context<Self>) {
        let (Some(product), Some(form)) = (self.product, self.audience_form.as_ref()) else {
            return;
        };
        let draft = bardo_app::bardo_domain::LooseAudienceDraft {
            name: form.name.read(cx).value().to_string(),
            who: form.who.read(cx).value().to_string(),
            language: form
                .language
                .read(cx)
                .selected_value()
                .copied()
                .unwrap_or_default(),
            country: form
                .country
                .read(cx)
                .selected_value()
                .copied()
                .unwrap_or_default(),
            narrator: form.narrator.read(cx).selected_value().copied().flatten(),
        };
        let bardo = self.bardo.read(cx);
        let saved = match form.editing {
            Some(id) => bardo.edit_audience(id, &draft),
            None => bardo.create_audience(product, &draft),
        };
        match saved {
            Ok(audience) => {
                self.audience_form = None;
                self.pick_target(audience.id.into(), cx);
            }
            Err(error) => {
                if let Some(form) = self.audience_form.as_mut() {
                    form.errors = error.field_errors().to_vec();
                    form.error = error.field_errors().is_empty().then(|| error.message());
                }
                cx.notify();
            }
        }
    }

    /// Deletes the audience on show, once the user confirmed.
    fn delete_audience(&mut self, id: LooseAudienceId, cx: &mut Context<Self>) {
        self.deleting = false;
        self.audience_form = None;
        match self.bardo.read(cx).delete_audience(id) {
            Ok(()) => {
                self.target = None;
                self.error = None;
            }
            Err(error) => self.error = Some(error.message()),
        }
        self.error_on = None;
        self.started = None;
        self.load(cx);
        cx.notify();
    }

    /// Asks *Settings from* before an audience's angle becomes a loose ad.
    pub(super) fn open_approve(
        &mut self,
        angle: AdAngleId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let bardo = self.bardo.read(cx);
        let choices: Vec<_> = std::iter::once(Choice {
            value: None,
            title: tr(bardo, Text::LooseCopyDefaults),
        })
        .chain(
            bardo
                .loose_channel_choices()
                .unwrap_or_default()
                .into_iter()
                .map(|(id, name)| Choice {
                    value: Some(id),
                    title: SharedString::from(name),
                }),
        )
        .collect();
        // Defaults and a few channels: no search box.
        let copy_from = select(choices, &None, false, window, cx);
        self.audience_form = None;
        self.error = None;
        self.error_on = None;
        self.approving = Some(ApproveForm { angle, copy_from });
        cx.notify();
    }

    fn confirm_approve(&mut self, cx: &mut Context<Self>) {
        let Some(form) = self.approving.as_ref() else {
            return;
        };
        let angle = form.angle;
        let copy_from = form.copy_from.read(cx).selected_value().copied().flatten();
        match self.bardo.read(cx).approve_loose_ad_angle(angle, copy_from) {
            Ok(video) => {
                self.approving = None;
                self.error = None;
                self.error_on = None;
                self.started = Some(video.id);
            }
            Err(error) => {
                self.error = Some(error.message());
                self.error_on = Some(angle);
            }
        }
        self.load(cx);
        cx.notify();
    }

    /// The audience on show: what it says in one line, and its actions in
    /// the item's ⋯ menu at the line's end.
    pub(super) fn render_audience_line(
        &self,
        audience: &LooseAudience,
        held: bool,
        read_only: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let summary = bardo.text_with(
            Text::LooseAudienceSummary,
            &[
                (
                    "language",
                    &bardo.text(Text::ContentLanguageName(audience.language)),
                ),
                ("country", &bardo.text(Text::CountryName(audience.country))),
            ],
        );
        let id = audience.id;
        let edited = audience.clone();
        // While a run holds the audience, its actions say why they wait.
        let busy = held.then(|| tr(bardo, Text::LooseAudienceBusy));
        let panel = cx.entity().downgrade();
        let edit = (!read_only).then(|| {
            let panel = panel.clone();
            MoreItem::new(
                tr(bardo, Text::LooseAudienceEdit),
                None,
                move |window, cx| {
                    let _ = panel.update(cx, |this, cx| {
                        this.open_audience_form(Some(&edited), window, cx)
                    });
                },
            )
            .disabled(busy.clone())
        });
        // A carried audience is history for its video: it cannot change,
        // and goes once that video is gone (Delete says why otherwise).
        let delete = MoreItem::new(tr(bardo, Text::LooseAudienceDelete), None, move |_, cx| {
            let _ = panel.update(cx, |this, cx| {
                this.deleting = true;
                this.audience_form = None;
                cx.notify();
            });
        })
        .separated()
        .disabled(busy);
        let line = h_flex()
            .min_w_0()
            .gap_2()
            .items_center()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(kit::field_note(SharedString::from(summary), cx)),
            )
            .child(kit::more_menu(More {
                back: None,
                id: "loose-audience-more".into(),
                name: tr(bardo, Text::FormItemActions),
                items: edit.into_iter().chain([delete]).collect(),
            }));
        if !self.deleting {
            return line.into_any_element();
        }
        let ask = v_flex()
            .gap_2()
            .child(kit::notice(
                Tone::Warning,
                tr(bardo, Text::LooseAudienceDeleteAsk),
                cx,
            ))
            .child(
                kit::buttons()
                    .justify_end()
                    .child(
                        kit::button(
                            "cancel-delete-loose-audience",
                            tr(bardo, Text::LooseAudienceCancel),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| {
                                this.deleting = false;
                                cx.notify();
                            },
                        )),
                    )
                    .child(
                        kit::button(
                            "confirm-delete-loose-audience",
                            tr(bardo, Text::LooseAudienceDeleteConfirm),
                            kit::Rank::Danger,
                        )
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, _, cx| this.delete_audience(id, cx),
                        )),
                    ),
            );
        v_flex().gap_2().child(line).child(ask).into_any_element()
    }

    /// The audience form, in *Propose angles* under **For**, where the
    /// audience line and the run's buttons were: it scrolls into view as
    /// it opens.
    pub(super) fn render_audience_form(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let form = self.audience_form.as_ref()?;
        let bardo = self.bardo.read(cx);
        let t = crate::appearance::look(cx).tokens;
        let error = |fields: &[LooseAudienceFieldError]| {
            form.errors
                .iter()
                .find(|e| fields.contains(e))
                .map(|error| tr(bardo, Text::LooseAudienceFieldError(*error)))
        };
        // Under a field, its error, else its hint (the kit's rule).
        let below = |fields: &[LooseAudienceFieldError], hint: Option<Text>| match error(fields) {
            Some(error) => Some(kit::field_error(error, cx).into_any_element()),
            None => hint.map(|hint| kit::note_said(hint, bardo, cx).into_any_element()),
        };
        let heading = match form.editing {
            Some(_) => Text::LooseAudienceEditTitle,
            None => Text::LooseAudienceNewTitle,
        };
        let failed = form
            .error
            .map(|error| kit::said(Tone::Danger, error, bardo, cx).into_any_element());
        Some(
            v_flex()
                .id("loose-audience-form")
                .relative()
                .pt_3()
                .gap_3()
                .border_t(t.border_width)
                .border_color(t.border)
                .child(
                    h_flex()
                        .gap_1()
                        .items_center()
                        .child(kit::section_heading(tr(bardo, heading)))
                        .child(crate::guide::info(
                            bardo,
                            "loose-audience-info",
                            tr(bardo, Text::LooseAudienceFormHint),
                            crate::guide::refs::PRODUCTS_LOOSE_AUDIENCES,
                        )),
                )
                .child(kit::field(
                    tr(bardo, Text::LooseAudienceName),
                    None,
                    kit::input(&form.name).into_any_element(),
                    below(NAME_ERRORS, None),
                ))
                .child(kit::field(
                    tr(bardo, Text::LooseAudienceWho),
                    None,
                    kit::text_area(&form.who).into_any_element(),
                    below(WHO_ERRORS, Some(Text::LooseAudienceWhoHint)),
                ))
                .child(kit::field(
                    tr(bardo, Text::LooseAudienceLanguage),
                    None,
                    kit::select(&form.language).into_any_element(),
                    None,
                ))
                .child(kit::field(
                    tr(bardo, Text::LooseAudienceCountry),
                    None,
                    kit::select(&form.country)
                        .search_placeholder(tr(bardo, Text::ChannelCountrySearch))
                        .into_any_element(),
                    None,
                ))
                .child(kit::field(
                    tr(bardo, Text::LooseAudienceNarrator),
                    None,
                    kit::select(&form.narrator)
                        .search_placeholder(tr(bardo, Text::LooseAudienceNarratorSearch))
                        .into_any_element(),
                    below(&[], Some(Text::LooseAudienceNarratorHint)),
                ))
                .children(failed)
                .child(
                    kit::buttons()
                        .justify_end()
                        .child(
                            kit::button(
                                "cancel-loose-audience",
                                tr(bardo, Text::LooseAudienceCancel),
                                kit::Rank::Quiet,
                            )
                            .on_click(cx.listener(
                                |this, _: &ClickEvent, _, cx| {
                                    this.audience_form = None;
                                    cx.notify();
                                },
                            )),
                        )
                        .child(
                            kit::button(
                                "save-loose-audience",
                                tr(bardo, Text::LooseAudienceSave),
                                kit::Lead::Decision,
                            )
                            .on_click(
                                cx.listener(|this, _: &ClickEvent, _, cx| this.save_audience(cx)),
                            ),
                        ),
                )
                .child(kit::reveal_once(
                    Rc::clone(&form.reveal),
                    Some(&self.scroll),
                ))
                .into_any_element(),
        )
    }

    /// *Start a loose ad* on the angle being approved.
    pub(super) fn render_approve_form(
        &self,
        form: &ApproveForm,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        v_flex()
            .gap_3()
            .child(kit::section_heading(tr(bardo, Text::ApproveLooseTitle)))
            .child(muted(tr(bardo, Text::ApproveLooseHint), cx))
            .child(kit::field(
                tr(bardo, Text::LooseCopyFrom),
                None,
                kit::select(&form.copy_from).into_any_element(),
                None,
            ))
            .child(
                kit::buttons()
                    .justify_end()
                    .child(
                        kit::button(
                            "cancel-approve-loose",
                            tr(bardo, Text::LooseAudienceCancel),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| {
                                this.approving = None;
                                cx.notify();
                            },
                        )),
                    )
                    .child(
                        kit::button(
                            "confirm-approve-loose",
                            tr(bardo, Text::ApproveLooseConfirm),
                            kit::Lead::Decision,
                        )
                        .on_click(
                            cx.listener(|this, _: &ClickEvent, _, cx| this.confirm_approve(cx)),
                        ),
                    ),
            )
            .into_any_element()
    }
}
