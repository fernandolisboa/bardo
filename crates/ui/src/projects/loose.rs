//! Loose videos on the Videos screen (#341): with *No project* open, the
//! screen lists the videos that have no project and no channel. *New loose
//! video* types an idea (title and angle) and picks the channel whose
//! settings it starts with, or a new channel's defaults; *Move to a
//! project…* picks an active project's channel, says first where the video
//! differs from the channel's audience, then moves it; a loose ad moves
//! as an ad (ADR-0064). *New ad…* lists the global products ready for an
//! ad and shows the one picked on its *Ad angles* tab. The rules live in
//! `bardo_app` (`start_loose_video`, `loose_move_differences`,
//! `move_loose_video`, `new_ad_products`).

use bardo_app::bardo_domain::{
    ChannelId, ProductId, ProductKind, SettingDifference, ThemeFieldError, ThemeIdea,
    VideoProjectId,
};
use bardo_app::{LooseVideoDraft, Text};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::searchable_list::SearchableVec;
use gpui_kit::component::select::{SelectEvent, SelectState};
use gpui_kit::component::{Disableable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, ClickEvent, Entity, SharedString, Subscription, Window, div};

use super::{Choice, ChoiceSelect, ProjectsScreen};
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::leaving::{Form, Then};
use crate::shell::tr;

/// *New loose video*, while open.
pub(super) struct LooseForm {
    title: Entity<InputState>,
    angle: Entity<InputState>,
    copy_from: ChoiceSelect<Option<ChannelId>>,
    error: Option<Text>,
    _subscriptions: Vec<Subscription>,
}

/// *New ad…*, while open: the global products ready for an ad, by name.
pub(super) struct NewAdForm {
    products: Vec<Offered>,
    /// The products could not be read: not the same as none ready.
    unreadable: bool,
}

/// A product *New ad…* offers: its name, its kind and how many loose
/// audiences it has.
struct Offered {
    id: ProductId,
    name: SharedString,
    kind: ProductKind,
    audiences: usize,
}

/// *Move to a project*, while open.
pub(super) struct MoveForm {
    video: VideoProjectId,
    channel: ChoiceSelect<ChannelId>,
    /// The channel picked, and where the video differs from it.
    picked: Option<(ChannelId, Vec<SettingDifference>)>,
    /// No active project has a channel.
    none: bool,
    error: Option<Text>,
    _subscription: Subscription,
}

impl ProjectsScreen {
    /// The title typed in *New loose video*, while there is one.
    #[cfg(test)]
    pub(crate) fn loose_title_for_tests(&self, cx: &App) -> Option<String> {
        let form = self.loose_form.as_ref()?;
        Some(form.title.read(cx).value().to_string())
    }

    /// Its title and its angle.
    #[cfg(test)]
    pub(crate) fn loose_fields_for_tests(&self) -> (Entity<InputState>, Entity<InputState>) {
        let form = self.loose_form.as_ref().expect("the form");
        (form.title.clone(), form.angle.clone())
    }

    /// Whether *New loose video* holds words: it is kept then, for *No
    /// project*, whatever shows in its place (#1007).
    fn loose_typed(&self, cx: &App) -> bool {
        (self.loose_form.as_ref()).is_some_and(|form| {
            [&form.title, &form.angle]
                .into_iter()
                .any(|input| !input.read(cx).value().trim().is_empty())
        })
    }

    /// Puts *New loose video* away, unless words would go with it.
    pub(super) fn put_loose_form_away(&mut self, cx: &App) {
        if !self.loose_typed(cx) {
            self.loose_form = None;
        }
    }

    fn loose_draft(&self, cx: &App) -> Option<LooseVideoDraft> {
        let form = self.loose_form.as_ref()?;
        Some(LooseVideoDraft {
            title: form.title.read(cx).value().to_string(),
            angle: form.angle.read(cx).value().to_string(),
            copy_from: form.copy_from.read(cx).selected_value().copied().flatten(),
        })
    }

    /// Opens *New loose video*; one with words in it comes back as it was.
    pub(super) fn start_loose_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.move_form = None;
        self.new_ad = None;
        if self.loose_typed(cx)
            && let Some(form) = &self.loose_form
        {
            (form.title).update(cx, |title, cx| title.focus(window, cx));
            cx.notify();
            return;
        }
        let bardo = self.bardo.read(cx);
        let title_placeholder = tr(bardo, Text::LooseIdeaTitlePlaceholder);
        let angle_placeholder = tr(bardo, Text::LooseIdeaAnglePlaceholder);
        let choices = SearchableVec::new(
            std::iter::once(Choice {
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
            .collect::<Vec<_>>(),
        );
        let title = cx.new(|cx| InputState::new(window, cx).placeholder(title_placeholder));
        let angle = cx.new(|cx| InputState::new(window, cx).placeholder(angle_placeholder));
        let copy_from = cx.new(|cx| {
            let mut select = SelectState::new(choices, None, window, cx).searchable(true);
            select.set_selected_value(&None, window, cx);
            select
        });
        let mut subscriptions = Vec::new();
        for input in [&title, &angle] {
            subscriptions.push(cx.subscribe_in(
                input,
                window,
                |this, _, event: &InputEvent, window, cx| match event {
                    InputEvent::PressEnter { .. } => this.create_loose(window, cx),
                    InputEvent::Change => {
                        if let Some(form) = &mut this.loose_form {
                            form.error = None;
                        }
                        cx.notify();
                    }
                    _ => {}
                },
            ));
        }
        title.update(cx, |title, cx| title.focus(window, cx));
        self.loose_form = Some(LooseForm {
            title,
            angle,
            copy_from,
            error: None,
            _subscriptions: subscriptions,
        });
        cx.notify();
    }

    /// Opens *New ad…*.
    pub(super) fn start_new_ad(&mut self, cx: &mut Context<Self>) {
        let found = self.bardo.read(cx).new_ad_products();
        let unreadable = found.is_err();
        let products = found
            .unwrap_or_default()
            .into_iter()
            .map(|offer| Offered {
                id: offer.product.id,
                name: SharedString::from(offer.product.brief.name().to_owned()),
                kind: offer.product.brief.kind(),
                audiences: offer.audiences,
            })
            .collect();
        self.put_loose_form_away(cx);
        self.move_form = None;
        self.new_ad = Some(NewAdForm {
            products,
            unreadable,
        });
        cx.notify();
    }

    fn render_new_ad(
        &self,
        form: &NewAdForm,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let title = tr(bardo, Text::LooseNewAdTitle);
        let close = |label: Text, cx: &mut Context<Self>| {
            kit::button(
                "loose-new-ad-cancel",
                tr(self.bardo.read(cx), label),
                kit::Rank::Quiet,
            )
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.new_ad = None;
                cx.notify();
            }))
        };
        if form.unreadable {
            let notice = kit::notice(Tone::Danger, tr(bardo, Text::LooseNewAdUnreadable), cx);
            let close = close(Text::LooseClose, cx);
            return new_ad_card(title, vec![notice.into_any_element()], vec![close], cx);
        }
        // None ready: why is the card's one message, and the way to the
        // products follows it (#698).
        if form.products.is_empty() {
            let reason = muted_line(cx, tr(bardo, Text::LooseNewAdNone)).into_any_element();
            let open = kit::button(
                "loose-new-ad-products",
                tr(bardo, Text::LooseNewAdOpenProducts),
                kit::Rank::Secondary,
            )
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.new_ad = None;
                cx.emit(super::OpenProducts);
                cx.notify();
            }));
            let close = close(Text::LooseClose, cx);
            return new_ad_card(title, vec![reason], vec![close, open], cx);
        }
        let hint = muted_line(cx, tr(bardo, Text::LooseNewAdHint)).into_any_element();
        let count = form.products.len();
        let rows: Vec<AnyElement> = form
            .products
            .iter()
            .enumerate()
            .map(|(ix, offered)| {
                let bardo = self.bardo.read(cx);
                let kind = tr(bardo, Text::ProductKindName(offered.kind));
                let picks = SharedString::from(match offered.audiences {
                    0 => bardo.text(Text::LooseNewAdNoAudience).into_owned(),
                    1 => bardo.text(Text::LooseNewAdAudiencesOne).into_owned(),
                    n => bardo.text_with(Text::LooseNewAdAudiences, &[("n", &n.to_string())]),
                });
                let id = offered.id;
                let screen = cx.entity().downgrade();
                let row = kit::choice_row(
                    ("loose-new-ad-product", ix),
                    offered.name.clone(),
                    Some(kind),
                    Some(picks.into_any_element()),
                    move |_, cx| {
                        let _ = screen.update(cx, |this, cx| {
                            this.new_ad = None;
                            cx.emit(super::NewAd(id));
                            cx.notify();
                        });
                    },
                    window,
                    cx,
                );
                kit::in_group(row, ix, count).w_full().into_any_element()
            })
            .collect();
        let list = v_flex().w_full().gap_1().children(rows).into_any_element();
        let close = close(Text::LooseCancel, cx);
        new_ad_card(title, vec![hint, list], vec![close], cx)
    }

    fn create_loose(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(draft) = self.loose_draft(cx) else {
            return;
        };
        let started = self.bardo.update(cx, |bardo, cx| {
            let started = bardo.start_loose_video(draft);
            cx.notify();
            started
        });
        match started {
            Ok(video) => {
                self.loose_form = None;
                self.show_archived = false;
                self.load_projects(cx);
                self.select_project(Some(video.id), window, cx);
                self.leave_list(cx);
            }
            Err(error) => {
                if let Some(form) = &mut self.loose_form {
                    form.error = Some(error.message());
                }
                cx.notify();
            }
        }
    }

    /// Opens *Move to a project* for the open loose video.
    pub(super) fn start_move(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(video) = self.project else {
            return;
        };
        let bardo = self.bardo.read(cx);
        let found = bardo.loose_channel_choices().unwrap_or_default();
        let none = found.is_empty();
        let choices = SearchableVec::new(
            found
                .into_iter()
                .map(|(id, name)| Choice {
                    value: id,
                    title: SharedString::from(name),
                })
                .collect::<Vec<_>>(),
        );
        let channel = cx.new(|cx| SelectState::new(choices, None, window, cx).searchable(true));
        let subscription = cx.subscribe_in(
            &channel,
            window,
            |this, _, event: &SelectEvent<SearchableVec<Choice<ChannelId>>>, _, cx| {
                let SelectEvent::Confirm(Some(id)) = event else {
                    return;
                };
                this.pick_move_channel(*id, cx);
            },
        );
        self.put_loose_form_away(cx);
        self.new_ad = None;
        self.move_form = Some(MoveForm {
            video,
            channel,
            picked: None,
            none,
            error: None,
            _subscription: subscription,
        });
        cx.notify();
    }

    fn pick_move_channel(&mut self, channel: ChannelId, cx: &mut Context<Self>) {
        let Some(form) = &mut self.move_form else {
            return;
        };
        match self
            .bardo
            .read(cx)
            .loose_move_differences(form.video, channel)
        {
            Ok(differences) => {
                form.picked = Some((channel, differences));
                form.error = None;
            }
            Err(error) => {
                form.picked = None;
                form.error = Some(error.message());
            }
        }
        cx.notify();
    }

    fn confirm_move(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((video, channel)) = self
            .move_form
            .as_ref()
            .and_then(|form| Some((form.video, form.picked.as_ref()?.0)))
        else {
            return;
        };
        let moved = self.bardo.update(cx, |bardo, cx| {
            let moved = bardo.move_loose_video(video, channel);
            cx.notify();
            moved
        });
        match moved {
            Ok(()) => {
                self.move_form = None;
                self.load_projects(cx);
                let next = self.projects.first().map(|project| project.id);
                self.select_project(next, window, cx);
                self.notice = Some(Text::LooseMoved);
                cx.notify();
            }
            Err(error) => {
                if let Some(form) = &mut self.move_form {
                    form.error = Some(error.message());
                }
                cx.notify();
            }
        }
    }

    /// The open form, as a card over the stage.
    pub(super) fn loose_card(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let card = if let Some(form) = &self.new_ad {
            self.render_new_ad(form, window, cx)
        } else if let Some(form) = &self.move_form {
            self.render_move_form(form, cx)
        } else {
            // The list's (#698), and only *No project* has it.
            let shows = self.loose && (self.lists_videos() || self.project.is_none());
            let form = self.loose_form.as_ref().filter(|_| shows)?;
            self.render_loose_form(form, cx)
        };
        // No wider than the content it sits over (#698).
        Some(
            div()
                .w_full()
                .max_w(kit::scaled(crate::layout::page_measure(cx)))
                .child(card)
                .into_any_element(),
        )
    }

    fn render_loose_form(&self, form: &LooseForm, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let error = form
            .error
            .map(|error| kit::said(Tone::Danger, error, bardo, cx).into_any_element());
        kit::card(cx)
            .p_4()
            .child(
                v_flex()
                    .gap_3()
                    .child(kit::section_heading(tr(bardo, Text::LooseFormTitle)))
                    .child(muted_line(cx, tr(bardo, Text::LooseFormHint)))
                    .child(kit::field(
                        tr(bardo, Text::LooseIdeaTitle),
                        None,
                        kit::input(&form.title).into_any_element(),
                        None,
                    ))
                    .child(kit::field(
                        tr(bardo, Text::LooseIdeaAngle),
                        None,
                        kit::input(&form.angle).into_any_element(),
                        None,
                    ))
                    .child(kit::field(
                        tr(bardo, Text::LooseCopyFrom),
                        None,
                        kit::select(&form.copy_from)
                            .search_placeholder(tr(bardo, Text::SelectSearch))
                            .into_any_element(),
                        None,
                    ))
                    .children(error)
                    .child(
                        kit::buttons()
                            .justify_end()
                            .child(
                                kit::button(
                                    "loose-cancel",
                                    tr(bardo, Text::LooseCancel),
                                    kit::Rank::Quiet,
                                )
                                .on_click(cx.listener(
                                    |this, _: &ClickEvent, _, cx| {
                                        this.loose_form = None;
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                kit::button(
                                    "loose-create",
                                    tr(bardo, Text::LooseCreate),
                                    kit::Lead::Decision,
                                )
                                .on_click(cx.listener(
                                    |this, _: &ClickEvent, window, cx| {
                                        this.create_loose(window, cx);
                                    },
                                )),
                            ),
                    ),
            )
            .into_any_element()
    }

    fn render_move_form(&self, form: &MoveForm, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let differences: Vec<AnyElement> = form
            .picked
            .iter()
            .flat_map(|(_, differences)| differences.iter())
            .map(|difference| {
                let text = match *difference {
                    SettingDifference::Language { video, channel } => bardo.text_with(
                        Text::LooseDiffersLanguage,
                        &[
                            ("video", &bardo.text(Text::ContentLanguageName(video))),
                            ("channel", &bardo.text(Text::ContentLanguageName(channel))),
                        ],
                    ),
                    SettingDifference::Country { video, channel } => bardo.text_with(
                        Text::LooseDiffersCountry,
                        &[
                            ("video", &bardo.text(Text::CountryName(video))),
                            ("channel", &bardo.text(Text::CountryName(channel))),
                        ],
                    ),
                };
                kit::notice(Tone::Warning, text, cx).into_any_element()
            })
            .collect();
        let error = form
            .error
            .map(|error| kit::said(Tone::Danger, error, bardo, cx).into_any_element());
        let pick: AnyElement = if form.none {
            muted_line(cx, tr(bardo, Text::LooseMoveNoChannels)).into_any_element()
        } else {
            kit::field(
                tr(bardo, Text::LooseMoveChannel),
                None,
                kit::select(&form.channel)
                    .search_placeholder(tr(bardo, Text::SelectSearch))
                    .placeholder(tr(bardo, Text::LooseMoveChannel))
                    .into_any_element(),
                None,
            )
            .into_any_element()
        };
        kit::card(cx)
            .p_4()
            .child(
                v_flex()
                    .gap_3()
                    .child(kit::section_heading(tr(bardo, Text::LooseMoveTitle)))
                    .child(muted_line(
                        cx,
                        move_hint(bardo, self.moves_an_ad(form.video)),
                    ))
                    .child(pick)
                    .children(differences)
                    .children(error)
                    .child(
                        kit::buttons()
                            .justify_end()
                            .child(
                                kit::button(
                                    "loose-move-cancel",
                                    tr(bardo, Text::LooseCancel),
                                    kit::Rank::Quiet,
                                )
                                .on_click(cx.listener(
                                    |this, _: &ClickEvent, _, cx| {
                                        this.move_form = None;
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                kit::button(
                                    "loose-move-confirm",
                                    tr(bardo, Text::LooseMoveConfirm),
                                    kit::lead_if(!form.picked.is_none(), kit::Lead::Decision),
                                )
                                .disabled(form.picked.is_none())
                                .on_click(cx.listener(
                                    |this, _: &ClickEvent, window, cx| {
                                        this.confirm_move(window, cx);
                                    },
                                )),
                            ),
                    ),
            )
            .into_any_element()
    }
}

/// *New loose video*, for the question before another project opens (#1007).
/// It is not a record's form: its save asks nothing in turn.
impl Form for Entity<ProjectsScreen> {
    fn unsaved(&self, cx: &App) -> bool {
        let screen = self.read(cx);
        screen.loose && screen.loose_typed(cx)
    }

    fn held(&self, cx: &App) -> Option<Text> {
        let draft = self.read(cx).loose_draft(cx)?;
        let errors = ThemeIdea::new(&draft.title, &draft.angle).err()?;
        errors.first().map(|error| Text::ThemeFieldError(*error))
    }

    fn save(&self, window: &mut Window, cx: &mut App) {
        self.update(cx, |screen, cx| screen.create_loose(window, cx));
    }

    fn drop_words(&self, _: &mut Window, cx: &mut App) {
        self.update(cx, |screen, cx| {
            screen.loose_form = None;
            cx.notify();
        });
    }

    fn show_words(&self, cx: &mut App) {
        self.update(cx, |screen, cx| {
            screen.new_ad = None;
            screen.show_list(cx);
            screen.show_list_top();
        });
    }

    fn to_fix(&self, cx: &App) -> Option<kit::LeadTo> {
        let screen = self.read(cx);
        let draft = screen.loose_draft(cx)?;
        let form = screen.loose_form.as_ref()?;
        let wrong = ThemeIdea::new(&draft.title, &draft.angle).err()?;
        Some(match wrong.first()? {
            ThemeFieldError::AngleTooLong => kit::LeadTo::field(&form.angle, cx),
            _ => kit::LeadTo::field(&form.title, cx),
        })
    }

    fn settle(&self, _: &mut App) {}

    fn wait(&self, _: Then, _: &mut App) {}
}

impl ProjectsScreen {
    /// Whether `video`, the one *Move to a project* is open for, is an ad.
    fn moves_an_ad(&self, video: VideoProjectId) -> bool {
        self.view
            .as_ref()
            .is_some_and(|view| view.project.id == video && view.project.is_ad())
    }
}

/// What *Move to a project* says first: a loose ad stays an ad (#698).
fn move_hint(bardo: &bardo_app::Bardo, ad: bool) -> SharedString {
    if ad {
        SharedString::from(format!(
            "{} {}",
            bardo.text(Text::LooseMoveHint),
            bardo.text(Text::LooseMoveHintAd)
        ))
    } else {
        tr(bardo, Text::LooseMoveHint)
    }
}

/// *New ad*'s card: its heading, what it says and shows, and its buttons
/// at its end, the quiet one first.
fn new_ad_card(
    title: SharedString,
    body: Vec<AnyElement>,
    buttons: Vec<crate::kit::Button>,
    cx: &gpui_kit::App,
) -> AnyElement {
    kit::card(cx)
        .p_4()
        .child(
            v_flex()
                .gap_3()
                .child(kit::section_heading(title))
                .children(body)
                .child(h_flex().gap_2().justify_end().children(buttons)),
        )
        .into_any_element()
}

fn muted_line(cx: &gpui_kit::App, text: SharedString) -> gpui_kit::Div {
    div()
        .text_caption()
        .text_color(crate::appearance::look(cx).tokens.text2)
        .child(text)
}
