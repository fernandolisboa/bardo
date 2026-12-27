//! What a new narration asks before it starts, whichever way it is made
//! (generated, an imported recording, a capture): whether to put the
//! scenes' paid images and clips out of date, then whether to go past a
//! budget.

use bardo_app::{BudgetConsent, PicturesAtStake, PicturesConsent, SpendEstimate, Text};
use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, ClickEvent, ElementId, SharedString, Window, div};

use super::ProjectsScreen;
use crate::kit;
use crate::kit::TextRoles as _;
use crate::parts::Price;
use crate::shell::tr;
use crate::spend::budget_question;

/// How a new narration is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NarrationWay {
    Generate,
    Recording,
    Capture,
}

impl NarrationWay {
    fn id(self) -> &'static str {
        match self {
            NarrationWay::Generate => "narration",
            NarrationWay::Recording => "import",
            NarrationWay::Capture => "capture",
        }
    }
}

/// What a new narration waits for the user to answer.
#[derive(Debug, Clone)]
pub(super) enum NarrationAsk {
    /// The scenes hold images or clips, which it puts out of date.
    Pictures(PicturesAtStake),
    /// It reaches a budget. The answer about the pictures, given before
    /// with what the user saw, goes along when they confirm; the app asks
    /// again when something else is at stake by then.
    Budget(PicturesConsent, SpendEstimate),
}

impl ProjectsScreen {
    fn start_narration(
        &mut self,
        way: NarrationWay,
        pictures: PicturesConsent,
        consent: BudgetConsent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match way {
            NarrationWay::Generate => self.generate_narration(pictures, consent, window, cx),
            NarrationWay::Recording => self.import_recording(pictures, consent, window, cx),
            NarrationWay::Capture => self.import_capture(pictures, consent, window, cx),
        }
    }

    fn drop_narration_ask(&mut self, way: NarrationWay, cx: &mut Context<Self>) {
        match way {
            NarrationWay::Generate => {
                self.narration_ask = None;
                cx.notify();
            }
            NarrationWay::Recording => self.cancel_recording(cx),
            NarrationWay::Capture => self.cancel_capture(cx),
        }
    }

    /// What making a narration `way` costs, for the button that goes on.
    fn way_price(&self, way: NarrationWay, cx: &Context<Self>) -> Option<Price> {
        match way {
            NarrationWay::Generate => {
                let estimate = self.narration.as_ref()?.estimate.as_ref()?;
                self.narration_price(estimate, cx)
            }
            NarrationWay::Recording => self.checked_price(&self.recording.as_ref()?.1, true, cx),
            NarrationWay::Capture => self.checked_price(&self.capture.chosen.as_ref()?.1, true, cx),
        }
    }

    /// The card that asks `ask` about a narration made `way`.
    pub(super) fn narration_question(
        &self,
        way: NarrationWay,
        ask: &NarrationAsk,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let id = way.id();
        let cancel = cx.listener(move |this, _: &ClickEvent, _, cx| {
            this.drop_narration_ask(way, cx);
        });
        match ask {
            NarrationAsk::Budget(pictures, estimate) => {
                let pictures = *pictures;
                budget_question(
                    format!("{id}-budget"),
                    bardo,
                    estimate,
                    cx,
                    cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.start_narration(way, pictures, BudgetConsent::Confirmed, window, cx)
                    }),
                    cancel,
                )
            }
            NarrationAsk::Pictures(stake) => {
                let text = if stake.can_fit {
                    Text::NarrationOutdatesFit
                } else {
                    Text::NarrationOutdatesReplan
                };
                let question = bardo.text_with(
                    text,
                    &[
                        ("images", &stake.pictures.images.to_string()),
                        ("clips", &stake.pictures.clips.to_string()),
                    ],
                );
                // Fitting keeps the pictures; planning again loses them.
                let seen = *stake;
                let asked: kit::Asked = match stake.can_fit {
                    true => kit::Lead::Decision.into(),
                    false => kit::Rank::Danger.into(),
                };
                let confirm = kit::paid(
                    ElementId::Name(format!("{id}-pictures-confirm").into()),
                    tr(bardo, Text::NarrationOutdatesConfirm),
                    asked,
                    self.way_price(way, cx),
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.start_narration(
                        way,
                        PicturesConsent::Confirmed(seen),
                        BudgetConsent::Ask,
                        window,
                        cx,
                    )
                }));

                kit::card(cx)
                    .p_3()
                    .gap_2()
                    .border_color(cx.theme().warning)
                    .child(div().text_body().child(SharedString::from(question)))
                    .child(
                        h_flex().gap_2().flex_wrap().child(
                            confirm.beside(
                                kit::button(
                                    ElementId::Name(format!("{id}-pictures-cancel").into()),
                                    tr(bardo, Text::NarrationOutdatesCancel),
                                    kit::Rank::Quiet,
                                )
                                .on_click(cancel),
                            ),
                        ),
                    )
                    .into_any_element()
            }
        }
    }
}
