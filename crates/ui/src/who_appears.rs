//! Who appears (#337, #338), in a video's settings: the world's
//! characters, places and objects the video shows, each with an
//! instruction for this video, and the ones it may still pick, with the
//! picked characters' belongings offered first. The scene planner gets the
//! picked ones as fixed. Rules and storage live in `bardo_app`; this file
//! maps them to the screen. Nothing here is paid.
//!
//! The video's header names who is picked, and opens the settings (#899);
//! an idea just approved asks for the choice on Themes.

use crate::kit::Tipped as _;
use bardo_app::bardo_domain::{
    UnsavedText, VideoProjectId, WorldItem, WorldItemId, WorldKind, WorldPick,
};
use bardo_app::{Bardo, Text, WhoAppears};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{Disableable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Entity, EventEmitter, ScrollHandle, SharedString, Subscription,
    Window, div,
};

use crate::appearance::look;
use crate::aside::{Reveal, reveal};
use crate::guide;
use crate::kit::{self, TextRoles as _, Tone};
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

impl Picked {
    /// What is typed and not saved.
    fn typed(&self, cx: &App) -> Option<String> {
        let typed = self.instruction.read(cx).value().to_string();
        (typed.trim() != self.saved).then_some(typed)
    }

    /// Whether what is typed is neither what was saved nor `now`, which is.
    fn is_typed_over(&self, now: &str, cx: &App) -> bool {
        self.typed(cx).is_some_and(|typed| typed.trim() != now)
    }
}

pub struct WhoAppearsPanel {
    bardo: Entity<Bardo>,
    video: Option<VideoProjectId>,
    picked: Vec<Picked>,
    shown: WhoAppears,
    changed_after_plan: bool,
    notice: Option<Notice>,
    /// Those the user took off the video here: what was typed for them goes.
    let_go: Vec<WorldItemId>,
    /// The video whose words, kept while it was closed, the fields took in.
    holds: Option<VideoProjectId>,
    /// Whose instruction *Show* led to, not in view yet.
    shown_words: Option<(WorldItemId, Reveal)>,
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
            let_go: Vec::new(),
            holds: None,
            shown_words: None,
            _subscriptions: Vec::new(),
        }
    }

    /// Who is picked, by name.
    pub fn names(&self) -> Vec<&str> {
        self.picked
            .iter()
            .map(|picked| picked.character.name())
            .collect()
    }

    /// Whether the choice changed after the scenes were planned.
    pub fn changed_after_plan(&self) -> bool {
        self.changed_after_plan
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
            self.let_go.clear();
            self.holds = None;
            // Someone of the global library may be in both: what is typed
            // is of the one video.
            self.picked.clear();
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
                Some(mut kept)
                    if kept.saved == instruction || kept.is_typed_over(&instruction, cx) =>
                {
                    kept.character = character;
                    kept.saved = instruction;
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

    /// Whether an instruction is typed and not saved.
    pub fn dirty(&self, cx: &App) -> bool {
        self.picked.iter().any(|picked| picked.typed(cx).is_some())
    }

    /// The video whose words, kept while it was closed, are in the fields.
    pub fn holds(&self) -> Option<VideoProjectId> {
        self.holds
    }

    /// The instruction typed for each and not saved; `None` for one saved,
    /// or let go of here (#1011).
    pub fn typed(&self, cx: &App) -> Vec<(WorldItemId, Option<UnsavedText>)> {
        let picked = self.picked.iter().map(|picked| {
            let words = picked.typed(cx).map(|text| UnsavedText {
                text,
                over: picked.saved.clone(),
            });
            (picked.character.id, words)
        });
        let let_go = (self.let_go.iter())
            .filter(|gone| (self.picked.iter()).all(|picked| picked.character.id != **gone));
        picked.chain(let_go.map(|gone| (*gone, None))).collect()
    }

    /// Puts in the fields what was kept of the video, which just opened.
    pub fn take_kept(
        &mut self,
        kept: Vec<(WorldItemId, String)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.holds = self.video;
        for (item, text) in kept {
            let picked = (self.picked.iter()).find(|picked| picked.character.id == item);
            if let Some(picked) = picked {
                (picked.instruction).update(cx, |field, cx| field.set_value(text, window, cx));
            }
        }
        cx.notify();
    }

    /// Puts the keyboard in the instruction of `item`, in view on `page`.
    pub fn show_words(
        &mut self,
        item: WorldItemId,
        page: &ScrollHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let picked = (self.picked.iter()).find(|picked| picked.character.id == item);
        if let Some(picked) = picked {
            (picked.instruction).update(cx, |field, cx| {
                // After what is there, where the typing goes on.
                let end = field.value().len();
                field.set_selected_range(end..end, cx);
                field.focus(window, cx);
            });
            self.shown_words = Some((item, reveal(page)));
            cx.notify();
        }
    }

    /// The name of `item`, while the video may show it.
    pub fn name_of(&self, item: WorldItemId) -> Option<&str> {
        let picked = self.picked.iter().map(|picked| &picked.character);
        let other = self.shown.available.iter();
        let mut all = picked.chain(other);
        all.find(|of| of.id == item).map(|of| of.name())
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

    /// Saves the instructions typed and not saved. Says whether nothing is
    /// left to save; the panel says why when something is.
    pub fn save_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.dirty(cx) {
            return true;
        }
        let picks = self.picks(cx);
        self.set(picks, window, cx);
        !matches!(self.notice, Some(Notice::Error(_)))
    }

    fn add(&mut self, character: WorldItemId, window: &mut Window, cx: &mut Context<Self>) {
        let mut picks = self.picks(cx);
        picks.push(WorldPick {
            item: character,
            instruction: String::new(),
        });
        self.set(picks, window, cx);
    }

    #[cfg(test)]
    pub(crate) fn field_for_tests(&self, item: WorldItemId) -> Option<Entity<InputState>> {
        let picked = (self.picked.iter()).find(|picked| picked.character.id == item);
        picked.map(|picked| picked.instruction.clone())
    }

    /// The place of `item` among those drawn.
    #[cfg(test)]
    pub(crate) fn place_for_tests(&self, item: WorldItemId) -> usize {
        let mut picked = self.picked.iter();
        picked
            .position(|picked| picked.character.id == item)
            .unwrap()
    }

    /// Picks the first `count` items that may be, and says which.
    #[cfg(test)]
    pub(crate) fn pick_for_tests(
        &mut self,
        count: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<WorldItemId> {
        let items = self.shown.available.iter().map(|item| item.id);
        let items: Vec<WorldItemId> = items.take(count).collect();
        for item in &items {
            if self.field_for_tests(*item).is_none() {
                self.add(*item, window, cx);
            }
        }
        items
    }

    #[cfg(test)]
    pub(crate) fn remove_for_tests(
        &mut self,
        item: WorldItemId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.remove(item, window, cx);
    }

    /// Picks `item` and types its instruction, not saved.
    #[cfg(test)]
    pub(crate) fn pick_and_type_for_tests(
        &mut self,
        item: WorldItemId,
        instruction: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.add(item, window, cx);
        let field = self.picked[0].instruction.clone();
        field.update(cx, |field, cx| {
            field.set_value(instruction.to_owned(), window, cx)
        });
        cx.notify();
    }

    fn remove(&mut self, character: WorldItemId, window: &mut Window, cx: &mut Context<Self>) {
        let mut picks = self.picks(cx);
        picks.retain(|pick| pick.item != character);
        self.let_go.push(character);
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
        let shown = (self.shown_words.as_ref())
            .filter(|(item, _)| *item == id)
            .map(|(_, (pending, page))| kit::reveal_once(pending.clone(), Some(page)));
        kit::well(cx)
            .debug_selector(move || format!("who-appears-{ix}"))
            .relative()
            .children(shown)
            .w_full()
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
            .w_full()
            .gap_1()
            .child(div().text_body().font_semibold().child(tr(bardo, heading)))
            .when(!rows.is_empty(), |col| {
                col.child(v_flex().w_full().gap_2().children(rows))
            })
            .when(!offered.is_empty(), |col| {
                col.child(label(tr(bardo, Text::WhoAppearsBelongings)))
                    .child(h_flex().w_full().flex_wrap().gap_1().children(offered))
            })
            .when(!available.is_empty(), |col| {
                col.child(label(match full {
                    true => full_text,
                    false => tr(bardo, Text::WhoAppearsPickable),
                }))
                .child(h_flex().w_full().flex_wrap().gap_1().children(available))
            })
            .into_any_element()
    }
}

impl WhoAppearsPanel {
    /// The group's caption, as the settings' other groups have, with what
    /// the choice is behind its info mark.
    fn caption(&self, cx: &Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        h_flex()
            .gap_1()
            .items_center()
            .child(
                div()
                    .text_caption()
                    .font_semibold()
                    .text_color(look(cx).tokens.text2)
                    .child(tr(bardo, Text::WhoAppearsTitle).to_uppercase()),
            )
            .child(guide::info(
                bardo,
                "who-appears-info",
                tr(bardo, Text::WhoAppearsHint),
                guide::refs::SCENES_WHO_APPEARS,
            ))
            .into_any_element()
    }
}

impl Render for WhoAppearsPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.shows() {
            return div().into_any_element();
        }
        let caption = self.caption(cx);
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
            Notice::Error(text) => kit::said(Tone::Danger, text, bardo, cx),
        });
        let card = kit::card(cx)
            .w_full()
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
        v_flex()
            .w_full()
            .min_w_0()
            .gap_2()
            .child(caption)
            .child(card)
            .into_any_element()
    }
}
