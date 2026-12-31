//! The Brief stage of an ad project: what this one video says about its
//! product. It shows the product and the angle the project was approved
//! from, the claims the video uses (each switchable off, and each one
//! that changed in the product since to keep, take again or leave out),
//! the offer, the call to action and the link of this video, and its
//! length. Confirming it opens the Script stage. Rules and storage live
//! in `bardo_app`; this file maps them to the screen.

use bardo_app::bardo_domain::{
    AdBrief, BriefFieldError, BriefNotReady, BriefWord, ClaimDrift, ClaimId, TypedText,
    VideoLength, VideoProjectId,
};
use bardo_app::{BriefClaimRow, BriefError, BriefView, Control, Stage, Text, TourAnchor};
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, ClickEvent, SharedString, Window, div};

use super::{ProjectsScreen, muted};
use crate::appearance::look;
use crate::guide;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::shell::tr;

/// How wide the name of a part of the angle is, so the parts line up.
const PART_NAME_WIDTH: f32 = 92.;

/// The offer, the call to action and the link, as stored.
fn words(brief: &AdBrief) -> (String, String, String) {
    let text = brief.text();
    (
        text.offer().to_owned(),
        text.call_to_action().to_owned(),
        text.link().to_owned(),
    )
}

impl ProjectsScreen {
    pub(super) fn load_brief(
        &mut self,
        id: VideoProjectId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match self.bardo.read(cx).ad_brief(id) {
            Ok(Some(view)) => {
                // Refilled only when the stored words change, so typing
                // stays.
                let stored = words(&view.brief);
                if self.brief_loaded.as_ref() != Some(&stored) {
                    let typed = self.brief_typed(cx);
                    let was = self.brief_loaded.take();
                    let was = was.as_ref();
                    for (text, input, typed, was, stored) in [
                        (
                            BriefWord::Offer,
                            &self.brief_offer,
                            typed.0,
                            was.map(|was| was.0.as_str()),
                            &stored.0,
                        ),
                        (
                            BriefWord::CallToAction,
                            &self.brief_call_to_action,
                            typed.1,
                            was.map(|was| was.1.as_str()),
                            &stored.1,
                        ),
                        (
                            BriefWord::Link,
                            &self.brief_link,
                            typed.2,
                            was.map(|was| was.2.as_str()),
                            &stored.2,
                        ),
                    ] {
                        let field = TypedText::Brief(text);
                        if let Some(text) = self.unsaved.fill(field, &typed, was, stored) {
                            input.update(cx, |input, cx| input.set_value(text, window, cx));
                        }
                    }
                    self.brief_loaded = Some(stored);
                }
                // What an earlier load failed with is over; what a change
                // to a brief on screen was refused with stays.
                if self.brief.is_none() {
                    self.brief_error = None;
                }
                self.brief = Some(view);
            }
            Ok(None) => self.brief = None,
            Err(error) => {
                self.brief = None;
                self.brief_error = Some(error.message().unwrap_or(Text::BriefNotLoaded));
            }
        }
    }

    /// The words of the form as typed.
    pub(super) fn brief_typed(&self, cx: &App) -> (String, String, String) {
        (
            self.brief_offer.read(cx).value().to_string(),
            self.brief_call_to_action.read(cx).value().to_string(),
            self.brief_link.read(cx).value().to_string(),
        )
    }

    /// Whether the form holds words not saved yet.
    fn brief_dirty(&self, cx: &App) -> bool {
        let (offer, call_to_action, link) = self.brief_typed(cx);
        self.brief_loaded.as_ref().is_some_and(|stored| {
            (offer.trim(), call_to_action.trim(), link.trim())
                != (stored.0.as_str(), stored.1.as_str(), stored.2.as_str())
        })
    }

    /// Shows how a change to the brief ended, and the brief as it is now.
    fn brief_changed(
        &mut self,
        changed: Result<AdBrief, BriefError>,
        done: Option<Text>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let ok = match changed {
            Ok(_) => {
                self.brief_errors.clear();
                self.brief_error = None;
                self.brief_notice = done;
                true
            }
            Err(error) => {
                self.brief_errors = error.field_errors().to_vec();
                self.brief_error = error.message();
                self.brief_notice = None;
                false
            }
        };
        self.load(window, cx);
        cx.notify();
        ok
    }

    /// Saves the offer, the call to action and the link. Returns whether
    /// they are saved.
    fn save_brief(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(id) = self.project else {
            return false;
        };
        let (offer, call_to_action, link) = self.brief_typed(cx);
        let saved = self
            .bardo
            .read(cx)
            .save_brief_text(id, &offer, &call_to_action, &link);
        if saved.is_ok() {
            // Shown again as stored: trimmed.
            self.brief_loaded = None;
        }
        self.brief_changed(saved, Some(Text::BriefSaved), window, cx)
    }

    /// Puts the words as saved back in the form.
    fn revert_brief(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.brief_loaded = None;
        self.brief_errors.clear();
        self.brief_error = None;
        self.brief_notice = None;
        self.load(window, cx);
        cx.notify();
    }

    /// Confirms the brief; words typed and not saved are saved first.
    fn confirm_brief(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.project else {
            return;
        };
        if self.brief_dirty(cx) && !self.save_brief(window, cx) {
            return;
        }
        let confirmed = self.bardo.read(cx).confirm_brief(id);
        self.brief_changed(confirmed, Some(Text::BriefConfirmedNotice), window, cx);
    }

    /// Opens the Script stage; words typed and not saved are saved first,
    /// and a brief they leave with something to settle stays open.
    fn brief_to_script(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.brief_dirty(cx) {
            if !self.save_brief(window, cx) {
                return;
            }
            if self
                .brief
                .as_ref()
                .is_none_or(|view| view.not_ready.is_some())
            {
                return;
            }
        }
        self.pick_stage(Stage::Script, cx);
    }

    /// Whether all the brief waits for is a call to action, and one is
    /// typed and not saved yet: confirming saves it first.
    fn brief_waits_on_typed_words(&self, view: &BriefView, cx: &App) -> bool {
        view.not_ready == Some(BriefNotReady::NoCallToAction)
            && !self.brief_call_to_action.read(cx).value().trim().is_empty()
    }

    fn change_brief_claim(
        &mut self,
        change: fn(&bardo_app::Bardo, VideoProjectId, ClaimId) -> Result<AdBrief, BriefError>,
        claim: ClaimId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.project else {
            return;
        };
        let changed = change(self.bardo.read(cx), id, claim);
        self.brief_changed(changed, None, window, cx);
    }

    /// The user read the script against the changed brief and keeps it.
    pub(super) fn keep_script_after_brief(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.project else {
            return;
        };
        match self.bardo.read(cx).keep_script_after_brief(id) {
            Ok(_) => self.error = None,
            Err(error) => self.error = error.message(),
        }
        self.load(window, cx);
        cx.notify();
    }

    /// One part of the angle: its name, then what it says.
    fn brief_part(&self, name: Text, value: AnyElement, cx: &App) -> gpui_kit::Div {
        let bardo = self.bardo.read(cx);
        h_flex()
            .gap_2()
            .items_start()
            .child(
                div()
                    .flex_none()
                    .w(kit::scaled(PART_NAME_WIDTH))
                    .pt(kit::scaled(2.))
                    .text_caption()
                    .text_color(cx.theme().muted_foreground)
                    .child(tr(bardo, name)),
            )
            .child(div().flex_1().min_w_0().text_body().child(value))
    }

    /// The product and the angle the project was approved from.
    fn render_brief_angle(&self, view: &BriefView, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let text = |text: &str| SharedString::from(text.to_owned()).into_any_element();
        let product = v_flex()
            .gap(kit::scaled(2.))
            .child(SharedString::from(view.product.brief.name().to_owned()))
            .child(
                div()
                    .text_caption()
                    .text_color(theme.muted_foreground)
                    .child(tr(bardo, Text::ProductKindName(view.product.brief.kind()))),
            );
        let card = kit::card(cx)
            .p_4()
            .gap_2()
            .child(kit::section_heading(tr(bardo, Text::BriefAngleTitle)))
            .child(self.brief_part(Text::BriefProduct, product.into_any_element(), cx));
        let Some(angle) = view.angle.as_ref() else {
            return card.into_any_element();
        };
        let idea = angle.idea();
        let framework = idea.framework();
        let format = v_flex()
            .gap(kit::scaled(2.))
            .child(tr(bardo, Text::AdFrameworkName(framework)))
            .child(
                div()
                    .text_caption()
                    .text_color(theme.muted_foreground)
                    .child(tr(bardo, Text::AdFrameworkSteps(framework))),
            );
        let said = v_flex()
            .gap(kit::scaled(2.))
            .child(SharedString::from(idea.title().to_owned()))
            .when(!idea.angle().is_empty(), |said| {
                said.child(
                    div()
                        .text_color(theme.muted_foreground)
                        .child(SharedString::from(idea.angle().to_owned())),
                )
            });
        card.child(self.brief_part(Text::ThemeAngle, said.into_any_element(), cx))
            .child(self.brief_part(Text::AdAngleFramework, format.into_any_element(), cx))
            .when(!idea.segment().is_empty(), |card| {
                card.child(self.brief_part(Text::AdAngleSegment, text(idea.segment()), cx))
            })
            .child(self.brief_part(Text::AdAngleHook, text(idea.hook()), cx))
            .into_any_element()
    }

    /// One claim the video uses, with what to do about a change to it in
    /// the product.
    fn render_brief_claim(
        &self,
        ix: usize,
        row: &BriefClaimRow,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let id = row.copy.claim;
        let act = |name: &'static str,
                   label: Text,
                   change: fn(
            &bardo_app::Bardo,
            VideoProjectId,
            ClaimId,
        ) -> Result<AdBrief, BriefError>| {
            kit::button((name, ix), tr(bardo, label), kit::Rank::Secondary).on_click(cx.listener(
                move |this, _: &ClickEvent, window, cx| {
                    this.change_brief_claim(change, id, window, cx)
                },
            ))
        };
        let leave_out = act(
            "brief-claim-off",
            Text::BriefClaimLeaveOut,
            |bardo, project, claim| bardo.set_brief_claim(project, claim, false),
        );
        let marks = h_flex()
            .flex_wrap()
            .gap_2()
            .items_center()
            // What kind of claim it is, is a fact about it, not a state.
            .child(kit::fact(
                &crate::parts::Fact::new(tr(bardo, Text::ClaimKindName(row.copy.kind))),
                cx,
            ))
            .when(row.sensitive, |marks| {
                marks.child(kit::chip(
                    Tone::Warning,
                    tr(bardo, Text::ClaimSensitive),
                    cx,
                ))
            })
            .when(row.in_angle, |marks| {
                marks.child(kit::chip(
                    Tone::Info,
                    tr(bardo, Text::BriefClaimInAngle),
                    cx,
                ))
            });
        // One the product changed since is told by its rule as well.
        let ink = match row.drift {
            Some(_) => Tone::Warning.ink(cx),
            None => look(cx).tokens.border,
        };
        let ruled = kit::about(kit::ruled(ink), ("brief-claim", ix), row.copy.text.clone())
            .gap_2()
            .child(
                div()
                    .text_body()
                    .child(SharedString::from(row.copy.text.clone())),
            );
        match &row.drift {
            None => ruled
                .child(
                    h_flex()
                        .flex_wrap()
                        .gap_3()
                        .items_center()
                        .justify_between()
                        .child(marks)
                        .child(leave_out.ghost()),
                )
                .into_any_element(),
            Some(drift) => {
                let (said, take) = match drift {
                    ClaimDrift::Edited { now } => (
                        v_flex()
                            .gap_1()
                            .child(kit::notice(
                                Tone::Warning,
                                tr(bardo, Text::BriefClaimEdited),
                                cx,
                            ))
                            .child(
                                div()
                                    .text_body()
                                    .text_color(theme.muted_foreground)
                                    .child(SharedString::from(now.clone())),
                            ),
                        Some(
                            act(
                                "brief-claim-take",
                                Text::BriefClaimTake,
                                bardo_app::Bardo::update_brief_claim,
                            )
                            .outline(),
                        ),
                    ),
                    ClaimDrift::Unconfirmed => (
                        v_flex().child(kit::notice(
                            Tone::Warning,
                            tr(bardo, Text::BriefClaimUnconfirmed),
                            cx,
                        )),
                        None,
                    ),
                };
                ruled
                    .child(marks)
                    .child(said)
                    .child(
                        h_flex()
                            .flex_wrap()
                            .gap_2()
                            .child(act(
                                "brief-claim-keep",
                                Text::BriefClaimKeep,
                                bardo_app::Bardo::keep_brief_claim,
                            ))
                            .children(take)
                            .child(leave_out.outline()),
                    )
                    .into_any_element()
            }
        }
    }

    /// The claims the video uses, and the product's other confirmed
    /// claims it could use.
    fn render_brief_claims(&self, view: &BriefView, cx: &mut Context<Self>) -> AnyElement {
        let used: Vec<AnyElement> = view
            .claims
            .iter()
            .enumerate()
            .map(|(ix, row)| self.render_brief_claim(ix, row, cx))
            .collect();
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let none = used
            .is_empty()
            .then(|| muted(cx, tr(bardo, Text::BriefClaimsNone)));
        let available = view.available.iter().enumerate().map(|(ix, claim)| {
            let id = claim.id;
            kit::ruled(look(cx).tokens.border)
                .child(
                    h_flex()
                        .gap_3()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_body()
                                .text_color(theme.muted_foreground)
                                .child(SharedString::from(claim.text().to_owned())),
                        )
                        .child(
                            kit::button(
                                ("brief-claim-on", ix),
                                tr(bardo, Text::BriefClaimUse),
                                kit::Rank::Secondary,
                            )
                            .on_click(cx.listener(
                                move |this, _: &ClickEvent, window, cx| {
                                    this.change_brief_claim(
                                        |bardo, project, claim| {
                                            bardo.set_brief_claim(project, claim, true)
                                        },
                                        id,
                                        window,
                                        cx,
                                    )
                                },
                            )),
                        ),
                )
                .into_any_element()
        });
        let left_out = (!view.available.is_empty()).then(|| {
            div()
                .pt_1()
                .text_body()
                .font_semibold()
                .child(SharedString::from(bardo.text_with(
                    Text::BriefClaimsLeftOut,
                    &[("n", &view.available.len().to_string())],
                )))
        });
        kit::card(cx)
            .p_4()
            .gap_3()
            .child(kit::section_heading(SharedString::from(bardo.text_with(
                Text::BriefClaimsTitle,
                &[("n", &view.claims.len().to_string())],
            ))))
            .child(muted(cx, tr(bardo, Text::BriefClaimsHint)))
            .children(none)
            .children(used)
            .children(left_out)
            .children(available.collect::<Vec<_>>())
            .into_any_element()
    }

    /// The offer, the call to action, the link and the length of this
    /// video.
    fn render_brief_words(&self, view: &BriefView, cx: &mut Context<Self>) -> AnyElement {
        let dirty = self.brief_dirty(cx);
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let error = |field: BriefFieldError| -> Option<AnyElement> {
            self.brief_errors.contains(&field).then(|| {
                div()
                    .text_caption()
                    .text_color(theme.danger)
                    .child(tr(bardo, Text::BriefFieldError(field)))
                    .into_any_element()
            })
        };
        let length = kit::segmented(
            "brief-length",
            VideoLength::ALL.map(|length| tr(bardo, Text::VideoLengthName(length))),
            VideoLength::ALL
                .into_iter()
                .position(|length| view.project.length == Some(length)),
            cx.listener(|this, picked: &usize, window, cx| {
                if let Some(length) = VideoLength::ALL.get(*picked) {
                    this.set_length(Some(*length), window, cx);
                }
            }),
            cx,
        );
        kit::card(cx)
            .p_4()
            .gap_4()
            .child(
                kit::buttons()
                    .child(kit::section_heading(tr(bardo, Text::BriefWordsTitle)))
                    .children(dirty.then(|| self.unsaved_chip("brief-unsaved", cx))),
            )
            .child(kit::field(
                tr(bardo, Text::ProductOffer),
                None,
                kit::input(&self.brief_offer).into_any_element(),
                error(BriefFieldError::OfferTooLong),
            ))
            .child(kit::field(
                tr(bardo, Text::ProductCallToAction),
                None,
                kit::input(&self.brief_call_to_action).into_any_element(),
                error(BriefFieldError::CallToActionTooLong),
            ))
            .child(kit::field(
                tr(bardo, Text::BriefLink),
                None,
                kit::input(&self.brief_link).into_any_element(),
                error(BriefFieldError::LinkTooLong),
            ))
            .child(
                kit::buttons()
                    .child(
                        kit::button(
                            "save-brief",
                            tr(bardo, Text::BriefSave),
                            kit::Rank::Secondary,
                        )
                        .disabled(!dirty)
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| {
                                this.save_brief(window, cx);
                            },
                        )),
                    )
                    .children(dirty.then(|| {
                        kit::button(
                            "revert-brief",
                            tr(bardo, Text::UnsavedDiscard),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| this.revert_brief(window, cx),
                        ))
                    })),
            )
            .child(kit::field(
                tr(bardo, Text::ProjectLength),
                None,
                h_flex().child(length).into_any_element(),
                // A choice of buttons holds no focus: its hint always
                // shows (#558).
                Some(
                    guide::note(
                        bardo,
                        "brief-length-more",
                        tr(bardo, Text::BriefLengthHint),
                        guide::refs::BRIEF_WORDS,
                        cx,
                    )
                    .into_any_element(),
                ),
            ))
            .into_any_element()
    }

    /// The page's foot: confirming the brief with what stands in the way
    /// beside it, or, once confirmed, the way to the script. It stays in
    /// sight as the page scrolls (#968).
    pub(super) fn brief_foot(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let view = self.brief.as_ref()?;
        let confirmed = view.standing.confirmed;
        let typed = self.brief_waits_on_typed_words(view, cx);
        let ready = view.not_ready.is_none() || typed;
        let bardo = self.bardo.read(cx);
        let mut said: Vec<AnyElement> = Vec::new();
        if let Some(error) = self.brief_error {
            said.push(kit::said(Tone::Danger, error, bardo, cx).into_any_element());
        }
        if let Some(reason) = view.not_ready.filter(|_| !typed) {
            let missing = tr(bardo, Text::BriefNotReady(reason));
            said.push(kit::notice(Tone::Warning, missing, cx).into_any_element());
        }
        if let Some(notice) = self.brief_notice {
            said.push(kit::said(Tone::Success, notice, bardo, cx).into_any_element());
        }
        if said.is_empty() && confirmed {
            let chip = kit::chip(Tone::Success, tr(bardo, Text::BriefConfirmed), cx);
            said.push(h_flex().child(chip).into_any_element());
        }
        let lead = kit::lead_if(ready, kit::Lead::NextStep);
        let button = if confirmed {
            kit::button("brief-to-script", tr(bardo, Text::BriefToScript), lead).on_click(
                cx.listener(|this, _: &ClickEvent, window, cx| this.brief_to_script(window, cx)),
            )
        } else {
            kit::button("confirm-brief", tr(bardo, Text::BriefConfirm), lead)
                .disabled(!ready)
                .on_click(
                    cx.listener(|this, _: &ClickEvent, window, cx| this.confirm_brief(window, cx)),
                )
        };
        let said = (!said.is_empty()).then(|| v_flex().gap_1().children(said).into_any_element());
        let button = div()
            .debug_selector(|| "brief-lead".to_owned())
            .child(button);
        let bar = kit::save_bar(Vec::new(), button, said, None);
        let anchor = TourAnchor::Control(Control::BriefConfirm);
        Some(kit::anchor(anchor, bar).into_any_element())
    }

    /// The Brief stage of an ad project.
    pub(super) fn brief_page(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(view) = self.brief.clone() else {
            let bardo = self.bardo.read(cx);
            return vec![
                kit::notice(
                    Tone::Danger,
                    tr(bardo, self.brief_error.unwrap_or(Text::BriefNotLoaded)),
                    cx,
                )
                .into_any_element(),
            ];
        };
        self.drawn.note(|drawn| {
            drawn.brief = true;
            drawn.brief_confirm = !view.standing.confirmed;
        });
        let scroll = Some(&self.page_scroll);
        let tagged = |anchor: TourAnchor, element: AnyElement| {
            kit::anchor_in(anchor, element, scroll).into_any_element()
        };
        let angle = self.render_brief_angle(&view, cx);
        let claims = self.render_brief_claims(&view, cx);
        let words = self.render_brief_words(&view, cx);
        let bardo = self.bardo.read(cx);
        let title = v_flex()
            .gap_1()
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(kit::section_heading(tr(
                        bardo,
                        Text::StageName(Stage::Brief),
                    ))),
            )
            .children((!view.standing.confirmed).then(|| muted(cx, tr(bardo, Text::BriefHint))));
        let after =
            (view.standing.confirmed).then(|| muted(cx, tr(bardo, Text::BriefAfterConfirm)));
        [
            title.into_any_element(),
            tagged(TourAnchor::Control(Control::BriefAngle), angle),
            tagged(TourAnchor::Control(Control::BriefClaims), claims),
            tagged(TourAnchor::Control(Control::BriefWords), words),
        ]
        .into_iter()
        .chain(after)
        .collect()
    }
}
