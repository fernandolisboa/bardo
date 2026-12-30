//! Settings › Keys and plans as a list (issue #906): a row for each
//! provider's key and each plan, with what it is for, whether it is saved
//! and one button. The button opens the row in place, on the field with
//! its test, its notes and its links; one row is open at a time.
//! Settings › This project lists its own keys in the same rows (#973).

use std::cell::Cell;
use std::rc::Rc;

use bardo_app::bardo_domain::{BytePlusField, KeyCheckOutcome, Provider};
use bardo_app::{
    Bardo, Control, KeyState, ProviderKeyStatus, SettingsTab, Text, TextRole, TourAnchor,
};
use gpui_kit::component::input::InputState;
use gpui_kit::component::{IconName, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, Entity, FocusHandle, FontWeight, Pixels, ScrollHandle,
    SharedString, Window, div,
};

use super::{SettingsScreen, outcome_tone};
use crate::appearance::look;
use crate::kit::{self, TextRoles as _, Tone};
use crate::parts::{FormField, FormGroup};
use crate::shell::tr;
use crate::{guide, layout};

/// The provider's name in a row with room for what it is for beside it,
/// in px at 100%.
const NAME: f32 = 144.;

/// The rows of a list of keys: which one is open, and the keyboard's way in
/// and out of it.
pub(crate) struct Rows {
    /// The one open.
    open: Option<Provider>,
    /// The one opened last, which `focus` is on.
    last: Option<Provider>,
    /// Takes the keyboard as the row closes, so Tab goes on from it.
    focus: FocusHandle,
    /// The row was just opened: it comes into view.
    revealed: Rc<Cell<bool>>,
}

/// One row, before it is drawn.
pub(crate) struct Row {
    provider: Provider,
    /// Its state in a word or two.
    state: AnyElement,
    /// What the button of a closed row says.
    action: Text,
    /// Whether the open row says more of the state than its word does.
    tells: bool,
    /// What is wrong with the key, under the closed row; the open one says
    /// it under its field.
    wrong: Option<SharedString>,
    field: FormField,
    /// A link under the open row's field.
    link: Option<AnyElement>,
}

impl Row {
    /// The row of a key, which says `none` while there is no key and
    /// `saved` once there is one.
    pub(crate) fn of_key(
        status: &ProviderKeyStatus,
        none: Text,
        saved: Text,
        field: FormField,
        bardo: &Bardo,
        cx: &App,
    ) -> Self {
        // A test that failed says so on the closed row too: the key is
        // saved, and does not work.
        let failed = status
            .last_check
            .as_ref()
            .map(|check| check.outcome)
            .filter(|outcome| *outcome != KeyCheckOutcome::Valid);
        let state = match (&status.state, failed) {
            (KeyState::NotSet, _) => {
                kit::chip_with(Tone::Neutral, IconName::Minus, tr(bardo, none), cx)
                    .into_any_element()
            }
            (KeyState::Unreadable, _) => {
                kit::chip(Tone::Danger, tr(bardo, Text::KeyRowUnread), cx).into_any_element()
            }
            (KeyState::Saved { .. }, Some(outcome)) => {
                kit::chip(outcome_tone(outcome), tr(bardo, Text::KeyRowFailed), cx)
                    .into_any_element()
            }
            (KeyState::Saved { .. }, None) => {
                kit::chip(Tone::Success, tr(bardo, saved), cx).into_any_element()
            }
        };
        Self {
            provider: status.provider,
            state,
            action: match status.state {
                KeyState::NotSet => Text::KeyRowAdd,
                _ => Text::KeyRowChange,
            },
            // The last letters of a saved key; the others say it all in a
            // word.
            tells: matches!(status.state, KeyState::Saved { .. }),
            wrong: None,
            field,
            link: None,
        }
    }

    /// A closed row over words typed in it says so in place of its state,
    /// which is back once they are saved or gone.
    pub(crate) fn unsaved(mut self, unsaved: bool, bardo: &Bardo, cx: &App) -> Self {
        if unsaved {
            let chip = kit::chip(Tone::Warning, tr(bardo, Text::ScriptUnsaved), cx);
            let code = self.provider.code();
            self.state = chip
                .debug_selector(move || format!("key-row-unsaved-{code}"))
                .into_any_element();
        }
        self
    }

    pub(crate) fn wrong(mut self, wrong: Option<SharedString>) -> Self {
        self.wrong = wrong;
        self
    }
}

impl Rows {
    pub(crate) fn new(cx: &App) -> Self {
        Self {
            open: None,
            last: None,
            focus: cx.focus_handle(),
            revealed: Rc::default(),
        }
    }

    /// The row the user opened.
    pub(crate) fn opened(&self) -> Option<Provider> {
        self.open
    }

    /// Opens the row of `provider`, with the keyboard in `input`, else on
    /// the row.
    pub(crate) fn open(
        &mut self,
        provider: Provider,
        input: Option<Entity<InputState>>,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.show(provider);
        match input {
            Some(input) => input.update(cx, |input, cx| input.focus(window, cx)),
            None => self.focus.focus(window, cx),
        }
    }

    /// Opens the row of `provider` and leaves the keyboard where it is.
    pub(crate) fn show(&mut self, provider: Provider) {
        self.open = Some(provider);
        self.last = Some(provider);
        self.revealed.set(true);
    }

    pub(crate) fn close(&mut self) {
        self.open = None;
    }

    /// Closes the row that is open, with the keyboard on its button;
    /// `false` when none is.
    pub(crate) fn leave(&mut self, window: &mut Window, cx: &mut App) -> bool {
        if self.open.take().is_none() {
            return false;
        }
        // The button keeps its focus to itself: it is the first stop after
        // the row.
        self.focus.focus(window, cx);
        window.focus_next(cx);
        true
    }

    /// Draws `row`, the `first` of its group or not, with the row of `open`
    /// open; `button` is what [`button_width`] says.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw(
        &self,
        row: Row,
        first: bool,
        open: Option<Provider>,
        button: Pixels,
        scroll: &ScrollHandle,
        on_toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
        bardo: &Bardo,
        cx: &App,
    ) -> AnyElement {
        let Row {
            provider,
            state,
            action,
            tells,
            wrong,
            mut field,
            link,
        } = row;
        let open = open == Some(provider);
        let t = look(cx).tokens;
        let name = tr(bardo, Text::ProviderName(provider));
        let brief = tr(bardo, Text::ProviderBrief(provider));
        // Open, the row says all of the state over its field.
        let whole = field.info.take().filter(|_| tells);
        let says = tr(bardo, if open { Text::KeyRowClose } else { action });
        let toggle = kit::button(
            SharedString::from(format!("key-row-{}", provider.code())),
            says.clone(),
            if open {
                kit::Rank::Quiet
            } else {
                kit::Rank::Secondary
            },
        )
        .w(button)
        .accessibility_label(SharedString::from(format!("{says}: {name}")))
        .on_click(on_toggle);
        let beside = layout::page_form_columns(cx) > 1;
        let named = div()
            .min_w_0()
            .text_body()
            .font_semibold()
            .child(name.clone());
        let brief = div()
            .min_w_0()
            .text_color(t.text2)
            .map(|brief| {
                if beside {
                    brief.flex_1().text_body()
                } else {
                    brief.text_caption()
                }
            })
            .child(brief);
        let told = if beside {
            h_flex()
                .flex_1()
                .min_w_0()
                .gap_3()
                .items_center()
                .child(named.flex_none().w(kit::scaled(NAME)))
                .child(brief)
        } else {
            v_flex().flex_1().min_w_0().child(named).child(brief)
        };
        let head = h_flex()
            .min_w_0()
            .min_h(t.control)
            .gap_3()
            .items_center()
            .child(told)
            .child(
                h_flex()
                    .flex_none()
                    .gap_2()
                    .items_center()
                    .child(state)
                    .child(toggle),
            );
        let anchor = field.anchor.take();
        field.label = None;
        let body = open.then(|| {
            v_flex()
                .min_w_0()
                .gap_2()
                .pt_1()
                .pb_2()
                .children(whole.map(|whole| {
                    h_flex()
                        .debug_selector(|| "key-row-whole".into())
                        .min_w_0()
                        .child(whole)
                }))
                .child(kit::form_field(
                    field,
                    (provider as usize, 0),
                    Some(scroll),
                    cx,
                ))
                .children(link.map(|link| h_flex().child(link)))
        });
        let drawn = v_flex()
            .relative()
            .min_w_0()
            .py(kit::scaled(6.))
            .when(!first, |row| {
                row.border_t(t.border_width).border_color(t.border)
            })
            .when(self.last == Some(provider), |row| {
                row.track_focus(&self.focus)
            })
            .children(open.then(|| kit::reveal_once(Rc::clone(&self.revealed), Some(scroll))))
            .child(head)
            .children(
                wrong
                    .filter(|_| !open)
                    .map(|wrong| kit::field_error(wrong, cx)),
            )
            .children(body)
            .children(kit::sought(Some(&name), Some(scroll), cx));
        match anchor {
            Some(anchor) => kit::anchor_in(anchor, drawn, Some(scroll)).into_any_element(),
            None => drawn.into_any_element(),
        }
    }
}

/// How wide a row's button is, for the widest thing one says: the buttons
/// and the states beside them stand in columns.
pub(crate) fn button_width(bardo: &Bardo, window: &mut Window, cx: &App) -> Pixels {
    let widest = [
        Text::KeyRowAdd,
        Text::KeyRowChange,
        Text::KeyRowClose,
        Text::PlanRowSetUp,
        Text::PlanRowDetails,
    ]
    .into_iter()
    .map(|says| {
        let says = bardo.text(says);
        kit::text_width(
            &says,
            TextRole::Body,
            FontWeight::SEMIBOLD,
            None,
            window,
            cx,
        )
    })
    .fold(Pixels::ZERO, Pixels::max);
    let t = look(cx).tokens;
    let around = (t.control_pad * 2.).to_pixels(window.rem_size());
    (widest + around + t.border_width * 2.).ceil()
}

impl SettingsScreen {
    /// Settings › Keys and plans: the providers' keys, then the plans
    /// Bardo signs in to instead of a key.
    pub(super) fn render_keys(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let button = button_width(self.bardo.read(cx), window, cx);
        let statuses = self.bardo.read(cx).provider_keys();
        let first_saved = statuses
            .iter()
            .position(|status| matches!(status.state, KeyState::Saved { .. }));
        let open = self.open_row(cx);
        let keys: Vec<AnyElement> = statuses
            .into_iter()
            .enumerate()
            .map(|(ix, status)| {
                let row = self.key_row(status, ix == 0, Some(ix) == first_saved, cx);
                self.draw_row(row, ix == 0, open, button, cx)
            })
            .collect();
        let mut plans: Vec<Row> = self
            .bardo
            .read(cx)
            .plans()
            .into_iter()
            .enumerate()
            .map(|(ix, status)| {
                let provider = status.provider;
                let set = status.state != bardo_app::PlanState::NotConnected;
                let field = self.plan_field(status, ix == 0, cx);
                self.plan_row_of(provider, set, field, cx)
            })
            .collect();
        let claude = self.bardo.read(cx).claude_plan();
        let set = claude.outcome.is_some();
        let field = self.claude_plan_field(cx);
        plans.push(self.plan_row_of(Provider::ClaudePlan, set, field, cx));
        let google = self.bardo.read(cx).google_plan();
        let set = google.outcome.is_some();
        let field = self.google_plan_field(cx);
        plans.push(self.plan_row_of(Provider::GooglePlan, set, field, cx));
        let plans: Vec<AnyElement> = plans
            .into_iter()
            .enumerate()
            .map(|(ix, row)| self.draw_row(row, ix == 0, open, button, cx))
            .collect();
        let bardo = self.bardo.read(cx);
        // Where the keys are kept, and what a plan is, are sentences of the
        // help menu.
        let kept = FormGroup::new(tr(bardo, Text::ProviderKeysTitle))
            .body(v_flex().min_w_0().children(keys))
            .head_anchor(TourAnchor::Control(Control::KeysKept));
        let plans = FormGroup::new(tr(bardo, Text::PlansTitle))
            .more(guide::more(bardo, guide::refs::KEYS_PLANS))
            .body(v_flex().min_w_0().children(plans));
        self.tab_form_split(vec![kept, plans], 1, cx)
    }

    /// The row that is open: the one a tour or a pointer needs, else the
    /// one the user opened.
    fn open_row(&self, cx: &App) -> Option<Provider> {
        self.lit_row(cx).or(self.key_rows.opened())
    }

    fn lit_row(&self, cx: &App) -> Option<Provider> {
        let statuses = || self.bardo.read(cx).provider_keys().into_iter();
        let first = || statuses().next().map(|status| status.provider);
        match self.lit(cx)? {
            Control::KeyCard | Control::KeySetup => first(),
            Control::KeyTest => statuses()
                .find(|status| matches!(status.state, KeyState::Saved { .. }))
                .map(|status| status.provider)
                .or_else(first),
            Control::PlanCard => self
                .bardo
                .read(cx)
                .plans()
                .first()
                .map(|plan| plan.provider),
            Control::ChatGptPlanCard => Some(Provider::ChatGptPlan),
            Control::ClaudePlanCard => Some(Provider::ClaudePlan),
            Control::GooglePlanCard => Some(Provider::GooglePlan),
            _ => None,
        }
    }

    fn key_row(
        &self,
        status: ProviderKeyStatus,
        first: bool,
        first_saved: bool,
        cx: &mut Context<Self>,
    ) -> Row {
        let field = self.key_field(status.clone(), first, first_saved, false, cx);
        let bardo = self.bardo.read(cx);
        Row::of_key(
            &status,
            Text::KeyRowNone,
            Text::KeyRowSaved,
            field,
            bardo,
            cx,
        )
    }

    /// A plan's row: its state is already a word or two.
    fn plan_row_of(
        &self,
        provider: Provider,
        set: bool,
        mut field: FormField,
        cx: &mut Context<Self>,
    ) -> Row {
        // The plan's side of a route is chosen where the work is given out.
        let route = matches!(
            provider,
            Provider::ClaudePlan | Provider::GooglePlan | Provider::ChatGptPlan
        )
        .then(|| {
            kit::link(
                SharedString::from(format!("plan-route-{}", provider.code())),
                tr(self.bardo.read(cx), Text::PlanRouteLink),
            )
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                this.show_tab(SettingsTab::Work, cx);
                this.places.screen.focus(window, cx);
            }))
            .into_any_element()
        });
        Row {
            provider,
            state: field
                .info
                .take()
                .unwrap_or_else(|| gpui_kit::Empty.into_any_element()),
            action: if set {
                Text::PlanRowDetails
            } else {
                Text::PlanRowSetUp
            },
            tells: false,
            wrong: None,
            field,
            link: route,
        }
    }

    fn draw_row(
        &self,
        row: Row,
        first: bool,
        open: Option<Provider>,
        button: Pixels,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let provider = row.provider;
        let toggle = cx.listener(move |this, _: &ClickEvent, window, cx| {
            if this.open_row(cx) == Some(provider) {
                this.key_rows.close();
                cx.notify();
            } else {
                this.open_key_row(provider, true, window, cx);
            }
        });
        let bardo = self.bardo.read(cx);
        self.key_rows
            .draw(row, first, open, button, &self.scroll, toggle, bardo, cx)
    }

    #[cfg(test)]
    pub(crate) fn shown_for_tests(&self) -> (SettingsTab, Option<Provider>) {
        (self.tab, self.key_rows.open)
    }

    /// Opens the row of `provider`, with the keyboard in its field when
    /// `typing`, else on the row.
    pub(crate) fn open_key_row(
        &mut self,
        provider: Provider,
        typing: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // What is being filled in stays, should the window get narrower.
        self.open_over_list();
        let input = self.key_input(provider).filter(|_| typing).cloned();
        self.key_rows.open(provider, input, window, cx);
        cx.notify();
    }

    /// The first field of `provider`'s key; a plan has none.
    pub(super) fn key_input(&self, provider: Provider) -> Option<&Entity<InputState>> {
        if provider == Provider::BytePlus {
            Some(self.byteplus.input(BytePlusField::ALL[0]))
        } else {
            self.rows.get(&provider).map(|row| &row.input)
        }
    }

    /// Opens the row called `name`, as the search lists it.
    pub(super) fn open_row_named(
        &mut self,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let bardo = self.bardo.read(cx);
        let provider = Provider::ALL
            .into_iter()
            .find(|provider| bardo.text(Text::ProviderName(*provider)) == name);
        if let Some(provider) = provider {
            self.open_key_row(provider, false, window, cx);
        }
    }

    /// Closes the row that is open, with the keyboard on its button;
    /// `false` when none is.
    pub(super) fn close_row(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let left = match self.tab {
            SettingsTab::Keys => self.key_rows.leave(window, cx),
            SettingsTab::Project => self
                .project_keys
                .update(cx, |keys, cx| keys.leave_row(window, cx)),
            _ => false,
        };
        if left {
            cx.notify();
        }
        left
    }
}
