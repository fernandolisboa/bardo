//! Settings › Dossier, *Licenses of found media* (#439): a table with a
//! row per licence, whose terms open under it (#878).

use bardo_app::bardo_domain::{Attribution, LicenceCode};
use bardo_app::{Control, Text, TourAnchor};
use gpui_kit::component::{IconName, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, ClickEvent, Context, SharedString, div};

use super::SettingsScreen;
use crate::appearance::look;
use crate::guide;
use crate::kit::{self, TextRoles as _};
use crate::layout;
use crate::parts::{FieldHint, FormField, FormGroup};
use crate::shell::tr;

/// The columns after the licence's name, which takes the rest, in px at
/// 100%: whether it is offered (wider on a page with room for two columns
/// of fields) and whether it asks for credit. The button that opens its
/// terms takes a control's width.
const OFFERED: f32 = 180.;
const OFFERED_WITH_ROOM: f32 = 240.;
const CREDIT: f32 = 120.;

/// One licence per row: the CC versions share theirs.
fn families() -> Vec<LicenceCode> {
    let mut families: Vec<LicenceCode> = Vec::new();
    for code in LicenceCode::catalog() {
        let same = |seen: &LicenceCode| {
            matches!(
                (seen, code),
                (LicenceCode::CcBy(_), LicenceCode::CcBy(_))
                    | (LicenceCode::CcBySa(_), LicenceCode::CcBySa(_))
            )
        };
        if !families.iter().any(same) {
            families.push(code);
        }
    }
    families
}

/// What the licence's row says when opened: what its columns have no room
/// for.
fn terms(code: LicenceCode) -> Vec<Text> {
    let credit =
        (code.terms().attribution == Attribution::Required).then_some(Text::LicenceCreditRequired);
    let review = code
        .needs_review_to_approve()
        .then_some(Text::LicenceOfferedReviewed);
    review
        .into_iter()
        .chain(credit)
        .chain(
            code.conditions()
                .into_iter()
                .map(Text::LicenceConditionText),
        )
        .collect()
}

/// A row of the table: its cells in the table's columns.
fn cells(
    name: AnyElement,
    offered: AnyElement,
    credit: AnyElement,
    end: Option<AnyElement>,
    cx: &App,
) -> gpui_kit::Div {
    let offered_wide = if layout::page_form_columns(cx) > 1 {
        OFFERED_WITH_ROOM
    } else {
        OFFERED
    };
    h_flex()
        .min_w_0()
        .gap_3()
        .items_center()
        .child(div().flex_1().min_w_0().child(name))
        .child(
            div()
                .flex_none()
                .w(kit::scaled(offered_wide))
                .child(offered),
        )
        .child(div().flex_none().w(kit::scaled(CREDIT)).child(credit))
        .child(
            h_flex()
                .flex_none()
                .w(look(cx).tokens.control)
                .justify_end()
                .children(end),
        )
}

impl SettingsScreen {
    /// The licences found media may have, and *Allow ShareAlike licences*.
    pub(super) fn licences_group(&self, cx: &mut Context<Self>) -> FormGroup {
        let bardo = self.bardo.read(cx);
        let allowed = bardo.allow_share_alike();
        let share_alike = kit::checkbox(
            "settings-share-alike",
            tr(bardo, Text::SettingsShareAlike),
            allowed,
        )
        .on_click(cx.listener(|this, checked: &bool, _, cx| {
            let on = *checked;
            let saved = this
                .bardo
                .update(cx, |bardo, _| bardo.set_allow_share_alike(on));
            this.share_alike_error = saved.err().map(|_| Text::SettingsShareAlikeNotSaved);
            cx.notify();
        }));
        let head = |text: Text| {
            kit::field_note(tr(bardo, text), cx)
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .into_any_element()
        };
        let table = v_flex()
            .min_w_0()
            .child(cells(
                head(Text::LicenceColumnName),
                head(Text::LicenceColumnOffered),
                head(Text::LicenceColumnCredit),
                None,
                cx,
            ))
            .children(
                families()
                    .into_iter()
                    .enumerate()
                    .map(|(ix, code)| self.licence_row(ix, code, allowed, cx)),
            );
        FormGroup::new(tr(bardo, Text::SettingsLicencesTitle))
            .more(guide::more(bardo, guide::refs::DOSSIER_SETTINGS_LICENCES))
            .note(FieldHint::always(tr(bardo, Text::SettingsLicencesHint)))
            .field(
                FormField::unlabeled(share_alike)
                    .failed(self.share_alike_error.map(|error| tr(bardo, error)))
                    .hint(FieldHint::always(tr(bardo, Text::SettingsShareAlikeHint)))
                    .wide(),
            )
            .body(table)
            .body(kit::field_note(
                tr(bardo, Text::SettingsLicencesRefused),
                cx,
            ))
            .anchor(TourAnchor::Control(Control::SettingsLicences))
    }

    fn licence_row(
        &self,
        ix: usize,
        code: LicenceCode,
        allowed: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let t = look(cx).tokens;
        let name = tr(bardo, Text::LicenceName(code));
        let offered = if !code.offered(allowed) {
            Text::LicenceOfferedShareAlike
        } else if code.needs_review_to_approve() {
            Text::LicenceOfferedAfterReview
        } else {
            Text::LicenceOfferedYes
        };
        let credit = if code.terms().attribution == Attribution::Required {
            Text::LicenceCreditAsked
        } else {
            Text::LicenceCreditNotAsked
        };
        let terms = terms(code);
        let open = self.licences_open.contains(&code);
        let toggle = (!terms.is_empty()).then(|| {
            let (icon, says) = if open {
                (IconName::ChevronDown, Text::LicenceTermsHide)
            } else {
                (IconName::ChevronRight, Text::LicenceTermsShow)
            };
            kit::icon_button(
                ("settings-licence-terms", ix),
                icon,
                SharedString::from(bardo.text_with(says, &[("license", &name)])),
                kit::Rank::Quiet,
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                if !this.licences_open.remove(&code) {
                    this.licences_open.insert(code);
                }
                cx.notify();
            }))
            .into_any_element()
        });
        let value = |text: Text| div().text_body().child(tr(bardo, text)).into_any_element();
        v_flex()
            .min_w_0()
            .py_1()
            .border_t(t.border_width)
            .border_color(t.border)
            .child(
                cells(
                    div().text_body().child(name.clone()).into_any_element(),
                    value(offered),
                    value(credit),
                    toggle,
                    cx,
                )
                // As tall with no button as with one.
                .min_h(t.control),
            )
            .children(open.then(|| {
                v_flex().min_w_0().gap_1().pb_2().children(
                    terms
                        .into_iter()
                        // A second line stands under the words, not the dot.
                        .map(|term| {
                            h_flex()
                                .items_start()
                                .gap_1()
                                .child(kit::field_note("•", cx).flex_none())
                                .child(kit::field_note(bardo.text(term), cx).flex_1().min_w_0())
                        }),
                )
            }))
            .into_any_element()
    }
}
