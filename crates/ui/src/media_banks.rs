//! Settings › Media banks (#440): each built-in media bank with what it
//! offers, its switch, its free key for the banks that need one, and
//! *Test search*; the custom banks added from a description file (#443);
//! and what a search sends. The rules live in `bardo_app` (`media_banks`,
//! `custom_banks`, `set_media_bank_on`, `save_bank_key`, `bank_test`,
//! `add_custom_bank_file`); this file draws them.

use std::collections::BTreeMap;

use bardo_app::bardo_domain::{BankCode, BankFailure, CustomBankId, FoundKind, KeyNeed};
use bardo_app::{
    BankSetting, Bardo, Control, CustomBankAdded, CustomBankSetting, TEST_TERM, TestFound, Text,
    TourAnchor, description_problem,
};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, ClickEvent, Entity, PathPromptOptions, ScrollHandle, SharedString, Task, Window,
    div,
};

use crate::appearance::look;
use crate::guide;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::shell::tr;

/// A bank's *Test search*: running, or what it found.
enum Test {
    Running(#[allow(dead_code)] Task<()>),
    Found(TestFound),
    Failed(BankFailure),
}

/// What the last *Add a bank from a file* did.
enum Added {
    Done(String),
    Refused(String),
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
    /// The custom banks as last read; `Err` when they could not be.
    custom: Option<Result<Vec<CustomBankSetting>, ()>>,
    added: Option<Added>,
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
            this.custom = None;
            cx.notify();
        })
        .detach();
        let mut panel = Self {
            bardo,
            scroll,
            keys: BTreeMap::new(),
            tests: BTreeMap::new(),
            errors: BTreeMap::new(),
            settings: None,
            custom: None,
            added: None,
        };
        for bank in BankCode::ALL {
            if bank.key() == KeyNeed::Required {
                panel.key_input(bank, window, cx);
            }
        }
        panel
    }

    /// The masked key input of `bank`, made the first time it is drawn.
    fn key_input(&mut self, bank: BankCode, window: &mut Window, cx: &mut Context<Self>) {
        if self.keys.contains_key(&bank) {
            return;
        }
        let hint = tr(self.bardo.read(cx), Text::BanksKeyPlaceholder);
        let input = cx.new(|cx| InputState::new(window, cx).masked(true).placeholder(hint));
        // *Save key* follows what is typed.
        cx.subscribe(&input, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        })
        .detach();
        self.keys.insert(bank, input);
    }

    /// Asks for a description file, then adds the bank it describes.
    fn choose_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr(self.bardo.read(cx), Text::CustomBanksAdd)),
        });
        cx.spawn_in(window, async move |this, cx| {
            let path = match chosen.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Err(_)) => {
                    let _ = this.update(cx, |this, cx| {
                        let why = this
                            .bardo
                            .read(cx)
                            .text(Text::FileDialogFailed)
                            .into_owned();
                        this.added = Some(Added::Refused(why));
                        cx.notify();
                    });
                    return;
                }
                Ok(Ok(None)) | Err(_) => None,
            };
            if let Some(path) = path {
                let _ = this.update(cx, |this, cx| this.add_file(&path, cx));
            }
        })
        .detach();
    }

    fn add_file(&mut self, path: &std::path::Path, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        self.added = Some(match bardo.add_custom_bank_file(path) {
            Ok(added) => {
                let id = added.id();
                let bank = BankCode::Custom(id);
                let name = bardo.bank_name(bank);
                self.tests.remove(&bank);
                self.errors.remove(&bank);
                match added {
                    CustomBankAdded::New(_) => {
                        Added::Done(bardo.text_with(Text::CustomBankAddedNew, &[("name", &name)]))
                    }
                    CustomBankAdded::Replaced(_) => {
                        let version = bardo
                            .custom_banks()
                            .ok()
                            .and_then(|banks| banks.into_iter().find(|bank| bank.id == id))
                            .map(|bank| bank.description.version.to_string())
                            .unwrap_or_default();
                        Added::Done(bardo.text_with(
                            Text::CustomBankReplaced,
                            &[("name", &name), ("version", &version)],
                        ))
                    }
                }
            }
            Err(error) => Added::Refused(description_problem(bardo, &error)),
        });
        self.custom = None;
        self.settings = None;
        cx.notify();
    }

    fn remove(&mut self, id: CustomBankId, cx: &mut Context<Self>) {
        let bank = BankCode::Custom(id);
        match self.bardo.read(cx).remove_custom_bank(id) {
            Ok(()) => {
                self.errors.remove(&bank);
                self.tests.remove(&bank);
                self.keys.remove(&bank);
                self.added = None;
            }
            Err(error) => {
                self.errors.insert(bank, error.message());
            }
        }
        self.custom = None;
        cx.notify();
    }

    fn set_on(&mut self, bank: BankCode, on: bool, cx: &mut Context<Self>) {
        match self.bardo.read(cx).set_media_bank_on(bank, on) {
            Ok(()) => self.errors.remove(&bank),
            Err(error) => self.errors.insert(bank, error.message()),
        };
        self.settings = None;
        self.custom = None;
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
        self.custom = None;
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
        self.custom = None;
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
        // A custom bank's test is of the description it was run with: a
        // newer one added meanwhile is not noted as tested.
        let description = test.description().cloned();
        let task = cx.spawn(async move |this, cx| {
            let found = cx
                .background_executor()
                .spawn(async move { test.run() })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let (Ok(found), BankCode::Custom(id), Some(description)) =
                    (&found, bank, &description)
                    && found.count > 0
                {
                    match this.bardo.read(cx).custom_bank_tested(id, description) {
                        Ok(true) => {}
                        // Replaced while the test ran: this test says
                        // nothing of the new version.
                        Ok(false) => {
                            this.errors.insert(bank, Text::CustomBankTestNotNoted);
                        }
                        Err(_) => {
                            this.errors.insert(bank, Text::BanksNotSaved);
                        }
                    }
                }
                this.tests.insert(
                    bank,
                    match found {
                        Ok(found) => Test::Found(found),
                        Err(why) => Test::Failed(why),
                    },
                );
                this.custom = None;
                cx.notify();
            });
        });
        self.tests.insert(bank, Test::Running(task));
        cx.notify();
    }

    /// The key row of a bank that needs one: the masked input, *Save*,
    /// *Remove* once saved, and where to get a free key.
    fn render_key(
        &self,
        bank: BankCode,
        key_saved: bool,
        id: usize,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let input = self.keys.get(&bank)?;
        let bardo = self.bardo.read(cx);
        // A custom bank's key is the description's, not a free one.
        let (label, hint, guide_ref) = if bank.custom().is_some() {
            (
                Text::CustomBankKeyLabel,
                Text::CustomBankKeyHint,
                guide::refs::MEDIA_BANKS_CUSTOM,
            )
        } else {
            (
                Text::BanksKeyLabel,
                Text::BanksKeyHint,
                guide::refs::MEDIA_BANKS_KEYS,
            )
        };
        let state = if key_saved {
            kit::chip(Tone::Success, tr(bardo, Text::BanksKeySaved), cx)
        } else {
            kit::chip(Tone::Neutral, tr(bardo, Text::BanksKeyNone), cx)
        };
        let row = v_flex()
            .gap_1()
            .child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(div().text_body().child(tr(bardo, label)))
                    .child(guide::info(
                        bardo,
                        ("bank-key-info", id),
                        tr(bardo, hint),
                        guide_ref,
                    ))
                    .child(state),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_1()
                    .items_center()
                    .child(div().flex_1().min_w_40().child(kit::input(input)))
                    .child(
                        kit::button(
                            ("bank-key-save", id),
                            tr(bardo, Text::BanksKeySave),
                            kit::Rank::Secondary,
                        )
                        .disabled(input.read(cx).value().trim().is_empty())
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| this.save_key(bank, window, cx),
                        )),
                    )
                    .when(key_saved, |row| {
                        row.child(
                            kit::button(
                                ("bank-key-remove", id),
                                tr(bardo, Text::BanksKeyRemove),
                                kit::Rank::Quiet,
                            )
                            .on_click(cx.listener(
                                move |this, _: &ClickEvent, _, cx| this.remove_key(bank, cx),
                            )),
                        )
                    })
                    .children(bank.key_page().map(|page| {
                        kit::button(
                            ("bank-key-get", id),
                            tr(bardo, Text::BanksKeyGet),
                            kit::Rank::Quiet,
                        )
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

    /// What `bank`'s last *Test search* found, or that it runs; a custom
    /// bank's also lists its first results with the licence each would
    /// be offered under.
    fn render_test(&self, bank: BankCode, cx: &mut Context<Self>) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let tokens = look(cx).tokens;
        let name = bardo.bank_name(bank);
        let custom = matches!(bank, BankCode::Custom(_));
        self.tests.get(&bank).map(|test| match test {
            Test::Running(_) => h_flex()
                .gap_2()
                .items_center()
                .child(Spinner::new().small())
                .child(
                    div()
                        .text_caption()
                        .text_color(tokens.text2)
                        .child(tr(bardo, Text::BanksTesting)),
                )
                .into_any_element(),
            Test::Found(found) if custom && found.count == 0 => kit::notice(
                Tone::Warning,
                if found.left_out > 0 {
                    bardo.text_with(
                        Text::CustomBankTestLeftOut,
                        &[("count", &found.left_out.to_string()), ("term", TEST_TERM)],
                    )
                } else {
                    bardo.text_with(Text::CustomBankTestNone, &[("term", TEST_TERM)])
                },
                cx,
            )
            .into_any_element(),
            Test::Found(found) => {
                let count = found.count;
                let status = kit::chip(
                    Tone::Success,
                    if count == 1 {
                        bardo.text_with(Text::BanksTestFoundOne, &[("term", TEST_TERM)])
                    } else {
                        bardo.text_with(
                            Text::BanksTestFound,
                            &[("count", &count.to_string()), ("term", TEST_TERM)],
                        )
                    },
                    cx,
                );
                let lines = found.first.iter().filter(|_| custom).map(|result| {
                    let title = if result.title.trim().is_empty() {
                        bardo.text(Text::CustomBankUntitled).into_owned()
                    } else {
                        result.title.clone()
                    };
                    let licence = match result.licence {
                        Some(licence) => bardo.licence_label(licence),
                        None => bardo.text(Text::CustomBankTestUnoffered).into_owned(),
                    };
                    div()
                        .text_caption()
                        .text_color(tokens.text2)
                        .child(SharedString::from(bardo.text_with(
                            Text::CustomBankTestLine,
                            &[("title", &title), ("licence", &licence)],
                        )))
                });
                v_flex()
                    .gap_1()
                    .child(status)
                    .children(lines)
                    .into_any_element()
            }
            Test::Failed(why) => kit::notice(
                Tone::Warning,
                bardo.text_with(Text::PoolBankFailed(*why), &[("bank", &name)]),
                cx,
            )
            .into_any_element(),
        })
    }

    fn render_bank(&self, setting: &BankSetting, id: usize, cx: &mut Context<Self>) -> AnyElement {
        let bank = setting.bank;
        let key = self.render_key(bank, setting.key_saved, id, cx);
        let test = self.render_test(bank, cx);
        let bardo = self.bardo.read(cx);
        let tokens = look(cx).tokens;
        let needs_key = bank.key() == KeyNeed::Required && !setting.key_saved;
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
                        kit::chip(Tone::Success, tr(bardo, Text::BanksOn), cx)
                    } else {
                        kit::chip(Tone::Neutral, tr(bardo, Text::BanksOff), cx)
                    }),
            )
            .child(
                div()
                    .text_body()
                    .text_color(tokens.text2)
                    .child(tr(bardo, Text::BankAbout(bank))),
            )
            .children(
                self.errors
                    .get(&bank)
                    .map(|error| kit::notice(Tone::Danger, tr(bardo, *error), cx)),
            )
            .child(
                kit::checkbox(
                    ("bank-on", id),
                    tr(bardo, Text::BanksSearchThis),
                    setting.on,
                )
                .disabled(needs_key && !setting.on)
                .on_click(
                    cx.listener(move |this, checked: &bool, _, cx| this.set_on(bank, *checked, cx)),
                ),
            )
            .children(key)
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .items_center()
                    .child(
                        kit::button(
                            ("bank-test", id),
                            tr(bardo, Text::BanksTest),
                            kit::Rank::Secondary,
                        )
                        .disabled(needs_key || testing)
                        .on_click(
                            cx.listener(move |this, _: &ClickEvent, _, cx| this.test(bank, cx)),
                        ),
                    )
                    .child(
                        kit::button(
                            ("bank-home", id),
                            tr(bardo, Text::BanksOpenSite),
                            kit::Rank::Quiet,
                        )
                        .on_click(move |_, _, cx| cx.open_url(bank.home())),
                    )
                    .children(test),
            )
            .into_any_element()
    }

    /// A custom bank (#443): its description's name and version, what it
    /// offers and on which hosts, the licence values it maps (the
    /// description's claim), its switch, which waits for a *Test search*
    /// that finds results, its key when the description asks for one, and
    /// *Remove bank*.
    fn render_custom(
        &self,
        setting: &CustomBankSetting,
        id: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bank = setting.code();
        let description = &setting.description;
        let key = description
            .needs_key()
            .then(|| self.render_key(bank, setting.key_saved, id, cx))
            .flatten();
        let test = self.render_test(bank, cx);
        let bardo = self.bardo.read(cx);
        let tokens = look(cx).tokens;
        let needs_key = description.needs_key() && !setting.key_saved;
        let testing = matches!(self.tests.get(&bank), Some(Test::Running(_)));
        let kinds = description
            .kinds
            .iter()
            .map(|kind| {
                bardo
                    .text(match kind {
                        FoundKind::Picture => Text::CustomBankPictures,
                        FoundKind::Footage => Text::CustomBankFootage,
                    })
                    .into_owned()
            })
            .collect::<Vec<_>>()
            .join(", ");
        let licences = description
            .licences
            .iter()
            .map(|(value, licence)| format!("{value} = {}", bardo.licence_label(*licence)))
            .collect::<Vec<_>>()
            .join("; ");
        let note = |text: String| {
            div()
                .text_body()
                .text_color(tokens.text2)
                .child(SharedString::from(text))
        };
        let home = description.home.clone();
        let custom_id = setting.id;
        kit::card(cx)
            .p_4()
            .gap_2()
            .child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .items_center()
                    .child(kit::section_heading(description.name.clone()))
                    .child(kit::chip(
                        Tone::Neutral,
                        tr(bardo, Text::CustomBankBadge),
                        cx,
                    ))
                    .child(
                        div()
                            .text_caption()
                            .text_color(tokens.text2)
                            .child(SharedString::from(bardo.text_with(
                                Text::CustomBankVersion,
                                &[("version", &description.version.to_string())],
                            ))),
                    )
                    .child(if setting.on {
                        kit::chip(Tone::Success, tr(bardo, Text::BanksOn), cx)
                    } else {
                        kit::chip(Tone::Neutral, tr(bardo, Text::BanksOff), cx)
                    })
                    .when(!setting.tested, |row| {
                        row.child(kit::chip(
                            Tone::Warning,
                            tr(bardo, Text::CustomBankUntested),
                            cx,
                        ))
                    }),
            )
            .child(note(bardo.text_with(
                Text::CustomBankOffers,
                &[("kinds", &kinds), ("hosts", &description.hosts.join(", "))],
            )))
            .child(note(bardo.text_with(
                Text::CustomBankLicences,
                &[("licences", &licences)],
            )))
            .child(
                div()
                    .text_caption()
                    .text_color(tokens.text2)
                    .child(tr(bardo, Text::CustomBankClaim)),
            )
            .children(
                self.errors
                    .get(&bank)
                    .map(|error| kit::notice(Tone::Danger, tr(bardo, *error), cx)),
            )
            .child(
                kit::checkbox(
                    ("bank-on", id),
                    tr(bardo, Text::BanksSearchThis),
                    setting.on,
                )
                .disabled((needs_key || !setting.tested) && !setting.on)
                .on_click(
                    cx.listener(move |this, checked: &bool, _, cx| this.set_on(bank, *checked, cx)),
                ),
            )
            .children(key)
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .items_center()
                    .child(
                        kit::button(
                            ("bank-test", id),
                            tr(bardo, Text::BanksTest),
                            kit::Rank::Secondary,
                        )
                        .disabled(needs_key || testing)
                        .on_click(
                            cx.listener(move |this, _: &ClickEvent, _, cx| this.test(bank, cx)),
                        ),
                    )
                    .child(
                        kit::button(
                            ("bank-home", id),
                            tr(bardo, Text::BanksOpenSite),
                            kit::Rank::Quiet,
                        )
                        .on_click(move |_, _, cx| cx.open_url(&home)),
                    )
                    .child(
                        kit::button(
                            ("bank-remove", id),
                            tr(bardo, Text::CustomBankRemove),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, _, cx| this.remove(custom_id, cx),
                        )),
                    )
                    .children(test),
            )
            .into_any_element()
    }

    /// *Custom banks*: what they are, *Add a bank from a file*, what the
    /// last file did, and each custom bank.
    fn render_customs(&self, cx: &mut Context<Self>) -> AnyElement {
        let custom = self.custom.clone().unwrap_or(Ok(Vec::new()));
        let cards: Vec<AnyElement> = match &custom {
            Ok(banks) => banks
                .iter()
                .enumerate()
                .map(|(at, setting)| self.render_custom(setting, BankCode::ALL.len() + at, cx))
                .collect(),
            Err(_) => Vec::new(),
        };
        let bardo = self.bardo.read(cx);
        let tokens = look(cx).tokens;
        let added = self.added.as_ref().map(|added| match added {
            Added::Done(text) => kit::notice(Tone::Success, SharedString::from(text.clone()), cx),
            Added::Refused(text) => kit::notice(Tone::Danger, SharedString::from(text.clone()), cx),
        });
        let none = matches!(&custom, Ok(banks) if banks.is_empty()).then(|| {
            div()
                .text_body()
                .text_color(tokens.text2)
                .child(tr(bardo, Text::CustomBanksNone))
        });
        let failed = custom
            .is_err()
            .then(|| kit::notice(Tone::Danger, tr(bardo, Text::BanksNotRead), cx));
        kit::anchor_in(
            TourAnchor::Control(Control::SettingsCustomBanks),
            v_flex()
                .gap_3()
                .child(
                    h_flex()
                        .gap_1()
                        .items_center()
                        .child(kit::section_heading(tr(bardo, Text::CustomBanksTitle)))
                        .child(guide::info(
                            bardo,
                            "custom-banks-info",
                            tr(bardo, Text::CustomBanksHint),
                            guide::refs::MEDIA_BANKS_CUSTOM,
                        )),
                )
                .child(
                    div()
                        .text_body()
                        .text_color(tokens.text2)
                        .child(tr(bardo, Text::CustomBanksHint)),
                )
                .child(
                    h_flex().child(
                        kit::button(
                            "custom-bank-add",
                            tr(bardo, Text::CustomBanksAdd),
                            kit::Rank::Secondary,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| this.choose_file(window, cx),
                        )),
                    ),
                )
                .children(added)
                .children(failed)
                .children(none)
                .children(cards),
            Some(&self.scroll),
        )
        .into_any_element()
    }
}

impl Render for MediaBanksPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = self
            .settings
            .get_or_insert_with(|| self.bardo.read(cx).media_banks().map_err(|_| ()))
            .clone();
        let custom = self
            .custom
            .get_or_insert_with(|| self.bardo.read(cx).custom_banks().map_err(|_| ()))
            .clone();
        // A custom bank whose description puts a key somewhere gets an
        // input the first time it is drawn.
        for setting in custom.iter().flatten() {
            if setting.description.needs_key() {
                self.key_input(setting.code(), window, cx);
            }
        }
        let banks: Vec<AnyElement> = match &settings {
            Ok(settings) => settings
                .iter()
                .enumerate()
                .map(|(at, setting)| self.render_bank(setting, at, cx))
                .collect(),
            Err(_) => Vec::new(),
        };
        let customs = self.render_customs(cx);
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
                    .text_body()
                    .text_color(tokens.text2)
                    .child(tr(bardo, Text::BanksHint)),
            )
            .children(failed)
            .child(kit::anchor_in(
                TourAnchor::Control(Control::SettingsMediaBanks),
                v_flex().gap_3().children(banks),
                Some(&self.scroll),
            ))
            .child(customs)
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
                            .text_body()
                            .text_color(tokens.text2)
                            .child(tr(bardo, Text::BanksSentBody)),
                    )
                    .child(
                        h_flex().child(
                            kit::button(
                                "media-banks-sent-read",
                                tr(bardo, Text::SettingsDossierSentRead),
                                kit::Rank::Quiet,
                            )
                            .on_click(|_, window, cx| {
                                guide::open_section(guide::refs::PRIVACY_SHARED, window, cx)
                            }),
                        ),
                    ),
                Some(&self.scroll),
            ))
    }
}
