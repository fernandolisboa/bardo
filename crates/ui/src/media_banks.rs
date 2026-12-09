//! Settings › Media banks (#440): each built-in media bank with what it
//! offers, its switch, its free key for the banks that need one, and
//! *Test search*; and what a search sends. The rules live in `bardo_app`
//! (`media_banks`, `set_media_bank_on`, `save_bank_key`, `bank_test`);
//! this file draws them.

use std::collections::BTreeMap;

use bardo_app::bardo_domain::{BankCode, BankFailure, KeyNeed};
use bardo_app::{BankSetting, Bardo, Control, TEST_TERM, Text, TourAnchor};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, ClickEvent, Entity, ScrollHandle, Task, Window, div};

use crate::appearance::look;
use crate::guide;
use crate::kit::{self, Tone};
use crate::shell::tr;

/// A bank's *Test search*: running, or what it found.
enum Test {
    Running(#[allow(dead_code)] Task<()>),
    Found(usize),
    Failed(BankFailure),
}

pub struct MediaBanksPanel {
    bardo: Entity<Bardo>,
    /// The Settings screen's scroll, so the tour brings parts into view.
    scroll: ScrollHandle,
    /// The key inputs of the banks that need one.
    keys: BTreeMap<BankCode, Entity<InputState>>,
    tests: BTreeMap<BankCode, Test>,
    /// Why the last change to a bank was not saved.
    errors: BTreeMap<BankCode, Text>,
    /// The banks as last read; `Err` when they could not be.
    settings: Option<Result<Vec<BankSetting>, ()>>,
}

impl MediaBanksPanel {
    pub fn new(
        bardo: Entity<Bardo>,
        scroll: ScrollHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // Read again when Bardo changes (a settings file brought keys in),
        // not on every frame: a read asks Credential Manager.
        cx.observe(&bardo, |this, _, cx| {
            this.settings = None;
            cx.notify();
        })
        .detach();
        let hint = tr(bardo.read(cx), Text::BanksKeyPlaceholder);
        let keys = BankCode::ALL
            .into_iter()
            .filter(|bank| bank.key() == KeyNeed::Required)
            .map(|bank| {
                let hint = hint.clone();
                let input = cx.new(|cx| InputState::new(window, cx).masked(true).placeholder(hint));
                // *Save key* follows what is typed.
                cx.subscribe(&input, |_, _, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        cx.notify();
                    }
                })
                .detach();
                (bank, input)
            })
            .collect();
        Self {
            bardo,
            scroll,
            keys,
            tests: BTreeMap::new(),
            errors: BTreeMap::new(),
            settings: None,
        }
    }

    fn set_on(&mut self, bank: BankCode, on: bool, cx: &mut Context<Self>) {
        match self.bardo.read(cx).set_media_bank_on(bank, on) {
            Ok(()) => self.errors.remove(&bank),
            Err(error) => self.errors.insert(bank, error.message()),
        };
        self.settings = None;
        cx.notify();
    }

    fn save_key(&mut self, bank: BankCode, window: &mut Window, cx: &mut Context<Self>) {
        let Some(input) = self.keys.get(&bank).cloned() else {
            return;
        };
        let text = input.read(cx).value().to_string();
        match self.bardo.read(cx).save_bank_key(bank, &text) {
            Ok(()) => {
                self.errors.remove(&bank);
                self.tests.remove(&bank);
                input.update(cx, |input, cx| input.set_value("", window, cx));
            }
            Err(error) => {
                self.errors.insert(bank, error.message());
            }
        }
        self.settings = None;
        cx.notify();
    }

    fn remove_key(&mut self, bank: BankCode, cx: &mut Context<Self>) {
        match self.bardo.read(cx).remove_bank_key(bank) {
            Ok(()) => {
                self.errors.remove(&bank);
                self.tests.remove(&bank);
            }
            Err(error) => {
                self.errors.insert(bank, error.message());
            }
        }
        self.settings = None;
        cx.notify();
    }

    /// Runs `bank`'s *Test search* off the UI thread.
    fn test(&mut self, bank: BankCode, cx: &mut Context<Self>) {
        let test = match self.bardo.read(cx).bank_test(bank) {
            Ok(Some(test)) => test,
            Ok(None) => return,
            Err(error) => {
                self.errors.insert(bank, error.message());
                cx.notify();
                return;
            }
        };
        self.errors.remove(&bank);
        let task = cx.spawn(async move |this, cx| {
            let found = cx
                .background_executor()
                .spawn(async move { test.run() })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.tests.insert(
                    bank,
                    match found {
                        Ok(count) => Test::Found(count),
                        Err(why) => Test::Failed(why),
                    },
                );
                cx.notify();
            });
        });
        self.tests.insert(bank, Test::Running(task));
        cx.notify();
    }

    /// The key row of a bank that needs one: the masked input, *Save*,
    /// *Remove* once saved, and where to get a free key.
    fn render_key(&self, setting: &BankSetting, cx: &mut Context<Self>) -> Option<AnyElement> {
        let bank = setting.bank;
        let input = self.keys.get(&bank)?;
        let bardo = self.bardo.read(cx);
        let id = bank as usize;
        let state = if setting.key_saved {
            kit::status(Tone::Success, tr(bardo, Text::BanksKeySaved), cx)
        } else {
            kit::status(Tone::Neutral, tr(bardo, Text::BanksKeyNone), cx)
        };
        let row = v_flex()
            .gap_1()
            .child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(div().text_sm().child(tr(bardo, Text::BanksKeyLabel)))
                    .child(guide::info(
                        bardo,
                        ("bank-key-info", id),
                        tr(bardo, Text::BanksKeyHint),
                        guide::refs::MEDIA_BANKS_KEYS,
                    ))
                    .child(state),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_1()
                    .items_center()
                    .child(div().flex_1().min_w_40().child(Input::new(input).small()))
                    .child(
                        Button::new(("bank-key-save", id))
                            .small()
                            .primary()
                            .label(tr(bardo, Text::BanksKeySave))
                            .disabled(input.read(cx).value().trim().is_empty())
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                this.save_key(bank, window, cx)
                            })),
                    )
                    .when(setting.key_saved, |row| {
                        row.child(
                            Button::new(("bank-key-remove", id))
                                .small()
                                .ghost()
                                .label(tr(bardo, Text::BanksKeyRemove))
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    this.remove_key(bank, cx)
                                })),
                        )
                    })
                    .children(bank.key_page().map(|page| {
                        Button::new(("bank-key-get", id))
                            .small()
                            .ghost()
                            .label(tr(bardo, Text::BanksKeyGet))
                            .on_click(move |_, _, cx| cx.open_url(page))
                    })),
            );
        Some(if bank == BankCode::Pexels {
            kit::anchor_in(
                TourAnchor::Control(Control::SettingsBankKey),
                row,
                Some(&self.scroll),
            )
            .into_any_element()
        } else {
            row.into_any_element()
        })
    }

    fn render_bank(&self, setting: &BankSetting, cx: &mut Context<Self>) -> AnyElement {
        let key = self.render_key(setting, cx);
        let bardo = self.bardo.read(cx);
        let tokens = look(cx).tokens;
        let bank = setting.bank;
        let id = bank as usize;
        let needs_key = bank.key() == KeyNeed::Required && !setting.key_saved;
        let test: Option<AnyElement> = self.tests.get(&bank).map(|test| match test {
            Test::Running(_) => h_flex()
                .gap_2()
                .items_center()
                .child(Spinner::new().small())
                .child(
                    div()
                        .text_xs()
                        .text_color(tokens.text2)
                        .child(tr(bardo, Text::BanksTesting)),
                )
                .into_any_element(),
            Test::Found(count) => kit::status(
                Tone::Success,
                if *count == 1 {
                    bardo.text_with(Text::BanksTestFoundOne, &[("term", TEST_TERM)])
                } else {
                    bardo.text_with(
                        Text::BanksTestFound,
                        &[("count", &count.to_string()), ("term", TEST_TERM)],
                    )
                },
                cx,
            )
            .into_any_element(),
            Test::Failed(why) => kit::notice(
                Tone::Warning,
                bardo.text_with(Text::PoolBankFailed(*why), &[("bank", bank.name())]),
                cx,
            )
            .into_any_element(),
        });
        let testing = matches!(self.tests.get(&bank), Some(Test::Running(_)));
        kit::card(cx)
            .p_4()
            .gap_2()
            .child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .items_center()
                    .child(kit::section_heading(bank.name()))
                    .child(if setting.on {
                        kit::status(Tone::Success, tr(bardo, Text::BanksOn), cx)
                    } else {
                        kit::status(Tone::Neutral, tr(bardo, Text::BanksOff), cx)
                    }),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(tokens.text2)
                    .child(tr(bardo, Text::BankAbout(bank))),
            )
            .children(
                self.errors
                    .get(&bank)
                    .map(|error| kit::notice(Tone::Danger, tr(bardo, *error), cx)),
            )
            .child(
                Checkbox::new(("bank-on", id))
                    .label(tr(bardo, Text::BanksSearchThis))
                    .checked(setting.on)
                    .disabled(needs_key && !setting.on)
                    .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                        this.set_on(bank, *checked, cx)
                    })),
            )
            .children(key)
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .items_center()
                    .child(
                        Button::new(("bank-test", id))
                            .small()
                            .outline()
                            .label(tr(bardo, Text::BanksTest))
                            .disabled(needs_key || testing)
                            .on_click(
                                cx.listener(move |this, _: &ClickEvent, _, cx| this.test(bank, cx)),
                            ),
                    )
                    .child(
                        Button::new(("bank-home", id))
                            .small()
                            .ghost()
                            .label(tr(bardo, Text::BanksOpenSite))
                            .on_click(move |_, _, cx| cx.open_url(bank.home())),
                    )
                    .children(test),
            )
            .into_any_element()
    }
}

impl Render for MediaBanksPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = self
            .settings
            .get_or_insert_with(|| self.bardo.read(cx).media_banks().map_err(|_| ()))
            .clone();
        let banks: Vec<AnyElement> = match &settings {
            Ok(settings) => settings
                .iter()
                .map(|setting| self.render_bank(setting, cx))
                .collect(),
            Err(_) => Vec::new(),
        };
        let bardo = self.bardo.read(cx);
        let tokens = look(cx).tokens;
        let failed = settings
            .is_err()
            .then(|| kit::notice(Tone::Danger, tr(bardo, Text::BanksNotRead), cx));
        v_flex()
            .gap_3()
            .child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(kit::section_heading(tr(bardo, Text::BanksTitle)))
                    .child(guide::info(
                        bardo,
                        "media-banks-info",
                        tr(bardo, Text::BanksHint),
                        guide::refs::MEDIA_BANKS,
                    )),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(tokens.text2)
                    .child(tr(bardo, Text::BanksHint)),
            )
            .children(failed)
            .child(kit::anchor_in(
                TourAnchor::Control(Control::SettingsMediaBanks),
                v_flex().gap_3().children(banks),
                Some(&self.scroll),
            ))
            .child(kit::anchor_in(
                TourAnchor::Control(Control::SettingsBankSent),
                kit::card(cx)
                    .p_4()
                    .gap_2()
                    .child(
                        h_flex()
                            .gap_1()
                            .items_center()
                            .child(kit::section_heading(tr(bardo, Text::BanksSentTitle)))
                            .child(guide::info(
                                bardo,
                                "media-banks-sent-info",
                                tr(bardo, Text::BanksSentBody),
                                guide::refs::MEDIA_BANKS_SENT,
                            )),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(tokens.text2)
                            .child(tr(bardo, Text::BanksSentBody)),
                    )
                    .child(
                        h_flex().child(
                            Button::new("media-banks-sent-read")
                                .small()
                                .ghost()
                                .label(tr(bardo, Text::SettingsDossierSentRead))
                                .on_click(|_, window, cx| {
                                    guide::open_section(guide::refs::PRIVACY_SHARED, window, cx)
                                }),
                        ),
                    ),
                Some(&self.scroll),
            ))
    }
}
