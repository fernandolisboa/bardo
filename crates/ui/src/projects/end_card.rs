//! An ad's end card (#281) in the Scenes inspector: its headline and
//! second line as the user types them, the brief's offer on or off, its
//! look, and where its text and logo sit. Every choice composes the card
//! again, for free; the rules live in `bardo_app`.

use bardo_app::bardo_domain::{
    CardFieldError, CardLine, CardLogoPlace, CardTextPlace, ThumbnailLook, TypedText,
    VideoProjectId,
};
use bardo_app::{CardDraft, Control, Text, TourAnchor, card_field_errors};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, ClickEvent, Window, div};

use super::{ProjectsScreen, muted};
use crate::guide;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::shell::tr;

impl ProjectsScreen {
    /// Reads the project's end card; its two lines are filled again only
    /// when the stored ones change, so typing stays.
    pub(super) fn load_end_card(
        &mut self,
        id: VideoProjectId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let view = self.bardo.read(cx).end_card(id).ok().flatten();
        if let Some(view) = &view {
            let stored = (
                view.design.headline().to_owned(),
                view.design.second_line().to_owned(),
            );
            if self.card_loaded.as_ref() != Some(&stored) {
                let typed = self.card_typed(cx);
                let was = self.card_loaded.take();
                let was = was.as_ref();
                for (text, input, typed, was, stored) in [
                    (
                        CardLine::Headline,
                        &self.card_headline,
                        typed.0,
                        was.map(|was| was.0.as_str()),
                        &stored.0,
                    ),
                    (
                        CardLine::SecondLine,
                        &self.card_second_line,
                        typed.1,
                        was.map(|was| was.1.as_str()),
                        &stored.1,
                    ),
                ] {
                    let field = TypedText::Card(text);
                    if let Some(text) = self.unsaved.fill(field, &typed, was, stored) {
                        input.update(cx, |input, cx| input.set_value(text, window, cx));
                    }
                }
                self.card_loaded = Some(stored);
            }
        } else if self.card_loaded.is_some() {
            // The scenes planned again may have a card later.
            self.put_away(|field| matches!(field, TypedText::Card(_)), cx);
            self.card_loaded = None;
        }
        self.end_card = view;
    }

    /// The design as on screen: the stored choices with the lines typed.
    fn card_draft(&self, cx: &App) -> Option<CardDraft> {
        let view = self.end_card.as_ref()?;
        Some(CardDraft {
            headline: self.card_headline.read(cx).value().to_string(),
            second_line: self.card_second_line.read(cx).value().to_string(),
            ..CardDraft::from(&view.design)
        })
    }

    /// The two lines as typed.
    pub(super) fn card_typed(&self, cx: &App) -> (String, String) {
        (
            self.card_headline.read(cx).value().to_string(),
            self.card_second_line.read(cx).value().to_string(),
        )
    }

    /// Puts the lines as saved back in their fields.
    fn revert_card(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.card_loaded = None;
        self.card_errors.clear();
        self.card_notice = None;
        self.load(window, cx);
        cx.notify();
    }

    /// Whether the lines hold words not saved yet.
    fn card_dirty(&self, cx: &App) -> bool {
        let (headline, second_line) = self.card_typed(cx);
        self.card_loaded.as_ref().is_some_and(|stored| {
            (headline.trim(), second_line.trim()) != (stored.0.as_str(), stored.1.as_str())
        })
    }

    /// Saves the lines as typed, and composes the card again.
    fn save_card_lines(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(draft) = self.card_draft(cx) {
            self.save_card(draft, true, window, cx);
        }
    }

    /// Saves the stored design as `change` leaves it: lines typed and
    /// not saved stay in their fields, for Save.
    fn save_card_choice(
        &mut self,
        change: impl FnOnce(&mut CardDraft),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(view) = self.end_card.as_ref() else {
            return;
        };
        let mut draft = CardDraft::from(&view.design);
        change(&mut draft);
        self.save_card(draft, false, window, cx);
    }

    /// Saves `draft`, and composes the card again; `draft_lines_saved`
    /// when its lines are the ones typed.
    fn save_card(
        &mut self,
        draft: CardDraft,
        draft_lines_saved: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.project else {
            return;
        };
        match self.bardo.read(cx).save_end_card(id, &draft) {
            Ok(_) => {
                self.card_errors.clear();
                self.card_notice = Some(Text::EndCardSaved);
                self.scenes_error = None;
                // Shown again as stored: trimmed. Lines typed and not
                // saved stay when a choice was saved.
                if draft_lines_saved {
                    self.card_loaded = None;
                }
            }
            Err(error) => {
                self.card_errors = card_field_errors(&error).to_vec();
                self.card_notice = None;
                if self.card_errors.is_empty() {
                    self.scenes_error = Some(error.message());
                }
            }
        }
        self.load(window, cx);
        cx.notify();
    }

    /// The end card's editor, for scene `index` when it is the card.
    pub(super) fn render_end_card(
        &self,
        index: usize,
        busy: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let view = self.end_card.as_ref()?;
        if view.scene != Some(index) {
            return None;
        }
        self.drawn.note(|drawn| drawn.end_card = true);
        let dirty = self.card_dirty(cx);
        let locked = busy || self.scenes.as_ref().is_some_and(|view| view.is_animating());
        let design = view.design.clone();
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let error = |field: CardFieldError| -> Option<AnyElement> {
            self.card_errors.contains(&field).then(|| {
                div()
                    .text_caption()
                    .text_color(theme.danger)
                    .child(tr(bardo, Text::CardFieldError(field)))
                    .into_any_element()
            })
        };
        let headline_error =
            error(CardFieldError::HeadlineEmpty).or_else(|| error(CardFieldError::HeadlineTooLong));
        let labelled = |label: Text, control: gpui_kit::Div| {
            v_flex()
                .gap_1()
                .child(super::scenes::field_label(tr(bardo, label)))
                .child(kit::with_label(tr(bardo, label), control))
        };
        let segment = |name: Text| kit::Segment::from(tr(bardo, name)).disabled(locked);
        let look = labelled(
            Text::EndCardLook,
            kit::choices(
                "card-look",
                ThumbnailLook::ALL.map(|look| segment(Text::ThumbnailLookName(look))),
                ThumbnailLook::ALL
                    .into_iter()
                    .position(|look| look == design.look),
                cx.listener(|this, picked: &usize, window, cx| {
                    if let Some(look) = ThumbnailLook::ALL.get(*picked) {
                        this.save_card_choice(|draft| draft.look = *look, window, cx);
                    }
                }),
                cx,
            ),
        );
        // A card of text sets its lines in the middle: no place to pick.
        let has_image = self
            .scenes
            .as_ref()
            .and_then(|view| view.plan.as_ref())
            .and_then(|plan| plan.scene(index).ok())
            .is_some_and(|scene| scene.product_image().is_some());
        let text_place = has_image.then(|| {
            labelled(
                Text::EndCardTextPlace,
                kit::choices(
                    "card-text-place",
                    CardTextPlace::ALL.map(|place| segment(Text::CardTextPlaceName(place))),
                    CardTextPlace::ALL
                        .into_iter()
                        .position(|place| place == design.text_place),
                    cx.listener(|this, picked: &usize, window, cx| {
                        if let Some(place) = CardTextPlace::ALL.get(*picked) {
                            this.save_card_choice(|draft| draft.text_place = *place, window, cx);
                        }
                    }),
                    cx,
                ),
            )
        });
        let logo_place = match view.has_logo {
            true => labelled(
                Text::EndCardLogoPlace,
                kit::choices(
                    "card-logo-place",
                    CardLogoPlace::ALL.map(|place| segment(Text::CardLogoPlaceName(place))),
                    CardLogoPlace::ALL
                        .into_iter()
                        .position(|place| place == design.logo_place),
                    cx.listener(|this, picked: &usize, window, cx| {
                        if let Some(place) = CardLogoPlace::ALL.get(*picked) {
                            this.save_card_choice(|draft| draft.logo_place = *place, window, cx);
                        }
                    }),
                    cx,
                ),
            )
            .into_any_element(),
            false => muted(cx, tr(bardo, Text::EndCardNoLogo)).into_any_element(),
        };
        // The offer line only ever shows the brief's offer.
        let offer = match (view.offer.is_empty(), view.offer_fits) {
            (true, _) => muted(cx, tr(bardo, Text::EndCardNoOffer)).into_any_element(),
            (false, false) => muted(cx, tr(bardo, Text::EndCardOfferTooLong)).into_any_element(),
            (false, true) => {
                let on = design.offer;
                v_flex()
                    .gap_1()
                    .items_start()
                    .child(
                        kit::checkbox(("card-offer", index), tr(bardo, Text::EndCardShowOffer), on)
                            .disabled(locked)
                            .on_click(cx.listener(move |this, on: &bool, window, cx| {
                                let on = *on;
                                this.save_card_choice(|draft| draft.offer = on, window, cx);
                            })),
                    )
                    .child(muted(
                        cx,
                        bardo
                            .text(Text::EndCardOfferIs)
                            .replace("{offer}", &view.offer)
                            .into(),
                    ))
                    .into_any_element()
            }
        };
        let out_of_date = view.out_of_date.then(|| {
            kit::notice(Tone::Warning, tr(bardo, Text::EndCardOutOfDate), cx)
                .text_caption()
                .into_any_element()
        });
        let notice = self
            .card_notice
            .map(|notice| muted(cx, tr(bardo, notice)).into_any_element());
        let editor = v_flex()
            .gap_3()
            .child(
                kit::buttons()
                    .child(kit::section_heading(tr(bardo, Text::EndCardTitle)))
                    .children(dirty.then(|| self.unsaved_chip("card-unsaved", cx))),
            )
            .children(out_of_date)
            .child(kit::field(
                tr(bardo, Text::EndCardHeadline),
                None,
                kit::input(&self.card_headline).into_any_element(),
                headline_error,
            ))
            .child(kit::field(
                tr(bardo, Text::EndCardSecondLine),
                None,
                kit::input(&self.card_second_line).into_any_element(),
                // What is wrong with what was typed, then what to type
                // while the field holds the focus (#558): the guide's
                // link stays under an error.
                {
                    let wrong = error(CardFieldError::SecondLineTooLong);
                    let hint = self.on_field.second_line.then(|| {
                        guide::note(
                            bardo,
                            ("end-card-second-line-more", index),
                            tr(bardo, Text::EndCardSecondLineHint),
                            guide::refs::SCENES_END_CARD,
                            cx,
                        )
                    });
                    (wrong.is_some() || hint.is_some()).then(|| {
                        v_flex()
                            .gap_1()
                            .children(wrong)
                            .children(hint)
                            .into_any_element()
                    })
                },
            ))
            .child(
                kit::buttons()
                    .child(
                        kit::button(
                            ("save-end-card", index),
                            tr(bardo, Text::EndCardSave),
                            kit::Rank::Secondary,
                        )
                        .disabled(locked || !dirty)
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| {
                                this.save_card_lines(window, cx);
                            },
                        )),
                    )
                    .children(dirty.then(|| {
                        kit::button(
                            ("revert-end-card", index),
                            tr(bardo, Text::UnsavedDiscard),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| this.revert_card(window, cx),
                        ))
                    })),
            )
            .children(notice)
            .child(offer)
            .child(look)
            .children(text_place)
            .child(logo_place)
            .child(muted(cx, tr(bardo, Text::EndCardOff)));
        Some(kit::anchor(TourAnchor::Control(Control::EndCard), editor).into_any_element())
    }
}
