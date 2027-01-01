//! Settings › 3D scenes (#734, ADR-0067): the Blender on this computer, its
//! test with *Copy the report*, and the card or the processor that draws.

use std::path::PathBuf;
use std::rc::Rc;

use bardo_app::{
    BLENDER_URL, Bardo, BlenderRoom, BlenderStanding, Control, DrawingDevice as Device, Text,
    TourAnchor, blender_fault,
};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, ClickEvent, ClipboardItem, Context, PathPromptOptions, SharedString, Window,
};

use super::SettingsScreen;
use crate::guide;
use crate::kit::{self, Tone};
use crate::parts::{FieldHint, FormField, FormGroup};
use crate::priced_picker::{PricedOption, PricedPicker};
use crate::shell::tr;

/// How a test under way is asked where it is.
const LOOK_AGAIN: std::time::Duration = std::time::Duration::from_millis(500);

impl SettingsScreen {
    /// Settings › 3D scenes. With no Blender: one line and where to get it.
    pub(super) fn render_three_d(&self, cx: &mut Context<Self>) -> AnyElement {
        let room = self.bardo.read(cx).blender_room();
        let standing = room.standing();
        let mut groups = vec![self.blender_group(&room, &standing, cx)];
        if !room.devices().is_empty() {
            groups.push(self.blender_device_group(&room, cx));
        }
        self.tab_form(groups, cx)
    }

    /// Looks for Blender in the background: when the tab opens, when the
    /// user comes back to the window with it open, as after installing one,
    /// and when another one is picked.
    pub(super) fn look_for_blender(&mut self, cx: &mut Context<Self>) {
        let room = self.bardo.read(cx).blender_room();
        if !room.begin_look() {
            return;
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .spawn(async move { room.look() })
                .await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    fn blender_group(
        &self,
        room: &BlenderRoom,
        standing: &BlenderStanding,
        cx: &mut Context<Self>,
    ) -> FormGroup {
        let testing = matches!(standing, BlenderStanding::Testing(_));
        let other = self.other_blender(testing, cx);
        let bardo = self.bardo.read(cx);
        let anchor = TourAnchor::Control(Control::SettingsBlender);
        let group = FormGroup::new(tr(bardo, Text::BlenderTitle));
        if *standing == BlenderStanding::None {
            let get = kit::button(
                "blender-get",
                tr(bardo, Text::BlenderGet),
                kit::Rank::Secondary,
            )
            .on_click(|_: &ClickEvent, _, cx| cx.open_url(BLENDER_URL));
            let line = h_flex()
                .flex_wrap()
                .gap_2()
                .items_center()
                .child(get)
                .child(other);
            let note = guide::note(
                bardo,
                "blender-none-note",
                tr(bardo, Text::BlenderNoneNote),
                guide::refs::THREE_D_BLENDER,
                cx,
            );
            return group.anchor(anchor).body(
                v_flex()
                    .min_w_0()
                    .gap_2()
                    .child(kit::notice(Tone::Neutral, tr(bardo, Text::BlenderNone), cx))
                    .child(line)
                    .child(note)
                    .children(
                        self.blender_said
                            .map(|said| kit::said(Tone::Danger, said, bardo, cx)),
                    ),
            );
        }
        let Some(program) = room.program() else {
            return group.body(kit::field_note(tr(bardo, Text::BlenderLooking), cx));
        };
        let chosen = room.chosen();
        let found = room.found();
        let name = match room.version() {
            Some(version) => format!("Blender {version}"),
            None => program.name.clone(),
        };
        let screen = cx.entity().downgrade();
        let picker = PricedPicker {
            id: SharedString::from("blender-choice"),
            options: found
                .iter()
                .map(|blender| PricedOption {
                    title: blender.name.clone(),
                    price: blender
                        .is_unsupported()
                        .then(|| bardo.text(Text::BlenderUnsupported).into_owned()),
                    held: None,
                    model: blender.path.clone(),
                })
                .collect(),
            value: chosen.clone(),
            gone: SharedString::from(name.clone()),
            follow: (!found.is_empty() || chosen.is_some())
                .then(|| tr(bardo, Text::BlenderAutomatic)),
            followed: None,
            closed: Some(SharedString::from(
                bardo.text_with(Text::BlenderAutomaticNamed, &[("name", &name)]),
            )),
            on_pick: Rc::new(move |program: Option<PathBuf>, _, cx| {
                let _ = screen.update(cx, |this, cx| this.choose_blender(program, cx));
            }),
        }
        .render_held(testing);
        let chip = match standing {
            BlenderStanding::Passed => Some((Tone::Success, Text::BlenderPassed)),
            BlenderStanding::NotTested => Some((Tone::Neutral, Text::BlenderNotTested)),
            BlenderStanding::Changed => Some((Tone::Warning, Text::BlenderChanged)),
            BlenderStanding::Gone => Some((Tone::Warning, Text::BlenderGone)),
            BlenderStanding::Unsupported => Some((Tone::Warning, Text::BlenderUnsupported)),
            BlenderStanding::Failed(..) => Some((Tone::Warning, Text::BlenderFailed)),
            BlenderStanding::Looking | BlenderStanding::None | BlenderStanding::Testing(_) => None,
        };
        let mut field = FormField::new(
            tr(bardo, Text::BlenderChoice),
            h_flex()
                .flex_wrap()
                .gap_2()
                .items_center()
                .child(picker)
                .child(other),
        )
        .refused(self.blender_said, bardo)
        .hint(FieldHint::always(SharedString::from(
            program.path.display().to_string(),
        )))
        .anchor(anchor)
        .wide();
        if let Some((tone, said)) = chip {
            field = field.info(kit::chip(tone, tr(bardo, said), cx));
        }
        group
            .more(guide::more(bardo, guide::refs::THREE_D_BLENDER))
            .note(FieldHint::always(tr(bardo, Text::BlenderNote)))
            .field(field)
            .body(
                v_flex()
                    .min_w_0()
                    .gap_2()
                    .children(self.blender_notice(standing, cx))
                    .child(self.blender_test_row(room, standing, cx)),
            )
    }

    /// What stands in the way, and what to do about it.
    fn blender_notice(&self, standing: &BlenderStanding, cx: &Context<Self>) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let said = match standing {
            BlenderStanding::Changed => tr(bardo, Text::BlenderChangedNote),
            BlenderStanding::Gone => tr(bardo, Text::BlenderGoneNote),
            BlenderStanding::Unsupported => tr(bardo, Text::BlenderUnsupportedNote),
            BlenderStanding::Failed(step, fault) => SharedString::from(format!(
                "{} {}",
                bardo.text(Text::BlenderStepFailed(*step)),
                bardo.text(blender_fault(fault))
            )),
            _ => return None,
        };
        Some(kit::notice(Tone::Warning, said, cx).into_any_element())
    }

    /// *Test* or *Stop*, the step it is at, and *Copy the report*.
    fn blender_test_row(
        &self,
        room: &BlenderRoom,
        standing: &BlenderStanding,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let report = room.report();
        let row = h_flex().flex_wrap().gap_2().items_center();
        let row = if let BlenderStanding::Testing(step) = standing {
            let stop = kit::button(
                "blender-stop",
                tr(bardo, Text::BlenderTestStop),
                kit::Rank::Secondary,
            )
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.bardo.read(cx).blender_room().stop_test();
                cx.notify();
            }));
            let at = step.map_or(Text::BlenderTestStarting, Text::BlenderStepNow);
            row.child(stop)
                .child(Spinner::new().small())
                .child(kit::note_said(at, bardo, cx))
        } else {
            let label = match report {
                Some(_) => Text::BlenderTestAgain,
                None => Text::BlenderTest,
            };
            let test = kit::button("blender-test", tr(bardo, label), kit::Rank::Secondary)
                .disabled(matches!(
                    standing,
                    BlenderStanding::Gone | BlenderStanding::Unsupported | BlenderStanding::Looking
                ))
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.test_blender(cx)));
            row.child(test)
                .children(report.map(|report| {
                    kit::button(
                        "blender-report",
                        tr(bardo, Text::BlenderCopyReport),
                        kit::Rank::Quiet,
                    )
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(report.clone()));
                            this.blender_report_copied = true;
                            cx.notify();
                        },
                    ))
                }))
                .children(
                    self.blender_report_copied
                        .then(|| kit::field_note(tr(bardo, Text::BlenderReportCopied), cx)),
                )
        };
        // What to know before it starts and until it ends, then what it is for.
        let hint = match standing {
            BlenderStanding::NotTested
            | BlenderStanding::Changed
            | BlenderStanding::Failed(..)
            | BlenderStanding::Testing(_) => Some(Text::BlenderTestHint),
            BlenderStanding::Passed => Some(Text::BlenderReady),
            _ => None,
        }
        .map(|said| kit::field_note(tr(bardo, said), cx));
        let test = v_flex().min_w_0().gap_2().child(row).children(hint);
        kit::anchor(TourAnchor::Control(Control::SettingsBlenderTest), test).into_any_element()
    }

    /// *Automatic*, or one of the devices that passed.
    fn blender_device_group(&self, room: &BlenderRoom, cx: &mut Context<Self>) -> FormGroup {
        let screen = cx.entity().downgrade();
        let bardo = self.bardo.read(cx);
        let devices = room.devices();
        let chosen = room.chosen_device();
        let name = |device: Device, cards: &[String]| device_name(bardo, device, cards);
        let failed = room.failed_devices();
        let cards_failed = failed.iter().any(|one| one.device != Device::Processor);
        let failed_names: Vec<String> = failed
            .iter()
            .map(|one| name(one.device, &one.cards))
            .collect();
        let options: Vec<PricedOption<Device>> = devices
            .iter()
            .map(|one| PricedOption {
                title: name(one.device, &one.cards),
                price: Some(bardo.text_with(
                    Text::BlenderDeviceTime,
                    &[("time", &bardo.seconds(one.frame))],
                )),
                held: None,
                model: one.device,
            })
            .collect();
        let first = devices.first();
        let picker = PricedPicker {
            id: SharedString::from("blender-device"),
            options,
            value: chosen,
            gone: SharedString::from(
                chosen
                    .map(|chosen| {
                        let tried = failed.iter().find(|one| one.device == chosen);
                        name(chosen, tried.map_or(&[], |one| &one.cards))
                    })
                    .unwrap_or_default(),
            ),
            follow: Some(tr(bardo, Text::BlenderAutomatic)),
            followed: first.map(|one| one.device),
            closed: first.map(|one| {
                SharedString::from(bardo.text_with(
                    Text::BlenderAutomaticNamed,
                    &[("name", &name(one.device, &one.cards))],
                ))
            }),
            on_pick: Rc::new(move |device: Option<Device>, _, cx| {
                let _ = screen.update(cx, |this, cx| {
                    this.bardo.read(cx).blender_room().choose_device(device);
                    cx.notify();
                });
            }),
        }
        .render_held(room.is_testing());
        let gone = matches!(room.draws_with(), Err(Some(_)));
        let only_processor = first.is_some_and(|one| one.device == Device::Processor);
        FormGroup::unnamed()
            .anchor(TourAnchor::Control(Control::SettingsBlenderDevice))
            .field(
                FormField::new(
                    tr(bardo, Text::BlenderDeviceTitle),
                    h_flex().min_w_0().child(picker),
                )
                .failed(gone.then(|| tr(bardo, Text::BlenderDeviceGone)))
                .hint(guide::hint(
                    bardo,
                    tr(bardo, Text::BlenderDeviceHint),
                    guide::refs::THREE_D_DEVICE,
                    true,
                ))
                .wide(),
            )
            .body(
                v_flex()
                    .min_w_0()
                    .gap_2()
                    .children((!failed_names.is_empty()).then(|| {
                        let said = if cards_failed {
                            Text::BlenderCardsFailed
                        } else {
                            Text::BlenderProcessorFailed
                        };
                        let said = bardo.text_with(said, &[("names", &failed_names.join("; "))]);
                        kit::notice(Tone::Warning, SharedString::from(said), cx)
                    }))
                    .children(only_processor.then(|| {
                        let said = if cards_failed {
                            Text::BlenderOnlyProcessor
                        } else {
                            Text::BlenderNoCard
                        };
                        kit::said(Tone::Neutral, said, bardo, cx)
                    })),
            )
    }

    fn choose_blender(&mut self, program: Option<PathBuf>, cx: &mut Context<Self>) {
        // A file dialog that was open when the test began.
        if self.bardo.read(cx).blender_room().is_testing() {
            return;
        }
        self.blender_said = None;
        self.blender_report_copied = false;
        self.bardo.read(cx).blender_room().choose(program);
        self.look_for_blender(cx);
        cx.notify();
    }

    /// Runs the test in the background, showing each step as it comes.
    fn test_blender(&mut self, cx: &mut Context<Self>) {
        let room = self.bardo.read(cx).blender_room();
        self.blender_report_copied = false;
        if !room.begin_test() {
            return;
        }
        let under_way = room.clone();
        let test = cx.background_executor().spawn(async move { room.test() });
        cx.spawn(async move |this, cx| {
            while under_way.is_testing() {
                cx.background_executor().timer(LOOK_AGAIN).await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
            test.await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
        cx.notify();
    }

    /// *Use another…*: asks for its program. Held while a test runs.
    fn other_blender(&self, held: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        kit::button(
            "blender-other",
            tr(self.bardo.read(cx), Text::BlenderOther),
            kit::Rank::Quiet,
        )
        .disabled(held)
        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
            this.choose_other_blender(window, cx);
        }))
    }

    fn choose_other_blender(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr(self.bardo.read(cx), Text::BlenderOtherPrompt)),
        });
        cx.spawn_in(window, async move |this, cx| {
            let path = match chosen.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Err(_)) => {
                    let _ = this.update(cx, |this, cx| {
                        this.blender_said = Some(Text::FileDialogFailed);
                        cx.notify();
                    });
                    None
                }
                _ => None,
            };
            let Some(path) = path else { return };
            let _ = this.update(cx, |this, cx| this.choose_blender(Some(path), cx));
        })
        .detach();
    }
}

/// *OptiX (NVIDIA GeForce RTX 3080 Ti)*, or *Processor*.
fn device_name(bardo: &Bardo, device: Device, cards: &[String]) -> String {
    match (device.name(), cards) {
        (None, _) => bardo.text(Text::BlenderDeviceProcessor).into_owned(),
        (Some(name), []) => name.to_owned(),
        (Some(name), cards) => format!("{} ({name})", cards.join(", ")),
    }
}
