//! Who appears (#337, #338), on a video's Scenes stage: the world's
//! characters, places and objects the video shows, each with an
//! instruction for this video, and the ones it may still pick, with the
//! picked characters' belongings offered first. The scene planner gets the
//! picked ones as fixed. Rules and storage live in `bardo_app`; this file
//! maps them to the screen. Nothing here is paid.
//!
//! On the stage it is one line that names who is picked (issue #401):
//! *Edit* opens the choice under it, so the scenes keep the room.

use crate::kit::Tipped as _;
use bardo_app::bardo_domain::{VideoProjectId, WorldItem, WorldItemId, WorldKind, WorldPick};
use bardo_app::{Bardo, Control, Text, TourAnchor, WhoAppears};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{Disableable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Entity, EventEmitter, SharedString, Subscription, Window, div,
};

use crate::appearance::look;
use crate::guide;
use crate::kit::{self, TextRoles as _, Tone};
use crate::parts::{Action, NoticeLine};
use crate::shell::tr;

/// Who appears changed: the stage reads the plan again.
pub struct WhoAppearsChanged;

/// What the panel says after the last action.
#[derive(Clone, Copy)]
enum Notice {
    Saved,
    Error(Text),
}

/// A picked character and the input holding its instruction.
struct Picked {
    character: WorldItem,
    instruction: Entity<InputState>,
    /// The instruction as saved.
    saved: String,
}

pub struct WhoAppearsPanel {
    bardo: Entity<Bardo>,
    video: Option<VideoProjectId>,
    picked: Vec<Picked>,
    shown: WhoAppears,
    changed_after_plan: bool,
    notice: Option<Notice>,
    /// Whether the choice shows under its line; folded, the line alone.
    open: bool,
    /// Never folds: where the panel is shown to ask for the choice.
    whole: bool,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<WhoAppearsChanged> for WhoAppearsPanel {}

impl WhoAppearsPanel {
    pub fn new(bardo: Entity<Bardo>) -> Self {
        Self {
            bardo,
            video: None,
            picked: Vec::new(),
            shown: WhoAppears::default(),
            changed_after_plan: false,
            notice: None,
            open: false,
            whole: false,
            _subscriptions: Vec::new(),
        }
    }

    /// The panel that always shows the choice under its line: a video
    /// just started asks who appears in it.
    pub fn whole(mut self) -> Self {
        self.whole = true;
        self
    }

    /// Whether the choice has to stay in sight: the panel never folds,
    /// an instruction is not saved yet, or the choice changed after the
    /// scenes were planned (its notice says what to do).
    fn forced(&self, cx: &App) -> bool {
        self.whole || self.changed_after_plan || self.dirty(cx)
    }

    /// Whether the choice shows under its line: opened, forced, or a
    /// save just answered.
    fn held_open(&self, cx: &App) -> bool {
        self.open || self.notice.is_some() || self.forced(cx)
    }

    /// Shows who appears in `video` as it is stored now.
    pub fn show(
        &mut self,
        video: Option<VideoProjectId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.video != video {
            self.notice = None;
            // Another video starts with the line alone.
            self.open = false;
        }
        self.video = video;
        let read = video.map(|video| self.bardo.read(cx).who_appears(video));
        match read {
            Some(Ok(shown)) => self.fill(shown, window, cx),
            Some(Err(_)) | None => {
                self.picked.clear();
                self.shown = WhoAppears::default();
                self.changed_after_plan = false;
                self._subscriptions.clear();
            }
        }
        cx.notify();
    }

    fn fill(&mut self, shown: WhoAppears, window: &mut Window, cx: &mut Context<Self>) {
        let placeholder = tr(self.bardo.read(cx), Text::WhoAppearsInstructionPlaceholder);
        // An instruction being typed stays as it is.
        let mut old: Vec<Picked> = std::mem::take(&mut self.picked);
        let mut subscriptions = Vec::new();
        for (character, instruction) in shown.picked.clone() {
            let kept = old
                .iter()
                .position(|p| p.character.id == character.id)
                .map(|ix| old.swap_remove(ix));
            let picked = match kept {
                Some(mut kept) if kept.saved == instruction => {
                    kept.character = character;
                    kept
                }
                _ => {
                    let value = instruction.clone();
                    let placeholder = placeholder.clone();
                    let input = cx.new(|cx| {
                        let mut input = InputState::new(window, cx).placeholder(placeholder);
                        input.set_value(value, window, cx);
                        input
                    });
                    Picked {
                        character,
                        instruction: input,
                        saved: instruction,
                    }
                }
            };
            subscriptions.push(cx.subscribe(
                &picked.instruction,
                |this, _, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        this.notice = None;
                        cx.notify();
                    }
                },
            ));
            self.picked.push(picked);
        }
        self._subscriptions = subscriptions;
        self.changed_after_plan = shown.changed_after_plan;
        self.shown = shown;
    }

    fn picks(&self, cx: &App) -> Vec<WorldPick> {
        self.picked
            .iter()
            .map(|picked| WorldPick {
                item: picked.character.id,
                instruction: picked.instruction.read(cx).value().to_string(),
            })
            .collect()
    }

    fn dirty(&self, cx: &App) -> bool {
        self.picked
            .iter()
            .any(|picked| picked.instruction.read(cx).value().trim() != picked.saved)
    }

    fn set(&mut self, picks: Vec<WorldPick>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(video) = self.video else {
            return;
        };
        match self.bardo.read(cx).set_who_appears(video, picks) {
            Ok(()) => {
                self.notice = Some(Notice::Saved);
                cx.emit(WhoAppearsChanged);
            }
            Err(error) => self.notice = Some(Notice::Error(error.message())),
        }
        let notice = self.notice;
        self.show(Some(video), window, cx);
        self.notice = notice;
        cx.notify();
    }

    fn add(&mut self, character: WorldItemId, window: &mut Window, cx: &mut Context<Self>) {
        let mut picks = self.picks(cx);
        picks.push(WorldPick {
            item: character,
            instruction: String::new(),
        });
        self.set(picks, window, cx);
    }

    fn remove(&mut self, character: WorldItemId, window: &mut Window, cx: &mut Context<Self>) {
        let mut picks = self.picks(cx);
        picks.retain(|pick| pick.item != character);
        self.set(picks, window, cx);
    }

    /// Whether the open video has anything to show here.
    fn shows(&self) -> bool {
        self.video.is_some()
    }

    fn owner_tag(bardo: &Bardo, character: &WorldItem, cx: &App) -> AnyElement {
        let text = match character.owner_project {
            Some(_) => Text::WorldOwnerProject,
            None => Text::WorldOwnerGlobal,
        };
        kit::chip(Tone::Neutral, tr(bardo, text), cx).into_any_element()
    }

    fn render_picked(&self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let picked = &self.picked[ix];
        let bardo = self.bardo.read(cx);
        let id = picked.character.id;
        kit::well(cx)
            .p_2()
            .gap_2()
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .flex_wrap()
                    .child(
                        div()
                            .min_w_0()
                            .font_semibold()
                            .child(SharedString::from(picked.character.name().to_owned())),
                    )
                    .child(Self::owner_tag(bardo, &picked.character, cx))
                    .child(div().flex_1())
                    .child(
                        kit::button(
                            ("who-appears-remove", ix),
                            tr(bardo, Text::WhoAppearsRemove),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| this.remove(id, window, cx),
                        )),
                    ),
            )
            .child(kit::field(
                tr(bardo, Text::WhoAppearsInstruction),
                None,
                kit::input(&picked.instruction).into_any_element(),
                None,
            ))
            .into_any_element()
    }
}

impl WhoAppearsPanel {
    /// A button that picks `item`, labelled with its name.
    fn add_button(
        &self,
        id: (&'static str, usize),
        item: &WorldItem,
        tooltip: SharedString,
        full: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let picked = item.id;
        kit::button(
            id,
            SharedString::from(format!("+ {}", item.name())),
            kit::Rank::Secondary,
        )
        .disabled(full)
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.add(picked, window, cx)))
        .tip_if(gpui_kit::ElementId::from(id), Some(tooltip))
        .into_any_element()
    }

    /// One kind's picked items, with their instructions, then the ones it
    /// may still pick; for objects, the picked characters' belongings
    /// first. A kind with nothing picked or to pick shows nothing.
    fn render_kind(&self, kind: WorldKind, cx: &mut Context<Self>) -> AnyElement {
        let rows: Vec<AnyElement> = (0..self.picked.len())
            .filter(|ix| self.picked[*ix].character.kind == kind)
            .map(|ix| self.render_picked(ix, cx))
            .collect();
        let full = rows.len() >= kind.max_picked();
        let belongings: Vec<WorldItem> = match kind {
            WorldKind::Object => self
                .shown
                .offered_belongings()
                .into_iter()
                .cloned()
                .collect(),
            _ => Vec::new(),
        };
        let others: Vec<WorldItem> = self
            .shown
            .unpicked_of(kind)
            .into_iter()
            .filter(|item| !belongings.iter().any(|offered| offered.id == item.id))
            .cloned()
            .collect();
        if rows.is_empty() && belongings.is_empty() && others.is_empty() {
            return div().into_any_element();
        }
        let owner_name = |item: &WorldItem| {
            self.picked
                .iter()
                .find(|picked| Some(picked.character.id) == item.belongs_to)
                .map(|picked| picked.character.name().to_owned())
                .unwrap_or_default()
        };
        let offered: Vec<AnyElement> = belongings
            .iter()
            .enumerate()
            .map(|(ix, item)| {
                let tooltip: SharedString = self
                    .bardo
                    .read(cx)
                    .text_with(Text::WhoAppearsBelongsTo, &[("name", &owner_name(item))])
                    .into();
                self.add_button(("who-appears-belonging", ix), item, tooltip, full, cx)
            })
            .collect();
        let add_id = match kind {
            WorldKind::Character => "who-appears-add",
            WorldKind::Place => "who-appears-add-place",
            WorldKind::Object => "who-appears-add-object",
        };
        let available: Vec<AnyElement> = others
            .iter()
            .enumerate()
            .map(|(ix, item)| {
                let tooltip = tr(
                    self.bardo.read(cx),
                    match item.owner_project {
                        Some(_) => Text::WorldOwnerProject,
                        None => Text::WorldOwnerGlobal,
                    },
                );
                self.add_button((add_id, ix), item, tooltip, full, cx)
            })
            .collect();
        let bardo = self.bardo.read(cx);
        let t = look(cx).tokens;
        let (heading, full_text) = match kind {
            WorldKind::Character => (Text::WhoAppearsCharacters, tr(bardo, Text::WhoAppearsFull)),
            WorldKind::Place => (
                Text::WhoAppearsPlaces,
                bardo
                    .text_with(
                        Text::WhoAppearsFullPlaces,
                        &[("n", &kind.max_picked().to_string())],
                    )
                    .into(),
            ),
            WorldKind::Object => (
                Text::WhoAppearsObjects,
                bardo
                    .text_with(
                        Text::WhoAppearsFullObjects,
                        &[("n", &kind.max_picked().to_string())],
                    )
                    .into(),
            ),
        };
        let label = |text: SharedString| {
            div()
                .text_caption()
                .font_semibold()
                .text_color(t.text2)
                .child(text)
        };
        v_flex()
            .gap_1()
            .child(div().text_body().font_semibold().child(tr(bardo, heading)))
            .when(!rows.is_empty(), |col| {
                col.child(v_flex().gap_2().children(rows))
            })
            .when(!offered.is_empty(), |col| {
                col.child(label(tr(bardo, Text::WhoAppearsBelongings)))
                    .child(h_flex().flex_wrap().gap_1().children(offered))
            })
            .when(!available.is_empty(), |col| {
                col.child(label(match full {
                    true => full_text,
                    false => tr(bardo, Text::WhoAppearsPickable),
                }))
                .child(h_flex().flex_wrap().gap_1().children(available))
            })
            .into_any_element()
    }
}

impl WhoAppearsPanel {
    /// The stage's line: who is picked, by name, with what the choice is
    /// behind its info mark and the action that opens or closes it. It
    /// warns while the choice changed after the scenes were planned.
    fn line(&self, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let names: Vec<&str> = self
            .picked
            .iter()
            .map(|picked| picked.character.name())
            .collect();
        let text = if names.is_empty() {
            tr(bardo, Text::WhoAppearsLineNone)
        } else {
            SharedString::from(
                bardo.text_with(Text::WhoAppearsLine, &[("names", &names.join(", "))]),
            )
        };
        let tone = if self.changed_after_plan {
            Tone::Warning
        } else {
            Tone::Neutral
        };
        let notice = NoticeLine::new(tone, text).info(guide::info(
            bardo,
            "who-appears-info",
            tr(bardo, Text::WhoAppearsHint),
            guide::refs::SCENES_WHO_APPEARS,
        ));
        // While the choice has to stay in sight there is nothing to fold.
        let notice = if self.forced(cx) {
            notice
        } else {
            let shown = self.open || self.notice.is_some();
            let label = if shown {
                Text::WhoAppearsClose
            } else {
                Text::WhoAppearsEdit
            };
            notice.action(Action::on(
                "who-appears-toggle",
                tr(bardo, label),
                kit::Rank::Quiet,
                cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.open = !shown;
                    // Closing takes a save's answer with it.
                    this.notice = None;
                    cx.notify();
                }),
            ))
        };
        kit::notice_line("who-appears-line", notice, cx).into_any_element()
    }
}

impl Render for WhoAppearsPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.shows() {
            return div().into_any_element();
        }
        let line = self.line(cx);
        if !self.held_open(cx) {
            return kit::anchor(TourAnchor::Control(Control::WhoAppears), line).into_any_element();
        }
        let groups: Vec<AnyElement> = WorldKind::ALL
            .into_iter()
            .map(|kind| self.render_kind(kind, cx))
            .collect();
        let nothing = self.picked.is_empty() && self.shown.available.is_empty();
        let dirty = self.dirty(cx);
        let bardo = self.bardo.read(cx);
        let t = look(cx).tokens;
        let notice = self.notice.map(|notice| match notice {
            Notice::Saved => kit::notice(Tone::Success, tr(bardo, Text::WhoAppearsSaved), cx),
            Notice::Error(text) => kit::notice(Tone::Danger, tr(bardo, text), cx),
        });
        let card = kit::card(cx)
            .p_3()
            .gap_2()
            .when(self.changed_after_plan, |card| {
                card.child(kit::notice(
                    Tone::Warning,
                    tr(bardo, Text::WhoAppearsChanged),
                    cx,
                ))
            })
            .when(self.picked.is_empty(), |card| {
                card.child(
                    div()
                        .text_body()
                        .text_color(t.text2)
                        .child(tr(bardo, Text::WhoAppearsNone)),
                )
            })
            .when(nothing, |card| {
                card.child(
                    div()
                        .text_caption()
                        .text_color(t.text2)
                        .child(tr(bardo, Text::WhoAppearsNoneAvailable)),
                )
            })
            .children(groups)
            .when(dirty, |card| {
                card.child(
                    h_flex().child(
                        kit::button(
                            "who-appears-save",
                            tr(bardo, Text::WhoAppearsSave),
                            kit::Lead::Decision,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| {
                                let picks = this.picks(cx);
                                this.set(picks, window, cx);
                            },
                        )),
                    ),
                )
            })
            .children(notice);
        kit::anchor(
            TourAnchor::Control(Control::WhoAppears),
            v_flex().gap_2().child(line).child(card),
        )
        .into_any_element()
    }
}
