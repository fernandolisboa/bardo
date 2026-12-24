//! Settings › Custom scenes (#742, ADR-0066): the browsers found on this
//! computer with their test, the one that films, and *Test again*.

use std::path::PathBuf;
use std::rc::Rc;

use bardo_app::{BrowserStanding, BrowserTested, Control, Text, TourAnchor};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, ClickEvent, Context, PathPromptOptions, SharedString, Window};

use super::SettingsScreen;
use crate::guide;
use crate::kit::{self, Tone};
use crate::parts::{FieldHint, FormField, FormGroup};
use crate::priced_picker::{PricedOption, PricedPicker};
use crate::shell::tr;

impl SettingsScreen {
    /// Settings › Custom scenes. Opening it tests the browsers when this
    /// run of Bardo has not yet, and so does picking one that was not in
    /// the last test: the test is hidden, short and free.
    pub(super) fn render_custom_scenes(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.bardo.read(cx).film_room().tested().is_none() {
            crate::browsers::test(&self.bardo, cx);
        }
        crate::browsers::test_once(&self.bardo, cx);
        let found = self.browsers_group(cx);
        let choice = self.browser_choice_group(cx);
        self.tab_form(vec![found, choice], cx)
    }

    /// The browsers of this computer, each with what its test said.
    fn browsers_group(&self, cx: &mut Context<Self>) -> FormGroup {
        let bardo = self.bardo.read(cx);
        let room = bardo.film_room();
        let testing = room.is_testing();
        let tested = room.tested();
        let group = FormGroup::new(tr(bardo, Text::BrowsersFound))
            .note(guide::hint(
                bardo,
                tr(bardo, Text::BrowsersNote),
                guide::refs::CUSTOM_BROWSERS,
                true,
            ))
            .anchor(TourAnchor::Control(Control::SettingsBrowserFound));
        let test = kit::anchor(
            TourAnchor::Control(Control::SettingsBrowserTest),
            kit::button(
                "browsers-test",
                tr(
                    bardo,
                    match tested {
                        Some(_) => Text::BrowserTestAgain,
                        None => Text::BrowserTestNow,
                    },
                ),
                kit::Rank::Secondary,
            )
            .disabled(testing)
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                crate::browsers::test(&this.bardo, cx);
                cx.notify();
            })),
        );
        let mut row = h_flex().flex_wrap().gap_2().items_center().child(test);
        if testing {
            row = row
                .child(Spinner::new().small())
                .child(kit::field_note(tr(bardo, Text::BrowserTesting), cx))
                .child(kit::field_note(tr(bardo, Text::BrowserTestingHint), cx));
        }
        let none = match (&tested, room.standing()) {
            (Some(tested), _) if tested.is_empty() => Some(Text::BrowsersNone),
            (Some(_), BrowserStanding::PickedFails) => Some(Text::BrowsersPickedFails),
            (Some(_), BrowserStanding::NonePasses) => Some(Text::BrowsersNonePass),
            _ => None,
        };
        let none = none.map(|none| kit::notice(Tone::Warning, tr(bardo, none), cx));
        let fields: Vec<FormField> = tested
            .iter()
            .flatten()
            .map(|browser| self.browser_field(browser, cx))
            .collect();
        group
            .fields(fields)
            .body(v_flex().min_w_0().gap_2().children(none).child(row))
    }

    /// A browser by name, whether it passed, and what failed.
    fn browser_field(&self, browser: &BrowserTested, cx: &Context<Self>) -> FormField {
        let bardo = self.bardo.read(cx);
        let (chip, said) = match &browser.result {
            Ok(version) => (
                kit::chip(Tone::Success, tr(bardo, Text::BrowserPassed), cx),
                SharedString::from(version.replace('/', " ")),
            ),
            Err(failure) => (
                kit::chip(Tone::Warning, tr(bardo, Text::BrowserFailed), cx),
                tr(bardo, Text::BrowserStepName(failure.step)),
            ),
        };
        let place = browser.program.path.display().to_string();
        FormField::new(browser.program.name.clone(), kit::field_note(said, cx))
            .info(chip)
            .hint(FieldHint::always(SharedString::from(place)))
    }

    /// *Automatic*, one of them, or another.
    fn browser_choice_group(&self, cx: &mut Context<Self>) -> FormGroup {
        let screen = cx.entity().downgrade();
        let bardo = self.bardo.read(cx);
        let room = bardo.film_room();
        let chosen = room.chosen();
        let options = room
            .tested()
            .unwrap_or_default()
            .into_iter()
            .map(|browser| PricedOption {
                title: browser.program.name,
                price: browser
                    .result
                    .is_err()
                    .then(|| bardo.text(Text::BrowserFailed).into_owned()),
                held: None,
                model: browser.program.path,
            })
            .collect();
        let gone = chosen
            .as_ref()
            .and_then(|path| Some(path.file_stem()?.to_string_lossy().into_owned()))
            .unwrap_or_default();
        let hint = match chosen {
            Some(_) => Text::BrowserChosenHint,
            None => Text::BrowserAutomaticHint,
        };
        let picker = PricedPicker {
            id: SharedString::from("browser-choice"),
            options,
            value: chosen,
            gone: SharedString::from(gone),
            follow: Some(tr(bardo, Text::BrowserAutomatic)),
            followed: None,
            closed: None,
            on_pick: Rc::new(move |program: Option<PathBuf>, _, cx| {
                let _ = screen.update(cx, |this, cx| this.choose_browser(program, cx));
            }),
        }
        .render();
        let other = kit::button(
            "browser-other",
            tr(bardo, Text::BrowserOther),
            kit::Rank::Quiet,
        )
        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
            this.choose_other_browser(window, cx);
        }));
        FormGroup::new(tr(bardo, Text::BrowsersTitle))
            .anchor(TourAnchor::Control(Control::SettingsBrowserChoice))
            .field(
                FormField::new(
                    tr(bardo, Text::BrowserChoice),
                    h_flex()
                        .flex_wrap()
                        .gap_2()
                        .items_center()
                        .child(picker)
                        .child(other),
                )
                .failed(self.browser_said.map(|said| tr(bardo, said)))
                .hint(guide::hint(
                    bardo,
                    tr(bardo, hint),
                    guide::refs::CUSTOM_BROWSER_CHOICE,
                    true,
                ))
                .wide(),
            )
    }

    /// Keeps the browser that films; the tab tests it when nothing is
    /// known of it.
    fn choose_browser(&mut self, program: Option<PathBuf>, cx: &mut Context<Self>) {
        self.browser_said = None;
        self.bardo.update(cx, |bardo, cx| {
            bardo.film_room().choose(program);
            cx.notify();
        });
        cx.notify();
    }

    /// *Use another…*: asks for its program.
    fn choose_other_browser(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr(self.bardo.read(cx), Text::BrowserOtherPrompt)),
        });
        cx.spawn_in(window, async move |this, cx| {
            let path = match chosen.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Err(_)) => {
                    let _ = this.update(cx, |this, cx| {
                        this.browser_said = Some(Text::FileDialogFailed);
                        cx.notify();
                    });
                    None
                }
                _ => None,
            };
            let Some(path) = path else { return };
            let _ = this.update(cx, |this, cx| this.choose_browser(Some(path), cx));
        })
        .detach();
    }
}
