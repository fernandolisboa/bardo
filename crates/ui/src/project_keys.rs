//! Settings › This project (issue #343): the open project's own API key
//! per provider, which pays for the project's work in place of the app's,
//! and the monthly budget for what each own key pays. They are the rows of
//! Settings › Keys and plans (#973): one opens at a time, on its field.
//!
//! The rules live in `bardo_app` (`project_keys`, `save_project_key`,
//! `set_project_budget`); this file draws them and maps clicks to them.

use std::collections::HashMap;

use bardo_app::bardo_domain::{
    ApiKey, ApiKeyError, BYTEPLUS_DEFAULT_REGION, BytePlusCredentials, BytePlusField,
    BytePlusFieldError, Money, ProjectId, Provider,
};
use bardo_app::{Bardo, Control, KeyState, ProjectKeyStatus, Text, TourAnchor};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{Disableable as _, IconName, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Entity, FocusHandle, ScrollHandle, SharedString, Subscription,
    Task, Window, div,
};

use crate::amounts::{Amounts, Of};
use crate::appearance::look;
use crate::guide;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::layout;
use crate::parts::{FieldHint, Form, FormField, FormGroup};
use crate::settings::keys::{Row, Rows, button_width};
use crate::shell::tr;

/// What the panel holds for one provider besides what `Bardo` knows.
struct Typed {
    input: Entity<InputState>,
    /// Why the last save, removal or test did not happen.
    error: Option<Text>,
    /// The key test in flight; dropping it cancels the wait for its result.
    testing: Option<Task<()>>,
}

pub struct ProjectKeysPanel {
    bardo: Entity<Bardo>,
    /// The Settings screen's scroll, so the tour brings parts into view.
    scroll: ScrollHandle,
    /// The project the inputs were typed for; another one clears them.
    project: Option<ProjectId>,
    /// The list of keys, of which one row is open.
    list: Rows,
    rows: HashMap<Provider, Typed>,
    /// BytePlus's five fields, saved together as its one key (ADR-0025).
    byteplus: Vec<(BytePlusField, Entity<InputState>)>,
    /// What its bucket and region held when last saved or emptied: they
    /// stay in their fields after a save, unlike the secrets.
    byteplus_was: HashMap<BytePlusField, SharedString>,
    byteplus_errors: Vec<BytePlusFieldError>,
    /// The budgets being typed, each in its provider's row.
    budgets: Amounts<Provider>,
    /// Around what the open row says of the budget: takes the keyboard
    /// when the button that had it goes.
    budget_focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl ProjectKeysPanel {
    pub fn new(
        bardo: Entity<Bardo>,
        scroll: ScrollHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut subscriptions = vec![cx.observe_in(&bardo, window, |this, _, window, cx| {
            this.follow_project(window, cx)
        })];
        let rows = Provider::with_keys()
            .map(|provider| {
                // Masked: a key never shows on screen, even while typed.
                let input = cx.new(|cx| InputState::new(window, cx).masked(true));
                subscriptions.push(cx.subscribe(&input, move |this, _, event, cx| {
                    if matches!(event, InputEvent::Change) {
                        this.row_mut(provider).error = None;
                        cx.notify();
                    }
                }));
                let row = Typed {
                    input,
                    error: None,
                    testing: None,
                };
                (provider, row)
            })
            .collect();
        let byteplus = BytePlusField::ALL
            .into_iter()
            .map(|field| {
                let input = cx.new(|cx| {
                    let mut input = InputState::new(window, cx).masked(field.is_secret());
                    if field == BytePlusField::Region {
                        input.set_value(BYTEPLUS_DEFAULT_REGION, window, cx);
                    }
                    input
                });
                subscriptions.push(cx.subscribe(&input, move |this, _, event, cx| {
                    if matches!(event, InputEvent::Change) {
                        this.byteplus_errors.retain(|error| error.field() != field);
                        this.row_mut(Provider::BytePlus).error = None;
                        cx.notify();
                    }
                }));
                (field, input)
            })
            .collect();
        let project = bardo.read(cx).open_project().ok().flatten().map(|p| p.id);
        Self {
            bardo,
            scroll,
            project,
            list: Rows::new(cx),
            rows,
            byteplus,
            byteplus_was: HashMap::from([(
                BytePlusField::Region,
                SharedString::from(BYTEPLUS_DEFAULT_REGION),
            )]),
            byteplus_errors: Vec::new(),
            budgets: Amounts::default(),
            budget_focus: cx.focus_handle(),
            _subscriptions: subscriptions,
        }
    }

    fn row_mut(&mut self, provider: Provider) -> &mut Typed {
        self.rows.get_mut(&provider).expect("a row per provider")
    }

    fn open_project(&self, cx: &App) -> Option<ProjectId> {
        let open = self.bardo.read(cx).open_project().ok().flatten();
        open.map(|project| project.id)
    }

    /// The project what is typed goes to: none while another one is open
    /// than the one it was typed for.
    fn typed_for(&self, cx: &App) -> Option<ProjectId> {
        self.project
            .filter(|project| self.open_project(cx) == Some(*project))
    }

    /// Another project opened: what was typed, failed or under test was
    /// for the one before. The shell says so as the project changes, which
    /// `bardo` does not always tell.
    pub(crate) fn follow_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.open_project(cx);
        if open != self.project {
            self.project = open;
            // A key typed for one project is never saved as another's.
            self.drop_typed(window, cx);
            for row in self.rows.values_mut() {
                row.testing = None;
            }
            self.list.close();
        }
        cx.notify();
    }

    /// Empties every field: no key typed is left anywhere.
    pub(crate) fn drop_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for row in self.rows.values_mut() {
            row.error = None;
            row.input
                .update(cx, |input, cx| input.set_value("", window, cx));
        }
        for (field, input) in &self.byteplus {
            let empty = match field {
                BytePlusField::Region => BYTEPLUS_DEFAULT_REGION,
                _ => "",
            };
            input.update(cx, |input, cx| input.set_value(empty, window, cx));
            self.byteplus_was.insert(*field, empty.into());
        }
        self.byteplus_errors.clear();
        self.budgets.clear();
        cx.notify();
    }

    /// Whether a key is typed for `provider` and not saved. Says that, and
    /// never what is typed.
    fn key_typed(&self, provider: Provider, cx: &App) -> bool {
        if provider == Provider::BytePlus {
            return self.byteplus.iter().any(|(field, input)| {
                let was = self.byteplus_was.get(field).map_or("", |was| was.trim());
                input.read(cx).value().trim() != was
            });
        }
        !self.rows[&provider]
            .input
            .read(cx)
            .value()
            .trim()
            .is_empty()
    }

    /// The providers with a key typed, in the order of the rows.
    fn keys_typed(&self, cx: &App) -> Vec<Provider> {
        Provider::with_keys()
            .filter(|provider| self.key_typed(*provider, cx))
            .collect()
    }

    /// The providers whose budget is open with another amount than the one
    /// saved, in the order of the rows.
    fn budgets_typed(&self, cx: &App) -> Vec<Provider> {
        Provider::with_keys()
            .filter(|provider| {
                (self.budgets.get(provider)).is_some_and(|budget| budget.is_changed(cx))
            })
            .collect()
    }

    fn byteplus_fields(&self, cx: &App) -> [SharedString; 5] {
        std::array::from_fn(|at| self.byteplus[at].1.read(cx).value())
    }

    /// What is wrong with BytePlus's fields as typed.
    fn byteplus_wrong(&self, cx: &App) -> Vec<BytePlusFieldError> {
        let fields = self.byteplus_fields(cx);
        let [key, access, secret, bucket, region] = fields.each_ref().map(|it| it.as_str());
        BytePlusCredentials::compose(key, access, secret, bucket, region)
            .err()
            .unwrap_or_default()
    }

    /// Why the key typed for `provider` cannot be saved.
    fn key_held(&self, provider: Provider, cx: &App) -> Option<Text> {
        if provider == Provider::YouTubeData && !self.bardo.read(cx).privacy_accepted() {
            return Some(Text::PrivacyNotAccepted);
        }
        if provider == Provider::BytePlus {
            // An empty field first; one that is filled in wrong says how.
            let wrong = self.byteplus_wrong(cx);
            let empty = (wrong.iter()).any(|it| matches!(it, BytePlusFieldError::Required(_)));
            return wrong.first().map(|first| match empty {
                true => Text::ApiKeyError(ApiKeyError::NotBytePlusCredentials),
                false => Text::BytePlusFieldError(*first),
            });
        }
        let typed = self.rows[&provider].input.read(cx).value();
        let error = ApiKey::parse(provider, &typed).err()?;
        Some(Text::ApiKeyError(error))
    }

    /// Why the budget typed for `provider` cannot be saved.
    fn budget_held(&self, provider: Provider, cx: &App) -> Option<Text> {
        let error = Money::parse(&self.budgets.get(&provider)?.typed(cx)).err()?;
        Some(Text::MoneyError(error))
    }

    /// Whether a key or a budget is typed and not saved (#1007).
    pub(crate) fn unsaved(&self, cx: &App) -> bool {
        !self.budgets_typed(cx).is_empty() || !self.keys_typed(cx).is_empty()
    }

    /// Why what is typed cannot be saved, and in which row.
    fn first_held(&self, cx: &App) -> Option<(Provider, Text)> {
        let key = (self.keys_typed(cx).into_iter())
            .find_map(|provider| Some((provider, self.key_held(provider, cx)?)));
        key.or_else(|| {
            (self.budgets_typed(cx).into_iter())
                .find_map(|provider| Some((provider, self.budget_held(provider, cx)?)))
        })
    }

    /// The first field to put right, in the row [`Self::show_typed`] opens.
    pub(crate) fn to_fix(&self, cx: &App) -> Option<kit::LeadTo> {
        let (provider, _) = self.first_held(cx)?;
        let key = self.key_typed(provider, cx) && self.key_held(provider, cx).is_some();
        if !key {
            let budget = self.budgets.get(&provider)?;
            return Some(kit::LeadTo::field(budget.input(), cx));
        }
        if provider != Provider::BytePlus {
            return Some(kit::LeadTo::field(self.key_input(provider), cx));
        }
        let wrong = self.byteplus_wrong(cx);
        let (_, field) = (self.byteplus.iter())
            .find(|(field, _)| wrong.iter().any(|error| error.field() == *field))?;
        Some(kit::LeadTo::field(field, cx))
    }

    pub(crate) fn save_held(&self, cx: &App) -> Option<Text> {
        self.first_held(cx).map(|(_, why)| why)
    }

    /// Saves every key and every budget typed, as their buttons do.
    pub(crate) fn save_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(project) = self.typed_for(cx) else {
            return;
        };
        for provider in self.keys_typed(cx) {
            if provider == Provider::BytePlus {
                self.save_byteplus(project, window, cx);
            } else {
                self.save(project, provider, window, cx);
            }
        }
        for provider in self.budgets_typed(cx) {
            self.save_budget(provider, window, cx);
        }
    }

    /// Opens the row with what is typed, the one that cannot be saved
    /// first, and marks what is wrong in BytePlus's fields.
    pub(crate) fn show_typed(&mut self, cx: &mut Context<Self>) {
        let held = self.first_held(cx).map(|(provider, _)| provider);
        let row = held
            .or_else(|| self.keys_typed(cx).first().copied())
            .or_else(|| self.budgets_typed(cx).first().copied());
        if held == Some(Provider::BytePlus) {
            self.byteplus_errors = self.byteplus_wrong(cx);
        }
        if let Some(provider) = row {
            self.list.show(provider);
            cx.notify();
        }
    }

    /// The row that is open: the one the tour needs, else the one the user
    /// opened.
    fn open_row(&self, statuses: &[ProjectKeyStatus], cx: &App) -> Option<Provider> {
        let lit = match self.bardo.read(cx).lit_anchor() {
            Some(TourAnchor::Control(Control::ProjectKeyCard)) => statuses.first(),
            Some(TourAnchor::Control(Control::ProjectKeyBudget)) => first_budget(statuses),
            _ => None,
        };
        lit.map(|status| status.key.provider).or(self.list.opened())
    }

    /// Opens the row of `provider` with the keyboard in its field, or
    /// closes it.
    fn toggle_row(
        &mut self,
        project: ProjectId,
        provider: Provider,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let statuses = self.bardo.read(cx).project_keys(project);
        if self.open_row(&statuses, cx) == Some(provider) {
            self.list.close();
        } else {
            let input = self.key_input(provider).clone();
            self.list.open(provider, Some(input), window, cx);
        }
        cx.notify();
    }

    /// The first field of `provider`'s key.
    pub(crate) fn key_input(&self, provider: Provider) -> &Entity<InputState> {
        if provider == Provider::BytePlus {
            &self.byteplus[0].1
        } else {
            &self.rows[&provider].input
        }
    }

    #[cfg(test)]
    pub(crate) fn budget_focus(&self) -> &FocusHandle {
        &self.budget_focus
    }

    #[cfg(test)]
    pub(crate) fn budget_input_for_tests(&self, provider: Provider) -> Entity<InputState> {
        self.budgets.get(&provider).unwrap().input().clone()
    }

    /// Fills BytePlus's fields after the first with `texts`, in order.
    #[cfg(test)]
    pub(crate) fn fill_byteplus_for_tests(
        &self,
        texts: &[&str],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for ((_, input), text) in self.byteplus.iter().skip(1).zip(texts) {
            let text = SharedString::from((*text).to_owned());
            input.update(cx, |input, cx| input.set_value(text, window, cx));
        }
    }

    #[cfg(test)]
    pub(crate) fn byteplus_input_for_tests(&self, field: BytePlusField) -> Entity<InputState> {
        let found = self.byteplus.iter().find(|(it, _)| *it == field);
        found.expect("its field").1.clone()
    }

    /// How many of BytePlus's fields say what is wrong with them.
    #[cfg(test)]
    pub(crate) fn byteplus_marked_for_tests(&self) -> usize {
        self.byteplus_errors.len()
    }

    #[cfg(test)]
    pub(crate) fn opened_for_tests(&self) -> Option<Provider> {
        self.list.opened()
    }

    /// Closes the row that is open, for another place.
    pub fn close_row(&mut self, cx: &mut Context<Self>) {
        self.list.close();
        cx.notify();
    }

    /// Closes what is open: the budget being typed, else the row, with the
    /// keyboard on the button that opens it again; `false` when neither is.
    pub fn leave_row(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let open = self.list.opened();
        if let Some(provider) = open.filter(|open| self.budgets.get(open).is_some()) {
            self.close_budget(provider, window, cx);
            return true;
        }
        let left = self.list.leave(window, cx);
        if left {
            cx.notify();
        }
        left
    }

    fn save(
        &mut self,
        project: ProjectId,
        provider: Provider,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let input = self.rows[&provider].input.clone();
        let typed = input.read(cx).value();
        let result = self.bardo.update(cx, |bardo, cx| {
            let result = bardo.save_project_key(project, provider, &typed);
            cx.notify();
            result
        });
        // The budgets every screen names once follow at once (#462).
        crate::spend::refresh_budgets(&self.bardo, cx);
        let row = self.row_mut(provider);
        match result {
            Ok(()) => {
                row.error = None;
                row.testing = None;
                input.update(cx, |input, cx| input.set_value("", window, cx));
            }
            Err(error) => row.error = Some(error.message()),
        }
        cx.notify();
    }

    fn save_byteplus(&mut self, project: ProjectId, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.byteplus_fields(cx);
        let fields = typed.each_ref().map(|it| it.as_str());
        let result = self.bardo.update(cx, |bardo, cx| {
            let result = bardo.save_project_byteplus_key(project, fields);
            cx.notify();
            result
        });
        match result {
            Ok(()) => {
                self.byteplus_errors.clear();
                for (field, input) in &self.byteplus {
                    if field.is_secret() {
                        input.update(cx, |input, cx| input.set_value("", window, cx));
                    } else {
                        self.byteplus_was
                            .insert(*field, input.read(cx).value().clone());
                    }
                }
                let row = self.row_mut(Provider::BytePlus);
                row.error = None;
                row.testing = None;
            }
            Err(error) => {
                if let bardo_app::ProviderKeyError::BytePlusFields(fields) = &error {
                    self.byteplus_errors = fields.clone();
                    let wrong = (self.byteplus.iter())
                        .find(|(field, _)| fields.iter().any(|error| error.field() == *field));
                    if let Some((_, input)) = wrong {
                        kit::lead_to(kit::LeadTo::field(input, cx), window, cx);
                    }
                }
                self.row_mut(Provider::BytePlus).error = Some(error.message());
            }
        }
        cx.notify();
    }

    fn remove(
        &mut self,
        project: ProjectId,
        provider: Provider,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let result = self.bardo.update(cx, |bardo, cx| {
            let result = bardo.remove_project_key(project, provider);
            cx.notify();
            result
        });
        // The budgets every screen names once follow at once (#462).
        crate::spend::refresh_budgets(&self.bardo, cx);
        // With no key of the project's own there is no budget to set.
        if result.is_ok() {
            self.budgets.close(&provider);
        }
        let row = self.row_mut(provider);
        row.testing = None;
        row.error = result.err().map(|error| error.message());
        // Its button goes with the key: the keyboard stays in the row.
        let input = self.key_input(provider).clone();
        input.update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }

    /// Tests the project's key on a background thread; the panel stays
    /// responsive and shows the result when it arrives.
    fn test(&mut self, project: ProjectId, provider: Provider, cx: &mut Context<Self>) {
        let test = match self.bardo.read(cx).project_key_test(project, provider) {
            Ok(test) => test,
            Err(error) => {
                self.row_mut(provider).error = Some(error.message());
                cx.notify();
                return;
            }
        };
        let bardo = self.bardo.clone();
        let task = cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { test.run() })
                .await;
            bardo.update(cx, |bardo, cx| {
                bardo.record_key_test(result);
                cx.notify();
            });
            let _ = this.update(cx, |this, cx| {
                this.row_mut(provider).testing = None;
                cx.notify();
            });
        });
        let row = self.row_mut(provider);
        row.error = None;
        row.testing = Some(task);
        cx.notify();
    }

    fn edit_budget(
        &mut self,
        provider: Provider,
        budget: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let placeholder = tr(self.bardo.read(cx), Text::BudgetPlaceholder);
        let of = Of {
            list: |this: &mut Self| &mut this.budgets,
            save: |this, provider, window, cx| this.save_budget(*provider, window, cx),
        };
        let was = budget.unwrap_or_default();
        (self.budgets).open(provider, was, placeholder, of, window, cx);
        cx.notify();
    }

    fn save_budget(&mut self, provider: Provider, window: &mut Window, cx: &mut Context<Self>) {
        let budget = self.budgets.get(&provider);
        let (Some(project), Some(budget)) = (self.typed_for(cx), budget) else {
            return;
        };
        let typed = budget.typed(cx);
        let result = self.bardo.update(cx, |bardo, cx| {
            let result = bardo.set_project_budget(project, provider, &typed);
            cx.notify();
            result
        });
        // The budgets every screen names once follow at once (#462).
        crate::spend::refresh_budgets(&self.bardo, cx);
        match result {
            Ok(()) => self.close_budget(provider, window, cx),
            Err(error) => {
                if let Some(budget) = self.budgets.get_mut(&provider) {
                    budget.error = Some(error.message());
                    kit::lead_to(kit::LeadTo::field(budget.input(), cx), window, cx);
                }
            }
        }
        cx.notify();
    }

    fn remove_budget(
        &mut self,
        project: ProjectId,
        provider: Provider,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let result = self.bardo.update(cx, |bardo, cx| {
            let result = bardo.remove_project_budget(project, provider);
            cx.notify();
            result
        });
        // The budgets every screen names once follow at once (#462).
        crate::spend::refresh_budgets(&self.bardo, cx);
        self.close_budget(provider, window, cx);
        self.row_mut(provider).error = result.err().map(|error| error.message());
    }

    /// Puts the budget's field away, with the keyboard on the budget's
    /// button.
    fn close_budget(&mut self, provider: Provider, window: &mut Window, cx: &mut Context<Self>) {
        self.budgets.close(&provider);
        self.budget_focus.focus(window, cx);
        // The button is there once the row is drawn again.
        cx.on_next_frame(window, |_, window, cx| {
            cx.on_next_frame(window, |this, window, cx| {
                if this.budget_focus.is_focused(window) {
                    window.focus_next(cx);
                }
            });
        });
        cx.notify();
    }

    /// BytePlus's five fields, each with what is wrong with it.
    fn render_byteplus_fields(&self, cx: &App) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let field = |field: BytePlusField| {
            let input = &self
                .byteplus
                .iter()
                .find(|(of, _)| *of == field)
                .expect("every field has an input")
                .1;
            let error = self
                .byteplus_errors
                .iter()
                .find(|error| error.field() == field)
                .map(|error| kit::field_error(tr(bardo, Text::BytePlusFieldError(*error)), cx));
            v_flex()
                .flex_1()
                .min_w(kit::scaled(220.))
                .gap_1()
                .child(
                    div()
                        .text_body()
                        .font_semibold()
                        .child(tr(bardo, Text::BytePlusFieldLabel(field))),
                )
                .child(kit::input(input).called(tr(bardo, Text::BytePlusFieldLabel(field))))
                .children(error)
        };
        v_flex()
            .gap_2()
            .child(
                h_flex()
                    .flex_wrap()
                    .items_start()
                    .gap_3()
                    .children(BytePlusField::ALL.map(field)),
            )
            .child(kit::field_note(tr(bardo, Text::BytePlusCardNote), cx))
            .into_any_element()
    }

    /// The budget line of a provider the project has its own key for.
    fn render_budget(
        &self,
        project: ProjectId,
        provider: Provider,
        budget: Option<bardo_app::bardo_domain::Money>,
        anchored: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let tokens = look(cx).tokens;
        let id = provider as usize;
        let body: AnyElement = if let Some(open) = self.budgets.get(&provider) {
            v_flex()
                .gap_1()
                .child(
                    h_flex()
                        .gap_2()
                        .flex_wrap()
                        .child(div().w(kit::scaled(220.)).child(
                            kit::input(open.input()).called(tr(bardo, Text::ProjectBudgetLabel)),
                        ))
                        .child(
                            kit::button(
                                ("project-save-budget", id),
                                tr(bardo, Text::SaveBudget),
                                kit::Lead::Decision,
                            )
                            .on_click(cx.listener(
                                move |this, _: &ClickEvent, window, cx| {
                                    this.save_budget(provider, window, cx)
                                },
                            )),
                        )
                        .child(
                            kit::button(
                                ("project-cancel-budget", id),
                                tr(bardo, Text::CancelBudget),
                                kit::Rank::Quiet,
                            )
                            .on_click(cx.listener(
                                move |this, _: &ClickEvent, window, cx| {
                                    this.close_budget(provider, window, cx)
                                },
                            )),
                        ),
                )
                .children(
                    open.error
                        .map(|error| kit::said(Tone::Danger, error, bardo, cx).text_caption()),
                )
                .into_any_element()
        } else {
            let typed = budget.map(|budget| bardo.amount_typed(budget));
            let amount: SharedString = match budget {
                Some(budget) => bardo
                    .text_with(
                        Text::ProjectBudgetAmount,
                        &[("budget", &bardo.money(budget))],
                    )
                    .into(),
                None => tr(bardo, Text::ProjectBudgetNone),
            };
            h_flex()
                .gap_2()
                .flex_wrap()
                .items_center()
                .child(div().text_body().text_color(tokens.text2).child(amount))
                .child(
                    kit::button(
                        ("project-edit-budget", id),
                        tr(
                            bardo,
                            if budget.is_some() {
                                Text::ChangeBudget
                            } else {
                                Text::SetBudget
                            },
                        ),
                        kit::Rank::Quiet,
                    )
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, window, cx| {
                            this.edit_budget(provider, typed.clone(), window, cx)
                        },
                    )),
                )
                .when(budget.is_some(), |line| {
                    line.child(
                        kit::button(
                            ("project-remove-budget", id),
                            tr(bardo, Text::ProjectBudgetRemove),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| {
                                this.remove_budget(project, provider, window, cx)
                            },
                        )),
                    )
                })
                .into_any_element()
        };
        let line = v_flex()
            .gap_1()
            .pt_2()
            .border_t_1()
            .border_color(tokens.border)
            .child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(
                        div()
                            .text_body()
                            .font_semibold()
                            .child(tr(bardo, Text::ProjectBudgetLabel)),
                    )
                    .child(guide::info(
                        bardo,
                        ("project-budget-info", id),
                        tr(bardo, Text::ProjectBudgetHint),
                        guide::refs::PROJECT_BUDGETS,
                    )),
            )
            .child(div().min_w_0().track_focus(&self.budget_focus).child(body));
        if anchored {
            kit::anchor_in(
                TourAnchor::Control(Control::ProjectKeyBudget),
                line,
                Some(&self.scroll),
            )
            .into_any_element()
        } else {
            line.into_any_element()
        }
    }

    fn key_field(
        &self,
        project: ProjectId,
        status: ProjectKeyStatus,
        first: bool,
        budget_anchor: bool,
        cx: &mut Context<Self>,
    ) -> FormField {
        let provider = status.key.provider;
        let id = provider as usize;
        let byteplus = (provider == Provider::BytePlus).then(|| self.render_byteplus_fields(cx));
        let own = status.key.state != KeyState::NotSet;
        let budget = (own && provider.is_paid())
            .then(|| self.render_budget(project, provider, status.budget, budget_anchor, cx));
        let bardo = self.bardo.read(cx);
        let row = &self.rows[&provider];
        let testing = row.testing.is_some();
        let saved = matches!(status.key.state, KeyState::Saved { .. });
        let state = match &status.key.state {
            KeyState::NotSet => kit::chip_with(
                Tone::Neutral,
                IconName::Minus,
                tr(bardo, Text::ProjectKeyUsesApp),
                cx,
            ),
            KeyState::Saved { hint } => kit::chip(
                Tone::Success,
                bardo.text_with(Text::KeySaved, &[("hint", hint)]),
                cx,
            ),
            // What it is in a word; the error is under the field.
            KeyState::Unreadable => kit::chip(Tone::Danger, tr(bardo, Text::KeyRowUnread), cx),
        };
        let check = status.key.last_check.filter(|_| !testing).map(|check| {
            h_flex()
                .gap_2()
                .flex_wrap()
                .child(kit::chip(
                    crate::settings::outcome_tone(check.outcome),
                    tr(bardo, Text::KeyCheckOutcome(check.outcome)),
                    cx,
                ))
                .children(check.detail.map(|detail| {
                    kit::field_note(
                        bardo.text_with(Text::KeyCheckDetail, &[("detail", &detail)]),
                        cx,
                    )
                }))
        });
        // YouTube's key waits for the privacy policy (ADR-0012).
        let consent = (provider == Provider::YouTubeData && !bardo.privacy_accepted())
            .then(|| crate::privacy::consent(&self.bardo, "project-key", cx));
        let save = kit::button(
            ("project-save-key", id),
            tr(
                bardo,
                if saved {
                    Text::ReplaceKey
                } else {
                    Text::SaveKey
                },
            ),
            kit::Rank::Secondary,
        )
        .disabled(consent.is_some())
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            if provider == Provider::BytePlus {
                this.save_byteplus(project, window, cx)
            } else {
                this.save(project, provider, window, cx)
            }
        }));
        // One field per provider: none of them is the screen's primary
        // action.
        let save = save.outline();

        let actions = h_flex()
            .gap_2()
            .flex_wrap()
            .items_center()
            .when(provider != Provider::BytePlus, |actions| {
                actions.child(
                    div().flex_1().min_w(kit::scaled(200.)).child(
                        kit::input(&row.input)
                            .called(tr(bardo, Text::ProviderKeyPlaceholder(provider))),
                    ),
                )
            })
            .child(save)
            .when(saved, |actions| {
                actions.child(
                    kit::button(
                        ("project-test-key", id),
                        tr(
                            bardo,
                            if testing {
                                Text::TestingKey
                            } else {
                                Text::TestKey
                            },
                        ),
                        kit::Rank::Secondary,
                    )
                    .loading(testing)
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, _, cx| {
                            if this.rows[&provider].testing.is_none() {
                                this.test(project, provider, cx)
                            }
                        },
                    )),
                )
            })
            .when(own, |actions| {
                actions.child(
                    kit::button(
                        ("project-remove-key", id),
                        tr(bardo, Text::RemoveKey),
                        kit::Rank::Quiet,
                    )
                    .when(status.budget.is_some(), |remove| {
                        remove.tooltip(tr(bardo, Text::ProjectKeyRemoveTip))
                    })
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, window, cx| {
                            this.remove(project, provider, window, cx)
                        },
                    )),
                )
            });
        // Right under the key: the budget has a row of its own below.
        let unread = (status.key.state == KeyState::Unreadable)
            .then(|| kit::field_error(tr(bardo, Text::ProjectKeyUnreadable), cx));
        let control =
            v_flex()
                .min_w_0()
                .gap_2()
                .children(consent)
                .children(byteplus)
                .child(actions)
                .children(unread)
                .children(check)
                // About the key, so over its budget.
                .children(row.error.map(|error| kit::field_refusal(error, bardo, cx)))
                .child(div().debug_selector(|| "project-key-purpose".into()).child(
                    kit::field_note(tr(bardo, Text::ProviderPurpose(provider)), cx),
                ))
                .children(budget.map(|budget| {
                    div()
                        .debug_selector(move || format!("project-budget-{}", provider.code()))
                        .child(budget)
                }));
        let mut field =
            FormField::new(tr(bardo, Text::ProviderName(provider)), control).info(state);
        // Five fields of its own: the whole row.
        if provider == Provider::BytePlus {
            field = field.wide();
        }
        if first {
            field = field.anchor(TourAnchor::Control(Control::ProjectKeyCard));
        }
        field
    }
}

/// The first own key that can have a budget: the one the tour lights.
fn first_budget(statuses: &[ProjectKeyStatus]) -> Option<&ProjectKeyStatus> {
    statuses
        .iter()
        .find(|status| status.key.state != KeyState::NotSet && status.key.provider.is_paid())
}

impl Render for ProjectKeysPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let open = self.bardo.read(cx).open_project().ok().flatten();
        let Some(project) = open else {
            let bardo = self.bardo.read(cx);
            return v_flex()
                .gap_3()
                .child(kit::notice(
                    Tone::Neutral,
                    tr(bardo, Text::ProjectKeysNoProjectOpen),
                    cx,
                ))
                .into_any_element();
        };
        let id = project.id;
        let statuses = self.bardo.read(cx).project_keys(id);
        let open = self.open_row(&statuses, cx);
        let budget_of = first_budget(&statuses).map(|status| status.key.provider);
        let button = button_width(self.bardo.read(cx), window, cx);
        let mut typed = self.keys_typed(cx);
        typed.extend(self.budgets_typed(cx));
        let keys: Vec<AnyElement> = statuses
            .into_iter()
            .enumerate()
            .map(|(index, status)| {
                let key = status.key.clone();
                let provider = key.provider;
                let first = index == 0;
                let field = self.key_field(id, status, first, budget_of == Some(provider), cx);
                let toggle = cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.toggle_row(id, provider, window, cx)
                });
                let bardo = self.bardo.read(cx);
                let wrong = (key.state == KeyState::Unreadable)
                    .then(|| tr(bardo, Text::ProjectKeyUnreadable));
                let row = Row::of_key(
                    &key,
                    Text::ProjectKeyUsesApp,
                    Text::ProjectKeyOwn,
                    field,
                    bardo,
                    cx,
                )
                .wrong(wrong)
                .unsaved(
                    open != Some(provider) && typed.contains(&provider),
                    bardo,
                    cx,
                );
                self.list
                    .draw(row, first, open, button, &self.scroll, toggle, bardo, cx)
            })
            .collect();
        let bardo = self.bardo.read(cx);
        let title = bardo.text_with(Text::ProjectKeysTitle, &[("name", project.name())]);
        // What the keys are for stays under the title, as it was, now
        // with the guide's link the mark beside the title had.
        let group = FormGroup::new(title)
            .more(guide::more(bardo, guide::refs::PROJECT_KEYS))
            .note(FieldHint::always(tr(bardo, Text::ProjectKeysHint)))
            .body(v_flex().min_w_0().children(keys))
            .head_anchor(TourAnchor::Control(Control::ProjectKeysKept));
        kit::form(
            Form {
                heading: None,
                notices: Vec::new(),
                groups: vec![group],
            },
            layout::page_form_columns(cx),
            Some(&self.scroll),
            cx,
        )
        .into_any_element()
    }
}
