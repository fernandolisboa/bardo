//! The *Pose sheet* of a World character (#824), look by look: the three
//! paid steps, each with its price first and its pictures reviewed before
//! the next; a pose's mouths laid over it and shown speaking; drawing
//! again, poses the user describes, and every mark, refusal and lost
//! answer. Rules, storage and the job live in `bardo_app`; this file maps
//! them to the screen.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use bardo_app::bardo_domain::{
    Figures, ImageModelRef, JobState, Look, MAX_POSES, Mouth, PoseKey, PosePictureId, PoseSheetId,
    PoseSlot, PoseState, WorldItemId,
};
use bardo_app::{
    Bardo, BudgetConsent, PoseCard, PoseDrawError, PoseDrawnWith, PoseFaces, PoseFrame, PosePlace,
    PoseScreen, PoseView, SetupTarget, SpendEstimate, TALK, TALK_STEP, Text, WorldError,
    nearest_mouth,
};
use gpui_kit::component::input::{InputState, TextareaState};
use gpui_kit::component::searchable_list::{SearchableListItem, SearchableVec};
use gpui_kit::component::select::{SelectEvent, SelectState};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Div, Entity, EventEmitter, FocusHandle, ObjectFit, RenderImage,
    ScrollHandle, SharedString, Subscription, Task, Window, div, img,
};

use crate::guide;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::library::Began;
use crate::shell::tr;
use crate::spend::{budget_question, review_cost, usual_price};

/// How often the drawing under way is checked.
const POLL_EVERY: Duration = Duration::from_millis(250);

/// The height of a pose in the strip and of the picked one; both as wide
/// as three quarters of it, the shape every pose has.
const TILE: f32 = 148.;
const SHOWN: f32 = 300.;

/// The pixels a pose shown speaking is made of, enough for a screen at
/// twice the scale.
const FACE_PIXELS: u32 = SHOWN as u32 * 2;
const TILE_PIXELS: u32 = TILE as u32 * 2;

/// One look of the picker.
#[derive(Clone, PartialEq)]
struct LookChoice {
    value: Look,
    title: SharedString,
}

impl SearchableListItem for LookChoice {
    type Value = Look;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn render(&self, _: &mut Window, _: &mut App) -> impl IntoElement {
        kit::option_name(self.title())
    }

    fn value(&self) -> &Look {
        &self.value
    }
}

/// Where on the card something was asked for: what came of it shows there,
/// since the card is taller than most windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    First,
    /// The picked pose, or one of its mouths.
    Picked(PoseSlot),
    /// *Try again* of one refused or lost.
    Retry(PoseSlot),
    KeepAll,
    Outdated,
    Poses,
    Mouths,
    Sheet,
}

/// A drawing to start.
#[derive(Debug, Clone, PartialEq)]
struct Draw {
    place: Place,
    slots: Vec<PoseSlot>,
    again: bool,
}

/// What waits for the user's word in the picked pose.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Ask {
    Again(PoseSlot),
    /// Keeping this picture takes the mouths of the one in use.
    Keep(PosePictureId),
    RemovePose,
    RemoveMouth(PosePictureId, PoseSlot),
}

impl Ask {
    /// The mouth it is about; `None` for one about the pose.
    fn mouth(self) -> Option<Mouth> {
        match self {
            Ask::Again(slot) | Ask::RemoveMouth(_, slot) => slot.mouth,
            Ask::Keep(_) | Ask::RemovePose => None,
        }
    }
}

/// What each button would cost now.
#[derive(Default)]
struct Prices {
    first: Option<SpendEstimate>,
    poses: Option<SpendEstimate>,
    mouths: Option<SpendEstimate>,
    outdated: Option<SpendEstimate>,
    /// One picture of the picked pose, by its place.
    one: HashMap<PoseSlot, SpendEstimate>,
    /// The picked pose's mouths, drawn again.
    at_stake: Option<SpendEstimate>,
}

/// The picked pose with its mouths, ready to draw.
struct Faces {
    closed: Arc<RenderImage>,
    mouths: Vec<(Mouth, Arc<RenderImage>)>,
}

impl Faces {
    fn of(made: PoseFaces) -> Option<Self> {
        Some(Self {
            closed: as_image(made.closed)?,
            mouths: made
                .mouths
                .into_iter()
                .map(|(mouth, frame)| Some((mouth, as_image(frame)?)))
                .collect::<Option<_>>()?,
        })
    }

    fn has(&self, mouth: Mouth) -> bool {
        self.mouths.iter().any(|(it, _)| *it == mouth)
    }

    fn shown(&self, mouth: Option<Mouth>) -> Arc<RenderImage> {
        nearest_mouth(mouth, |mouth| self.has(mouth))
            .and_then(|mouth| self.mouths.iter().find(|(it, _)| *it == mouth))
            .map_or_else(|| self.closed.clone(), |(_, image)| image.clone())
    }
}

pub(crate) fn as_image(frame: PoseFrame) -> Option<Arc<RenderImage>> {
    // RenderImage holds BGRA in an RGBA-typed buffer; no swizzle.
    let buffer = image::RgbaImage::from_raw(frame.width, frame.height, frame.bgra)?;
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(buffer)])))
}

/// The form of a pose the user describes.
struct OwnForm {
    name: Entity<InputState>,
    gesture: Entity<TextareaState>,
    error: Option<SharedString>,
}

/// What the picked pose's faces are made from: the pictures, and whether
/// the new mouths show.
type FacesOf = (Vec<PosePictureId>, bool);

/// A picture of the sheet at a height in pixels.
type Still = (PosePictureId, u32);

pub struct PoseSheetPanel {
    bardo: Entity<Bardo>,
    character: Option<WorldItemId>,
    /// The looks a sheet can be drawn in, as the World names them.
    looks: Vec<(Look, SharedString)>,
    /// A look asked for from a scene that the World does not name: the own
    /// notes of a loose video. Listed for that character alone.
    asked: Option<(WorldItemId, Look)>,
    choices: Vec<LookChoice>,
    look: Entity<SelectState<SearchableVec<LookChoice>>>,
    /// The form above has changes the drawing would not see.
    unsaved: bool,
    /// The model picked for the first pose (#828); `None` takes the one a
    /// sheet starts with.
    model: Option<ImageModelRef>,
    screen: Option<Rc<PoseScreen>>,
    prices: Prices,
    /// How many composed scenes keeping a waiting picture of the picked
    /// pose composes again (#826), and keeping all those with no mark.
    scenes_again: HashMap<PosePictureId, usize>,
    all_again: usize,
    picked: PoseKey,
    /// What the user ticked or left out, against what is ticked at first.
    ticks: HashMap<PoseSlot, bool>,
    ask: Option<Ask>,
    confirm_sheet: bool,
    /// A drawing past the budget, waiting for the user's answer.
    over: Option<(Draw, SpendEstimate)>,
    own: Option<OwnForm>,
    notice: Option<(Tone, SharedString)>,
    /// Where the user last asked for something.
    at: Option<Place>,
    /// The scroll of the form the card is in.
    scroll: ScrollHandle,
    /// What just opened, and what just came of a click, scroll into view.
    show_question: Rc<Cell<bool>>,
    show_answer: Rc<Cell<bool>>,
    /// The section itself does, when another screen led to it.
    show_section: Rc<Cell<bool>>,
    /// And the *Keep* of a pose reached from the line that says it waits.
    show_keep: Rc<kit::Reveal>,
    /// It takes the keyboard too: the next Tab goes on from there.
    keep_focus: Rc<Cell<bool>>,
    /// And the way to the next pose that waits, beside what came of the
    /// answer to one.
    next_focus: Rc<Cell<bool>>,
    /// Where Tab goes on from once what was pressed is gone and nothing
    /// waits: what came of it, or the picked pose.
    stay_focus: FocusHandle,
    /// The answer of a question that changes nothing takes the keyboard as
    /// it opens.
    ask_focus: Rc<Cell<bool>>,
    /// The mouths of the pose gone to are still being laid over it, and
    /// what they show over *Keep* moves it.
    arriving: bool,
    /// The user came to the poses: the *Keep* of the picked one may lead.
    /// Until then the way to it does, over the form.
    reached: bool,
    /// Something of the character's leads before any pose.
    outranked: bool,
    /// The strip's pictures and the ones that wait, each at the height it
    /// was made for; `None` for one that cannot be read.
    stills: HashMap<Still, Option<Arc<RenderImage>>>,
    drawing_stills: Task<()>,
    faces: Option<Faces>,
    faces_failed: bool,
    faces_of: FacesOf,
    making: Task<()>,
    /// The mouth shown while it is still.
    mouth: Option<Mouth>,
    /// The mouths in use show rather than the ones waiting.
    old_mouths: bool,
    /// The step of [`TALK`] shown, while the pose speaks.
    speaking: Option<(usize, Task<()>)>,
    revision: u64,
    _poll: Task<()>,
    _subscription: Subscription,
}

impl EventEmitter<Began> for PoseSheetPanel {}

impl PoseSheetPanel {
    pub fn new(
        bardo: Entity<Bardo>,
        scroll: ScrollHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let look = cx.new(|cx| {
            SelectState::new(SearchableVec::new(Vec::new()), None, window, cx).searchable(true)
        });
        let subscription = cx.subscribe(
            &look,
            |this, _, event: &SelectEvent<SearchableVec<LookChoice>>, cx| {
                if let SelectEvent::Confirm(Some(_)) = event {
                    this.start_over();
                    this.load(cx);
                    this.open_on_new_mouth();
                    cx.notify();
                }
            },
        );
        let poll = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL_EVERY).await;
                if this.update(cx, |this, cx| this.poll(cx)).is_err() {
                    break;
                }
            }
        });
        let revision = bardo.read(cx).jobs_revision();
        cx.on_release(|panel, cx| {
            panel.free_faces(cx);
            for image in panel.stills.drain().filter_map(|(_, image)| image) {
                cx.drop_image(image, None);
            }
        })
        .detach();
        Self {
            bardo,
            character: None,
            looks: Vec::new(),
            asked: None,
            choices: Vec::new(),
            look,
            unsaved: false,
            model: None,
            screen: None,
            prices: Prices::default(),
            scenes_again: HashMap::new(),
            all_again: 0,
            picked: PoseKey::Rest,
            ticks: HashMap::new(),
            ask: None,
            confirm_sheet: false,
            over: None,
            own: None,
            notice: None,
            at: None,
            scroll,
            show_question: Rc::default(),
            show_answer: Rc::default(),
            show_section: Rc::default(),
            show_keep: Rc::default(),
            next_focus: Rc::default(),
            stay_focus: cx.focus_handle(),
            ask_focus: Rc::default(),
            keep_focus: Rc::default(),
            arriving: false,
            reached: false,
            outranked: false,
            stills: HashMap::new(),
            drawing_stills: Task::ready(()),
            faces: None,
            faces_failed: false,
            faces_of: FacesOf::default(),
            making: Task::ready(()),
            mouth: None,
            old_mouths: false,
            speaking: None,
            revision,
            _poll: poll,
            _subscription: subscription,
        }
    }

    /// Shows `character`'s sheets, opening on a look it has one in.
    /// `looks` are those a sheet can be drawn in.
    pub fn show(
        &mut self,
        character: Option<WorldItemId>,
        looks: &[(Look, SharedString)],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let another = self.character != character;
        self.character = character;
        self.looks = looks.to_vec();
        if another {
            self.start_over();
            self.own = None;
        }
        self.list_looks(another, window, cx);
        self.load(cx);
        if another {
            self.open_on_new_mouth();
        }
        cx.notify();
    }

    /// Turns to the sheet in `look` and brings the section into view.
    pub fn show_look(&mut self, look: Option<&Look>, window: &mut Window, cx: &mut Context<Self>) {
        self.asked = self.character.zip(look.cloned());
        self.list_looks(false, window, cx);
        if let Some(look) = look.filter(|look| self.chosen_look(cx).as_ref() != Some(*look)) {
            self.look
                .update(cx, |select, cx| select.set_selected_value(look, window, cx));
            self.start_over();
            self.load(cx);
            self.open_on_new_mouth();
        }
        self.show_section.set(true);
        self.reached = true;
        cx.notify();
    }

    /// The poses that wait for the user, the longest waiting first, by name.
    pub fn waiting(&self, bardo: &Bardo) -> Vec<(PoseKey, SharedString)> {
        let Some(screen) = &self.screen else {
            return Vec::new();
        };
        (screen.waiting_poses().into_iter())
            .map(|key| (key, self.slot_name(screen, PoseSlot::pose(key), bardo)))
            .collect()
    }

    /// Whether something the user is at here leads, or asks for an answer:
    /// the way to a pose that waits does not then.
    pub fn is_answering(&self) -> bool {
        self.ask.is_some()
            || self.over.is_some()
            || self.confirm_sheet
            || self.own.is_some()
            || (self.reached && (self.to_keep().is_some() || self.next_waiting().is_some()))
    }

    /// What waits first of the picked pose.
    fn to_keep(&self) -> Option<PoseSlot> {
        let screen = self.screen.as_ref().filter(|screen| !screen.linked)?;
        let (slot, _) = screen.card(self.picked)?.to_keep().next()?;
        Some(slot)
    }

    /// The pose to go to once the picked one is answered: the one that
    /// waits longest, offered beside what came of the answer.
    fn next_waiting(&self) -> Option<PoseKey> {
        let screen = self.screen.as_ref().filter(|screen| !screen.linked)?;
        let answered = matches!(self.at, Some(Place::Picked(_)))
            && matches!(self.notice, Some((Tone::Success | Tone::Neutral, _)));
        if !answered || self.to_keep().is_some() {
            return None;
        }
        screen.waiting_poses().first().copied()
    }

    /// After an answer: what waits next is in view, with the keyboard
    /// (#1021). With nothing left, Tab goes on from what came of it.
    fn lead_on(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.to_keep().is_some() {
            self.show_answer.set(false);
            self.show_keep.ask();
            self.keep_focus.set(true);
        } else if self.next_waiting().is_some() {
            self.next_focus.set(true);
        } else {
            window.focus(&self.stay_focus, cx);
        }
    }

    /// Leaves a question unanswered: the keyboard goes back to what waits,
    /// or to the pose.
    fn cancel_ask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let kept = matches!(self.ask, Some(Ask::Keep(_)));
        self.ask = None;
        self.over = None;
        if kept && self.to_keep().is_some() {
            self.keep_focus.set(true);
        } else {
            window.focus(&self.stay_focus, cx);
        }
        cx.notify();
    }

    /// Whether the *Keep* of `slot` leads the page.
    fn leads(&self, slot: PoseSlot) -> bool {
        self.reached
            && self.ask.is_none()
            && !self.outranked
            && !self.unsaved
            && self.to_keep() == Some(slot)
    }

    /// Opens `pose` with what waits of it in view.
    pub fn go_to(&mut self, pose: PoseKey, cx: &mut Context<Self>) {
        self.pick(pose, cx);
        self.show_keep.ask();
        self.keep_focus.set(true);
        self.arriving = self.faces.is_none() && !self.faces_failed && !self.faces_of.0.is_empty();
        cx.notify();
    }

    /// `buttons` of `slot`; those of the picture that waits first come into
    /// view once asked for.
    fn keep_row(&self, slot: PoseSlot, buttons: Div) -> Div {
        if self.to_keep() != Some(slot) {
            return buttons;
        }
        buttons
            .relative()
            .debug_selector(|| "pose-leads".to_owned())
            .child(kit::reveal_settled(&self.show_keep, &self.scroll))
    }

    /// Whether what the character's own part of the page asks for leads
    /// before any pose.
    pub fn set_outranked(&mut self, outranked: bool, cx: &mut Context<Self>) {
        if self.outranked != outranked {
            self.outranked = outranked;
            cx.notify();
        }
    }

    /// As the character opens: no pose picked yet.
    #[cfg(test)]
    pub(crate) fn start_over_for_tests(&mut self, cx: &mut Context<Self>) {
        self.start_over();
        cx.notify();
    }

    #[cfg(test)]
    pub(crate) fn said_kept_for_tests(&self) -> bool {
        matches!(self.notice, Some((Tone::Success, _)))
    }

    /// Whether the keyboard is on what came of the last answer.
    #[cfg(test)]
    pub(crate) fn stays_for_tests(&self, window: &Window, cx: &App) -> bool {
        self.stay_focus.contains_focused(window, cx)
    }

    /// Whether the character's form has changes that are not saved.
    pub fn set_unsaved(&mut self, unsaved: bool, cx: &mut Context<Self>) {
        if self.unsaved != unsaved {
            self.unsaved = unsaved;
            cx.notify();
        }
    }

    /// Forgets what the user was doing with the sheet shown before.
    fn start_over(&mut self) {
        self.picked = PoseKey::Rest;
        self.reached = false;
        self.show_keep.forget();
        self.keep_focus.set(false);
        self.next_focus.set(false);
        self.arriving = false;
        self.model = None;
        self.ticks.clear();
        self.ask = None;
        self.confirm_sheet = false;
        self.over = None;
        self.own = None;
        self.notice = None;
        self.at = None;
        self.mouth = None;
        self.old_mouths = false;
        self.speaking = None;
    }

    /// The mouths of the picked pose that wait for the user and have
    /// something to show.
    fn new_mouths(&self) -> Vec<(Mouth, PosePictureId)> {
        self.screen
            .as_ref()
            .and_then(|screen| screen.card(self.picked))
            .into_iter()
            .flat_map(|card| &card.mouths)
            .filter_map(|(mouth, place)| {
                let view = place.waiting.as_ref()?;
                (!view.is_unchanged()).then_some((*mouth, view.picture.id))
            })
            .collect()
    }

    /// Shows the first mouth that waits, so none is kept unseen.
    fn open_on_new_mouth(&mut self) {
        self.mouth = self.new_mouths().first().map(|(mouth, _)| *mouth);
    }

    /// The looks of the picker: those with a sheet first, with how much it
    /// holds, then the rest.
    fn list_looks(&mut self, another: bool, window: &mut Window, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        let drawn = self
            .character
            .and_then(|character| bardo.pose_looks(character).ok())
            .unwrap_or_default();
        let name = |look: &Look| {
            self.looks
                .iter()
                .find(|(known, _)| known == look)
                .map_or_else(
                    || crate::world::WorldScreen::look_name(bardo, look, ""),
                    |(_, name)| name.clone(),
                )
        };
        let with_count = |(look, kept): &(Look, usize)| {
            let name = name(look);
            let text = match kept {
                0 => return name,
                1 => Text::PoseLookOne,
                _ => Text::PoseLookMany,
            };
            bardo
                .text_with(text, &[("look", &name), ("n", &kept.to_string())])
                .into()
        };
        let rest = self
            .looks
            .iter()
            .filter(|(look, _)| !drawn.iter().any(|(has, _)| has == look))
            .map(|(look, name)| (look.clone(), name.clone()));
        let asked = (self.asked.as_ref())
            .filter(|(character, _)| self.character == Some(*character))
            .map(|(_, look)| look)
            .filter(|look| !drawn.iter().any(|(has, _)| has == *look))
            .filter(|look| !self.looks.iter().any(|(has, _)| has == *look))
            .map(|look| (look.clone(), name(look)));
        let choices: Vec<LookChoice> = drawn
            .iter()
            .map(|look| (look.0.clone(), with_count(look)))
            .chain(rest)
            .chain(asked)
            .map(|(value, title)| LookChoice { value, title })
            .collect();
        if choices == self.choices && !another {
            return;
        }
        self.look.update(cx, |select, cx| {
            let chosen = select
                .selected_value()
                .filter(|look| !another && choices.iter().any(|choice| choice.value == **look))
                .or(choices.first().map(|choice| &choice.value))
                .cloned();
            select.set_items(SearchableVec::new(choices.clone()), window, cx);
            if let Some(chosen) = chosen {
                select.set_selected_value(&chosen, window, cx);
            }
        });
        self.choices = choices;
    }

    fn chosen_look(&self, cx: &App) -> Option<Look> {
        self.look.read(cx).selected_value().cloned()
    }

    /// Reads the sheet again.
    fn load(&mut self, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        let screen = self
            .character
            .zip(self.chosen_look(cx))
            .and_then(|(character, look)| {
                bardo
                    .pose_screen(character, &look, self.model.as_ref())
                    .ok()
            });
        if let Some(screen) = &screen
            && screen.card(self.picked).is_none()
        {
            self.picked = PoseKey::Rest;
            self.ask = None;
        }
        self.screen = screen.map(Rc::new);
        self.price(cx);
        self.count_scenes(cx);
        self.make_stills(cx);
        self.make_faces(cx);
    }

    /// Counts the scenes that keeping what waits composes again.
    fn count_scenes(&mut self, cx: &App) {
        self.scenes_again.clear();
        self.all_again = 0;
        let (Some(screen), Some(character), Some(sheet)) =
            (self.screen.clone(), self.character, self.sheet_id())
        else {
            return;
        };
        if screen.linked {
            return;
        }
        let bardo = self.bardo.read(cx);
        let count = |pictures: &[PosePictureId]| {
            (bardo.scenes_a_pose_changes(character, sheet, pictures)).unwrap_or_default()
        };
        self.scenes_again = (screen.card(self.picked).into_iter())
            .flat_map(|card| std::iter::once(&card.place).chain(card.mouths.iter().map(|m| &m.1)))
            .filter_map(|place| place.waiting.as_ref())
            .map(|view| (view.picture.id, count(&[view.picture.id])))
            .collect();
        let all = screen.plainly_kept();
        if all.len() > 1 {
            self.all_again = count(&all);
        }
    }

    /// *Keeping it composes n scenes again, for free*; nothing with none.
    fn scenes_line(&self, scenes: usize, all: bool, cx: &App) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let text = match (scenes, all) {
            (0, _) => return None,
            (1, false) => Text::PoseScenesAgainOne,
            (1, true) => Text::PoseScenesAgainAllOne,
            (_, false) => Text::PoseScenesAgain,
            (_, true) => Text::PoseScenesAgainAll,
        };
        let said = bardo.text_with(text, &[("n", &scenes.to_string())]);
        Some(Self::muted(SharedString::from(said), cx).into_any_element())
    }

    fn scenes_again(&self, picture: PosePictureId) -> usize {
        self.scenes_again.get(&picture).copied().unwrap_or_default()
    }

    /// Works out what each button would cost now.
    fn price(&mut self, cx: &App) {
        self.prices = Prices::default();
        let (Some(screen), Some(character), Some(look)) =
            (self.screen.clone(), self.character, self.chosen_look(cx))
        else {
            return;
        };
        if screen.linked || screen.work.is_some() {
            return;
        }
        let bardo = self.bardo.read(cx);
        let of = |slots: &[PoseSlot], again: bool| {
            if slots.is_empty() {
                return None;
            }
            let step = bardo.pose_step_with(character, &look, slots, again, self.model.as_ref());
            step.ok().map(|step| step.estimate)
        };
        let card = screen.card(self.picked);
        let places: Vec<PoseSlot> = std::iter::once(PoseSlot::pose(self.picked))
            .chain(
                card.iter()
                    .flat_map(|card| &card.mouths)
                    .map(|(mouth, _)| PoseSlot::mouth(self.picked, *mouth)),
            )
            .collect();
        self.prices = Prices {
            first: of(&[PoseSlot::FIRST], true),
            poses: of(&self.ticked(&screen.offered_poses()), false),
            mouths: of(&self.ticked(&screen.offered_mouths()), false),
            outdated: of(&screen.outdated_poses(), true),
            one: places
                .into_iter()
                .filter_map(|slot| Some((slot, of(&[slot], true)?)))
                .collect(),
            at_stake: of(
                &card.map(PoseCard::mouths_at_stake).unwrap_or_default(),
                true,
            ),
        };
    }

    fn is_ticked(&self, slot: PoseSlot) -> bool {
        *self
            .ticks
            .get(&slot)
            .unwrap_or(&PoseScreen::is_ticked_at_first(slot))
    }

    fn ticked(&self, offered: &[PoseSlot]) -> Vec<PoseSlot> {
        offered
            .iter()
            .copied()
            .filter(|slot| self.is_ticked(*slot))
            .collect()
    }

    fn free_faces(&mut self, cx: &mut App) {
        if let Some(faces) = self.faces.take() {
            cx.drop_image(faces.closed, None);
            for (_, image) in faces.mouths {
                cx.drop_image(image, None);
            }
        }
    }

    /// Draws the strip's pictures and the picked pose's new one, off the UI
    /// thread, each once, and lets go of those no longer shown.
    fn make_stills(&mut self, cx: &mut Context<Self>) {
        let shown: Vec<Still> = self.screen.as_ref().map_or_else(Vec::new, |screen| {
            let tiles = screen
                .poses
                .iter()
                .filter_map(|card| card.place.kept.as_ref().or(card.place.waiting.as_ref()))
                .map(|view| (view.picture.id, TILE_PIXELS));
            let new = screen
                .card(self.picked)
                .and_then(|card| card.place.waiting.as_ref())
                .map(|view| (view.picture.id, FACE_PIXELS));
            tiles.chain(new).collect()
        });
        for (_, image) in self.stills.extract_if(|still, _| !shown.contains(still)) {
            if let Some(image) = image {
                cx.drop_image(image, None);
            }
        }
        let bardo = self.bardo.read(cx);
        let wanted: Vec<_> = shown
            .into_iter()
            .filter(|still| !self.stills.contains_key(still))
            .filter_map(|still| {
                let sheet = self.screen.as_ref()?.sheet.as_ref()?;
                Some((still, bardo.pose_still(self.character?, sheet, still.0)?))
            })
            .collect();
        // What an earlier call had yet to draw is among what this one wants.
        self.drawing_stills = cx.spawn(async move |this, cx| {
            for (still, picture) in wanted {
                let work = async move { picture.faces(still.1) };
                let made = cx.background_executor().spawn(work).await;
                let image = made.ok().and_then(|made| as_image(made.closed));
                let kept = this.update(cx, |this, cx| {
                    this.stills.insert(still, image);
                    cx.notify();
                });
                if kept.is_err() {
                    break;
                }
            }
        });
    }

    /// The picture made for `still`: a spinner until it is, and why there
    /// is none when it cannot be read.
    fn still(&self, still: Still, cx: &App) -> AnyElement {
        match self.stills.get(&still) {
            Some(Some(image)) => img(image.clone())
                .size_full()
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
            Some(None) if still.1 == FACE_PIXELS => self.unreadable(cx),
            Some(None) => div().into_any_element(),
            None => Spinner::new().into_any_element(),
        }
    }

    fn unreadable(&self, cx: &App) -> AnyElement {
        let text = tr(self.bardo.read(cx), Text::PosePreviewFailed);
        div()
            .p_3()
            .child(kit::notice(Tone::Danger, text, cx))
            .into_any_element()
    }

    /// Lays the picked pose's mouths over it, off the UI thread, when it
    /// or they changed.
    fn make_faces(&mut self, cx: &mut Context<Self>) {
        let card = self
            .screen
            .as_ref()
            .and_then(|screen| screen.card(self.picked));
        let of: FacesOf = (
            card.filter(|card| card.place.kept.is_some())
                .into_iter()
                .flat_map(|card| {
                    let mouths = card.mouths.iter().map(|(_, place)| place);
                    std::iter::once(&card.place).chain(mouths)
                })
                .flat_map(PosePlace::views)
                .map(|view| view.picture.id)
                .collect(),
            self.old_mouths,
        );
        if of == self.faces_of {
            return;
        }
        if of.0.first() != self.faces_of.0.first() {
            // Another pose: the last one never shows under its name.
            self.free_faces(cx);
        }
        self.faces_of = of;
        self.faces_failed = false;
        let bardo = self.bardo.read(cx);
        let talk = self.screen.as_ref().and_then(|screen| {
            bardo.pose_talk(
                self.character?,
                screen.sheet.as_ref()?,
                self.picked,
                !self.old_mouths,
            )
        });
        let Some(talk) = talk else {
            self.free_faces(cx);
            self.speaking = None;
            self.making = Task::ready(());
            return;
        };
        self.making = cx.spawn(async move |this, cx| {
            let work = async move { talk.faces(FACE_PIXELS) };
            let made = cx.background_executor().spawn(work).await;
            let _ = this.update(cx, |this, cx| {
                this.free_faces(cx);
                this.faces = made.ok().and_then(Faces::of);
                this.faces_failed = this.faces.is_none();
                if std::mem::take(&mut this.arriving) {
                    this.show_keep.ask();
                }
                if this
                    .faces
                    .as_ref()
                    .is_none_or(|faces| faces.mouths.is_empty())
                {
                    this.speaking = None;
                }
                cx.notify();
            });
        });
    }

    /// Follows the drawing: each picture shows as it arrives.
    fn poll(&mut self, cx: &mut Context<Self>) {
        let revision = self.bardo.read(cx).jobs_revision();
        if revision == self.revision {
            return;
        }
        self.revision = revision;
        let before = self.screen.clone();
        let had = self.new_mouths();
        self.load(cx);
        if let Some((mouth, _)) = self.new_mouths().iter().find(|new| !had.contains(new)) {
            self.mouth = Some(*mouth);
            self.old_mouths = false;
            self.make_faces(cx);
        }
        if self.screen != before {
            cx.notify();
        }
    }

    /// The looks' counts and the sheet after a change of the user's.
    fn changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.list_looks(false, window, cx);
        self.load(cx);
        cx.notify();
    }

    /// Says how `result` went; `true` when it went well.
    fn acted(
        &mut self,
        result: Result<(), PoseDrawError>,
        done: Option<(Tone, Text)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        cx.emit(Began);
        let bardo = self.bardo.read(cx);
        self.ask = None;
        self.over = None;
        self.confirm_sheet = false;
        self.notice = match &result {
            Ok(()) => done.map(|(tone, text)| (tone, tr(bardo, text))),
            Err(error) => Some((Tone::Danger, bardo.pose_error_text(error).into())),
        };
        self.show_answer.set(true);
        self.changed(window, cx);
        result.is_ok()
    }

    fn sheet_id(&self) -> Option<PoseSheetId> {
        Some(self.screen.as_ref()?.sheet.as_ref()?.id)
    }

    fn draw(
        &mut self,
        draw: Draw,
        consent: BudgetConsent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(character), Some(look)) = (self.character, self.chosen_look(cx)) else {
            return;
        };
        self.at = Some(match draw.place {
            Place::Retry(slot) => Place::Picked(slot),
            place => place,
        });
        let started = self.bardo.read(cx).draw_poses_with(
            character,
            &look,
            &draw.slots,
            draw.again,
            self.model.as_ref(),
            consent,
        );
        match started {
            Err(PoseDrawError::World(WorldError::OverBudget(estimate))) => {
                self.notice = None;
                self.over = Some((draw, estimate));
                self.show_question.set(true);
                cx.notify();
            }
            started => {
                self.acted(started.map(|_| ()), None, window, cx);
            }
        }
    }

    fn cancel_work(&mut self, cx: &mut Context<Self>) {
        if let Some(work) = self.screen.as_ref().and_then(|screen| screen.work.as_ref()) {
            // One that ended meanwhile shows how it ended.
            let _ = self.bardo.read(cx).cancel_job(work.job);
        }
        self.load(cx);
        cx.notify();
    }

    fn keep(
        &mut self,
        pictures: &[PosePictureId],
        place: Place,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(character), Some(sheet)) = (self.character, self.sheet_id()) else {
            return;
        };
        self.at = Some(place);
        let kept = self.bardo.read(cx).keep_poses(character, sheet, pictures);
        if self.acted(kept, Some((Tone::Success, Text::PoseKept)), window, cx) {
            self.lead_on(window, cx);
        }
    }

    fn discard(
        &mut self,
        picture: PosePictureId,
        slot: PoseSlot,
        said: Text,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(character), Some(sheet)) = (self.character, self.sheet_id()) else {
            return;
        };
        self.at = Some(Place::Picked(slot));
        let gone = self.bardo.read(cx).discard_pose(character, sheet, picture);
        if self.acted(gone, Some((Tone::Neutral, said)), window, cx) {
            self.lead_on(window, cx);
        }
    }

    fn remove_pose(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(character), Some(sheet)) = (self.character, self.sheet_id()) else {
            return;
        };
        self.at = Some(Place::Picked(PoseSlot::pose(self.picked)));
        let bardo = self.bardo.read(cx);
        let gone = bardo.remove_pose(character, sheet, self.picked);
        if self.acted(gone, Some((Tone::Neutral, Text::PoseRemoved)), window, cx) {
            self.lead_on(window, cx);
        }
    }

    fn remove_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(character), Some(sheet)) = (self.character, self.sheet_id()) else {
            return;
        };
        self.at = Some(Place::Sheet);
        let gone = self.bardo.read(cx).remove_pose_sheet(character, sheet);
        if self.acted(gone, Some((Tone::Neutral, Text::PoseRemoved)), window, cx) {
            self.ticks.clear();
            self.own = None;
        }
    }

    fn open_own(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        let hint = tr(bardo, Text::PoseOwnNamePlaceholder);
        let gesture_hint = tr(bardo, Text::PoseOwnGesturePlaceholder);
        self.own = Some(OwnForm {
            name: cx.new(|cx| InputState::new(window, cx).placeholder(hint)),
            gesture: cx.new(|cx| {
                TextareaState::new(window, cx)
                    .auto_grow(3, 5)
                    .placeholder(gesture_hint)
            }),
            error: None,
        });
        cx.notify();
    }

    fn save_own(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(character), Some(sheet), Some(form)) =
            (self.character, self.sheet_id(), self.own.as_ref())
        else {
            return;
        };
        let name = form.name.read(cx).value().to_string();
        let gesture = form.gesture.read(cx).value().to_string();
        let bardo = self.bardo.read(cx);
        match bardo.describe_pose(character, sheet, &name, &gesture) {
            Ok(_) => {
                self.own = None;
                self.at = Some(Place::Poses);
                self.acted(
                    Ok(()),
                    Some((Tone::Success, Text::PoseOwnAdded)),
                    window,
                    cx,
                );
            }
            Err(error) => {
                let said = bardo.pose_error_text(&error).into();
                if let Some(form) = self.own.as_mut() {
                    form.error = Some(said);
                }
                cx.notify();
            }
        }
    }

    fn pick(&mut self, pose: PoseKey, cx: &mut Context<Self>) {
        self.reached = true;
        if self.picked != pose {
            self.picked = pose;
            self.ask = None;
            self.over = None;
            self.notice = None;
            self.old_mouths = false;
            self.speaking = None;
            self.open_on_new_mouth();
            self.price(cx);
            self.count_scenes(cx);
            self.make_stills(cx);
            self.make_faces(cx);
        }
        cx.notify();
    }

    fn speak(&mut self, speaks: bool, cx: &mut Context<Self>) {
        self.speaking = speaks.then(|| {
            let task = cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(TALK_STEP).await;
                    let on = this.update(cx, |this, cx| {
                        if let Some((step, _)) = this.speaking.as_mut() {
                            *step = (*step + 1) % TALK.len();
                            cx.notify();
                        }
                    });
                    if on.is_err() {
                        break;
                    }
                }
            });
            (0, task)
        });
        cx.notify();
    }

    fn muted(text: impl IntoElement, cx: &App) -> Div {
        div()
            .text_caption()
            .text_color(cx.theme().muted_foreground)
            .child(text)
    }

    /// Whether nothing can be asked for now, whatever it is.
    fn holds(&self, screen: &PoseScreen) -> bool {
        self.unsaved
            || screen.linked
            || screen.work.is_some()
            || screen.missing_key.is_some()
            || self.over.is_some()
    }

    fn slot_name(&self, screen: &PoseScreen, slot: PoseSlot, bardo: &Bardo) -> SharedString {
        match slot.mouth {
            Some(mouth) => tr(bardo, Text::PoseMouthName(mouth)),
            None => bardo.pose_name(screen.sheet.as_ref(), slot.pose).into(),
        }
    }

    /// `question` just opened by a click, scrolled into view once.
    fn opened(&self, question: impl IntoElement) -> AnyElement {
        div()
            .relative()
            .child(question)
            .child(kit::reveal_once(
                Rc::clone(&self.show_question),
                Some(&self.scroll),
            ))
            .into_any_element()
    }

    fn open_ask(&mut self, ask: Ask, cx: &mut Context<Self>) {
        cx.emit(Began);
        self.ask = Some(ask);
        self.ask_focus.set(true);
        self.notice = None;
        self.show_question.set(true);
        cx.notify();
    }

    /// Where what came of the last click shows: where it was asked for, or
    /// the nearest place still there. `None` is the top of the card.
    fn answer_place(&self, screen: &PoseScreen) -> Option<Place> {
        let picked = PoseSlot::pose(self.picked);
        let card = screen.card(self.picked);
        let strip = (!screen.poses.is_empty()).then_some(Place::KeepAll);
        match self.at? {
            Place::First if screen.is_blank() => Some(Place::First),
            Place::First => card.map(|_| Place::Picked(picked)),
            Place::Picked(slot) | Place::Retry(slot) => match card {
                Some(card) if slot.pose == card.key => {
                    let there = card
                        .mouths
                        .iter()
                        .any(|(mouth, _)| slot.mouth == Some(*mouth));
                    Some(Place::Picked(if there { slot } else { picked }))
                }
                _ => strip,
            },
            Place::KeepAll => strip,
            place @ (Place::Outdated | Place::Poses | Place::Mouths) => {
                screen.grows().then_some(place)
            }
            Place::Sheet if screen.sheet.is_some() => Some(Place::Sheet),
            Place::Sheet => screen.is_blank().then_some(Place::First),
        }
    }

    /// Whether there is something to say at `place`, so a step whose last
    /// picture is on its way stays there to say it.
    fn answers_at(&self, place: Place, screen: &PoseScreen) -> bool {
        self.answer_place(screen) == Some(place)
            && (self.notice.is_some() || screen.work.is_some() || screen.stopped.is_some())
    }

    /// The drawing under way, how the last one stopped and what came of a
    /// click, when they show at `place`.
    fn render_answer(
        &self,
        place: Option<Place>,
        screen: &PoseScreen,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.answer_place(screen) != place {
            return None;
        }
        let work = self.render_work(screen, cx);
        let notice = self
            .notice
            .clone()
            .map(|(tone, text)| kit::notice(tone, text, cx));
        if work.is_none() && notice.is_none() {
            return None;
        }
        Some(
            v_flex()
                .relative()
                .when(self.notice.is_some(), |answer| {
                    answer.track_focus(&self.stay_focus)
                })
                .gap_2()
                .children(work)
                .children(notice)
                .children(self.render_next_waiting(screen, cx))
                .child(kit::reveal_once(
                    Rc::clone(&self.show_answer),
                    Some(&self.scroll),
                ))
                .into_any_element(),
        )
    }

    /// *Review Pointing*, under the answer to the pose before it.
    fn render_next_waiting(
        &self,
        screen: &PoseScreen,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let next = self.next_waiting()?;
        let bardo = self.bardo.read(cx);
        let name = self.slot_name(screen, PoseSlot::pose(next), bardo);
        let leads = self.reached && self.ask.is_none() && !self.outranked && !self.unsaved;
        let go = kit::button(
            "pose-next",
            bardo.text_with(Text::PoseReview, &[("pose", &name)]),
            kit::lead_if(leads, kit::Lead::Decision),
        )
        .taking_focus(&self.next_focus)
        .debug_selector(|| "pose-next".to_owned())
        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.go_to(next, cx)));
        Some(kit::buttons().child(go).into_any_element())
    }

    /// The question a drawing asked for at `place` raised, past a budget.
    fn budget(&self, place: Place, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (draw, estimate) = self.over.as_ref().filter(|(draw, _)| draw.place == place)?;
        let draw = draw.clone();
        let bardo = self.bardo.read(cx);
        let question = budget_question(
            "pose-budget",
            bardo,
            estimate,
            cx,
            cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.draw(draw.clone(), BudgetConsent::Confirmed, window, cx)
            }),
            cx.listener(|this, _: &ClickEvent, _, cx| {
                this.over = None;
                cx.notify();
            }),
        );
        Some(self.opened(question))
    }

    /// A paid button and, past the budget, the
    /// question it raised.
    #[allow(clippy::too_many_arguments)]
    fn paid(
        &self,
        id: impl Into<gpui_kit::ElementId>,
        label: Text,
        price: Option<&SpendEstimate>,
        draw: Draw,
        held: bool,
        beside: Vec<AnyElement>,
        cx: &mut Context<Self>,
    ) -> Div {
        let budget = self.budget(draw.place, cx);
        let bardo = self.bardo.read(cx);
        let priced = price.and_then(|price| usual_price(bardo, price));
        let button = kit::paid(id, tr(bardo, label), kit::Rank::Secondary, priced)
            .disabled(held || draw.slots.is_empty() || price.is_none())
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.draw(draw.clone(), BudgetConsent::Ask, window, cx)
            }));
        v_flex()
            .gap_1()
            .child(kit::buttons().child(button).children(beside))
            .children(budget)
    }

    /// What stands in the way, and what the user should know first.
    fn render_notices(&self, screen: &PoseScreen, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let bardo = self.bardo.read(cx);
        let model = screen
            .model
            .as_ref()
            .map(|model| bardo.picture_model_name(model))
            .unwrap_or_default();
        let say = |tone, text: String| kit::notice(tone, text, cx).into_any_element();
        let mut said = Vec::new();
        if screen.linked {
            said.push(say(Tone::Info, bardo.text(Text::PoseLinked).into_owned()));
            return said;
        }
        if let Some(provider) = screen.missing_key {
            let name = bardo.text(Text::ProviderName(provider)).into_owned();
            let text = bardo.text_with(
                Text::PoseMissingKey,
                &[("model", &model), ("provider", &name)],
            );
            said.push(
                v_flex()
                    .gap_1()
                    .child(kit::notice(Tone::Warning, text, cx))
                    .child(
                        kit::buttons().child(
                            kit::button(
                                "pose-add-key",
                                tr(bardo, Text::PoseAddKey),
                                kit::Rank::Secondary,
                            )
                            .on_click(move |_, window, cx| {
                                guide::open_setup(SetupTarget::Key(provider), window, cx)
                            }),
                        ),
                    )
                    .into_any_element(),
            );
        }
        // After the key, which nothing is drawn without.
        if let Some(model) = screen.not_compared() {
            let name = bardo.picture_model_name(model);
            said.push(say(
                Tone::Warning,
                bardo.text_with(Text::PoseNotCompared, &[("model", &name)]),
            ));
        }
        if let Some(retired) = &screen.retired {
            let name = bardo.picture_model_name(retired);
            said.push(say(
                Tone::Warning,
                bardo.text_with(Text::PoseRetired, &[("model", &name)]),
            ));
        } else if let Some(chosen) = &screen.chosen_model {
            let chosen = bardo.picture_model_name(chosen);
            said.push(say(
                Tone::Info,
                bardo.text_with(
                    Text::PoseOtherModel,
                    &[("chosen", &chosen), ("model", &model)],
                ),
            ));
        }
        if screen.older_description {
            said.push(say(
                Tone::Warning,
                bardo.text(Text::PoseOlderDescription).into_owned(),
            ));
        }
        if screen.photographic && !screen.has_first() {
            said.push(say(
                Tone::Info,
                bardo.text(Text::PosePhotographic).into_owned(),
            ));
        }
        if self.unsaved {
            said.push(say(
                Tone::Info,
                bardo.text(Text::PoseSaveFirst).into_owned(),
            ));
        }
        said
    }

    /// The drawing under way, or how the last one stopped.
    fn render_work(&self, screen: &PoseScreen, cx: &mut Context<Self>) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        if let Some(work) = &screen.work {
            let line: SharedString = if work.stopping {
                tr(bardo, Text::PoseStopping)
            } else if !work.here {
                tr(bardo, Text::PoseWorkingElsewhere)
            } else {
                let done = work.total - work.left.len().min(work.total);
                bardo
                    .text_with(
                        Text::PoseWorking,
                        &[
                            ("done", &done.to_string()),
                            ("total", &work.total.to_string()),
                        ],
                    )
                    .into()
            };
            let cancel = kit::button(
                "pose-cancel-work",
                tr(bardo, Text::CancelJob),
                kit::Rank::Quiet,
            )
            .disabled(work.stopping)
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.cancel_work(cx)));
            return Some(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .items_center()
                    .child(Spinner::new().small())
                    .child(Self::muted(line, cx).min_w_0())
                    .child(cancel)
                    .into_any_element(),
            );
        }
        let job = screen.stopped.as_ref()?;
        let why = (job.state() == JobState::Failed)
            .then(|| job.failure())
            .flatten()
            .map(|failure| {
                kit::failure(
                    "pose-failure",
                    tr(bardo, Text::JobFailureKindName(failure.kind)),
                    tr(bardo, Text::Details),
                    failure.detail.clone(),
                )
            });
        Some(
            v_flex()
                .gap_1()
                .child(kit::notice(Tone::Warning, tr(bardo, Text::PoseStopped), cx))
                .children(why)
                .into_any_element(),
        )
    }

    /// The state a pose or a mouth is in, as its chip says it.
    fn state_of(screen: &PoseScreen, slot: PoseSlot, place: &PosePlace) -> (Tone, Text) {
        let drawing = screen
            .work
            .as_ref()
            .is_some_and(|work| work.here && !work.stopping && work.left.contains(&slot));
        if drawing {
            return (Tone::Info, Text::PoseDrawing);
        }
        if place.waiting.is_some() {
            return (Tone::Warning, Text::PoseWaiting);
        }
        match place.missing.as_ref().map(|view| &view.picture.state) {
            Some(PoseState::Refused(_)) => (Tone::Danger, Text::PoseRefused),
            Some(_) => (Tone::Danger, Text::PoseLost),
            None if place.kept.is_some() => (Tone::Success, Text::PoseInUse),
            None => (Tone::Neutral, Text::PoseNotDrawn),
        }
    }

    /// What a tile of the strip says: its pose's state, or that one of its
    /// mouths waits when the pose itself is settled.
    fn tile_state(screen: &PoseScreen, card: &PoseCard) -> (Tone, Text) {
        let own = Self::state_of(screen, PoseSlot::pose(card.key), &card.place);
        if own.1 != Text::PoseInUse {
            return own;
        }
        card.mouths
            .iter()
            .map(|(mouth, place)| Self::state_of(screen, PoseSlot::mouth(card.key, *mouth), place))
            .find(|state| state.1 != Text::PoseInUse)
            .unwrap_or(own)
    }

    fn render_strip(
        &self,
        screen: &PoseScreen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let panel = cx.entity().downgrade();
        let t = crate::appearance::look(cx).tokens;
        let count = screen.poses.len();
        let tiles: Vec<AnyElement> = screen
            .poses
            .iter()
            .enumerate()
            .map(|(ix, card)| {
                let bardo = self.bardo.read(cx);
                let key = card.key;
                let chosen = key == self.picked;
                let name = self.slot_name(screen, PoseSlot::pose(key), bardo);
                let (tone, state) = Self::tile_state(screen, card);
                let view = card.place.kept.as_ref().or(card.place.waiting.as_ref());
                let picture = view.map(|view| self.still((view.picture.id, TILE_PIXELS), cx));
                // As wide as its state, where a font makes that wider.
                let content = v_flex()
                    .gap_1()
                    .child(
                        div()
                            .w(kit::fixed(TILE * 0.75))
                            .h(kit::fixed(TILE))
                            .rounded(t.radius)
                            .overflow_hidden()
                            .border_2()
                            .border_color(if chosen {
                                cx.theme().primary
                            } else {
                                cx.theme().border
                            })
                            .bg(cx.theme().muted)
                            .flex()
                            .items_center()
                            .justify_center()
                            .children(picture),
                    )
                    .child(
                        div()
                            .w(kit::fixed(TILE * 0.75))
                            .text_caption()
                            .truncate()
                            .when(chosen, |name| name.font_semibold())
                            .child(name.clone()),
                    )
                    .child(h_flex().child(kit::chip(tone, tr(bardo, state), cx)));
                let label: SharedString = format!("{name}: {}", bardo.text(state)).into();
                let panel = panel.clone();
                let tile = kit::choice(
                    ("pose-tile", ix),
                    label,
                    chosen,
                    content,
                    move |_, cx| {
                        let _ = panel.update(cx, |this, cx| this.pick(key, cx));
                    },
                    window,
                    cx,
                )
                .rounded(t.radius);
                kit::in_group(tile, ix, count).into_any_element()
            })
            .collect();
        h_flex()
            .flex_wrap()
            .items_start()
            .gap_3()
            .children(tiles)
            .into_any_element()
    }

    /// The box a picture of the picked pose shows in.
    fn shown_box(picture: AnyElement, waits: bool, cx: &App) -> Div {
        div()
            .w(kit::fixed(SHOWN * 0.75))
            .max_w_full()
            .h(kit::fixed(SHOWN))
            .rounded_md()
            .overflow_hidden()
            .border_1()
            .border_color(if waits {
                cx.theme().warning
            } else {
                cx.theme().border
            })
            .bg(cx.theme().muted)
            .flex()
            .items_center()
            .justify_center()
            .child(picture)
    }

    fn marks(view: &PoseView, bardo: &Bardo, cx: &App) -> Vec<AnyElement> {
        view.marks
            .iter()
            .map(|mark| kit::chip(Tone::Warning, tr(bardo, mark.text()), cx).into_any_element())
            .collect()
    }

    /// The pose in use, still or speaking.
    fn render_in_use(
        &self,
        screen: &PoseScreen,
        card: &PoseCard,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let kept = card.place.kept.as_ref()?;
        let shape = match &self.speaking {
            Some((step, _)) => TALK[*step],
            None => self.mouth,
        };
        let picture = match &self.faces {
            Some(faces) => img(faces.shown(shape))
                .size_full()
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
            None if self.faces_failed => self.unreadable(cx),
            None => Spinner::new().into_any_element(),
        };
        let actions = self.render_kept_actions(screen, card, cx);
        let bardo = self.bardo.read(cx);
        Some(
            v_flex()
                .min_w_0()
                .gap_2()
                .child(Self::shown_box(picture, false, cx))
                .child(
                    h_flex()
                        .flex_wrap()
                        .gap_1()
                        .child(kit::chip(Tone::Success, tr(bardo, Text::PoseInUse), cx))
                        .children(Self::marks(kept, bardo, cx)),
                )
                .children(actions)
                .into_any_element(),
        )
    }

    /// The shapes the mouth of the pose in use takes, one at a time, and
    /// *See it speak*; nothing for a pose with no mouths.
    fn render_speaking(&self, card: &PoseCard, cx: &mut Context<Self>) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let mouths: Vec<Mouth> = self
            .faces
            .iter()
            .flat_map(|faces| &faces.mouths)
            .map(|(mouth, _)| *mouth)
            .collect();
        (!mouths.is_empty()).then(|| {
            let shapes: Vec<Option<Mouth>> = std::iter::once(None)
                .chain(mouths.into_iter().map(Some))
                .collect();
            let names: Vec<SharedString> = shapes
                .iter()
                .map(|shape| {
                    tr(
                        bardo,
                        shape.map_or(Text::PoseMouthClosed, Text::PoseMouthName),
                    )
                })
                .collect();
            let shown = nearest_mouth(self.mouth, |mouth| shapes.contains(&Some(mouth)));
            let selected = shapes
                .iter()
                .position(|shape| *shape == shown)
                .filter(|_| self.speaking.is_none());
            let still = kit::segmented(
                "pose-mouth",
                names,
                selected,
                cx.listener(move |this, ix: &usize, _, cx| {
                    this.speaking = None;
                    this.mouth = shapes.get(*ix).copied().flatten();
                    cx.notify();
                }),
                cx,
            );
            let speaking = self.speaking.is_some();
            let play = kit::button(
                "pose-speak",
                tr(
                    bardo,
                    if speaking {
                        Text::PoseSpeakStop
                    } else {
                        Text::PoseSpeak
                    },
                ),
                kit::Rank::Secondary,
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.speak(!speaking, cx)));
            let which = card.compares_mouths().then(|| {
                kit::segmented(
                    "pose-which-mouths",
                    [Text::PoseShowNew, Text::PoseShowOld].map(|text| tr(bardo, text)),
                    Some(usize::from(self.old_mouths)),
                    cx.listener(|this, ix: &usize, _, cx| {
                        this.old_mouths = *ix == 1;
                        this.make_faces(cx);
                        cx.notify();
                    }),
                    cx,
                )
            });
            v_flex()
                .gap_2()
                .children(which)
                .child(kit::buttons().child(still).child(play))
                .into_any_element()
        })
    }

    /// *Draw again…* and *Remove…* of the pose in use.
    fn render_kept_actions(
        &self,
        screen: &PoseScreen,
        card: &PoseCard,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if screen.linked {
            return None;
        }
        let slot = PoseSlot::pose(card.key);
        let is_first = slot == PoseSlot::FIRST;
        let again = (card.place.waiting.is_none() && (is_first || screen.grows()))
            .then(|| self.ask_again("pose-again", slot, screen, cx));
        let remove = (!is_first).then(|| self.ask_button(Ask::RemovePose, screen, cx));
        Some(
            kit::buttons()
                .children(again)
                .children(remove)
                .into_any_element(),
        )
    }

    fn ask_again(
        &self,
        id: &'static str,
        slot: PoseSlot,
        screen: &PoseScreen,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let ix = slot.mouth.map_or(0, |mouth| mouth as usize + 1);
        kit::button(
            (id, ix),
            tr(bardo, Text::PoseDrawAgainAsk),
            kit::Rank::Secondary,
        )
        .disabled(self.holds(screen) || self.ask.is_some())
        .on_click(
            cx.listener(move |this, _: &ClickEvent, _, cx| this.open_ask(Ask::Again(slot), cx)),
        )
        .into_any_element()
    }

    fn ask_button(&self, ask: Ask, screen: &PoseScreen, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let id: SharedString = match ask {
            Ask::RemoveMouth(id, _) => format!("pose-remove-{id}").into(),
            _ => "pose-remove".into(),
        };
        kit::button(id, tr(bardo, Text::PoseRemoveAsk), kit::Rank::Quiet)
            .disabled(screen.work.is_some() || self.ask.is_some())
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.open_ask(ask, cx)))
            .into_any_element()
    }

    /// The pose's new picture beside the one in use, or alone.
    fn render_waiting(
        &self,
        screen: &PoseScreen,
        card: &PoseCard,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let view = card.place.waiting.as_ref()?;
        let id = view.picture.id;
        let picture = self.still((id, FACE_PIXELS), cx);
        let replaces = card.place.kept.is_some();
        let asks = replaces && !card.mouths_at_stake().is_empty();
        let slot = PoseSlot::pose(card.key);
        let is_first = slot == PoseSlot::FIRST;
        let again = (is_first || screen.grows())
            .then(|| self.ask_again("pose-again-new", slot, screen, cx));
        let bardo = self.bardo.read(cx);
        let actions = (!screen.linked).then(|| {
            let keep = kit::button(
                "pose-keep",
                tr(
                    bardo,
                    if replaces {
                        Text::PoseKeepNew
                    } else {
                        Text::PoseKeep
                    },
                ),
                kit::lead_if(self.leads(slot), kit::Lead::Decision),
            )
            .when(self.to_keep() == Some(slot), |keep| {
                keep.taking_focus(&self.keep_focus)
            })
            .disabled(self.ask.is_some())
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                // What waits next may take its place under the pointer.
                if event.click_count() > 1 {
                    return;
                }
                if asks {
                    this.open_ask(Ask::Keep(id), cx);
                } else {
                    this.keep(&[id], Place::Picked(slot), window, cx);
                }
            }));
            let discard = kit::button(
                "pose-discard",
                tr(bardo, Text::PoseDiscard),
                kit::Rank::Quiet,
            )
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                if event.click_count() < 2 {
                    this.discard(id, slot, Text::PoseDiscarded, window, cx)
                }
            }));
            let row = kit::buttons().child(keep).child(discard).children(again);
            self.keep_row(slot, row)
        });
        let bardo = self.bardo.read(cx);
        // What keeping a first pose settles, beside the button that does.
        let with = screen.waiting_with.as_ref().filter(|_| is_first);
        let with = with.map(|with| self.drawn_with(with, cx));
        let settles = (screen.waiting_with_another())
            .filter(|_| is_first && !screen.linked)
            .zip(screen.model.as_ref())
            .map(|(with, picked)| {
                let text = bardo.text_with(
                    Text::PoseKeepSettles,
                    &[
                        ("drawn", &bardo.picture_model_name(&with.model)),
                        ("model", &bardo.picture_model_name(picked)),
                    ],
                );
                kit::notice(Tone::Warning, text, cx)
            });
        Some(
            v_flex()
                .min_w_0()
                .gap_2()
                .child(Self::shown_box(picture, true, cx))
                .child(
                    h_flex()
                        .flex_wrap()
                        .gap_1()
                        .child(kit::chip(Tone::Warning, tr(bardo, Text::PoseWaiting), cx))
                        .children(Self::marks(view, bardo, cx)),
                )
                .children(with)
                .children(settles)
                .children(actions)
                .children(self.scenes_line(self.scenes_again(id), false, cx))
                .into_any_element(),
        )
    }

    /// A picture that was refused, or whose answer was lost: why, and
    /// *Try again* with its price.
    fn render_missing(
        &self,
        screen: &PoseScreen,
        slot: PoseSlot,
        view: &PoseView,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = view.picture.id;
        let ix = slot.mouth.map_or(0, |mouth| mouth as usize + 1);
        let bardo = self.bardo.read(cx);
        let (note, label, detail) = match &view.picture.state {
            PoseState::Refused(why) => (Text::PoseRefusedNote, Text::PoseTryAgain, why),
            PoseState::Lost(why) => (Text::PoseLostNote, Text::PoseDrawAgain, why),
            PoseState::Waiting(_) | PoseState::Kept(_) => return div().into_any_element(),
        };
        let said = kit::said(Tone::Danger, note, bardo, cx);
        let details = (!detail.is_empty()).then(|| {
            h_flex().child(kit::details(
                ("pose-why", ix),
                tr(bardo, Text::Details),
                vec![detail.clone().into()],
            ))
        });
        if screen.linked {
            return said.into_any_element();
        }
        let dismiss = kit::button(
            ("pose-dismiss", ix),
            tr(bardo, Text::PoseDiscard),
            kit::Rank::Quiet,
        )
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            this.discard(id, slot, Text::PoseDiscarded, window, cx)
        }))
        .into_any_element();
        let held = self.holds(screen) || self.ask.is_some();
        let retry = self.paid(
            ("pose-retry", ix),
            label,
            self.prices.one.get(&slot),
            Draw {
                place: Place::Retry(slot),
                slots: vec![slot],
                again: true,
            },
            held,
            vec![dismiss],
            cx,
        );
        v_flex()
            .min_w_0()
            .gap_1()
            .child(said)
            .children(details)
            .child(retry)
            .into_any_element()
    }

    /// One of the pose's mouths: its state, its marks and what can be
    /// done with it. Its picture is the pose's own box above.
    fn render_mouth(
        &self,
        screen: &PoseScreen,
        card: &PoseCard,
        slot: PoseSlot,
        place: &PosePlace,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let (tone, state) = Self::state_of(screen, slot, place);
        let shown = place.waiting.as_ref().or(place.kept.as_ref());
        let unchanged = shown.is_some_and(PoseView::is_unchanged);
        let (tone, state) = match unchanged && place.waiting.is_some() {
            true => (Tone::Neutral, Text::PoseMouthSame),
            false => (tone, state),
        };
        let ix = slot.mouth.map_or(0, |mouth| mouth as usize + 1);
        let name = self.slot_name(screen, slot, bardo);
        // Its name shows it on the pose, when there is something to show.
        let name = match shown.is_some() && !unchanged {
            true => kit::link(("pose-see-mouth", ix), name)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.speaking = None;
                    this.mouth = slot.mouth;
                    cx.notify();
                }))
                .into_any_element(),
            false => div()
                .text_body()
                .font_semibold()
                .child(name)
                .into_any_element(),
        };
        let heading = h_flex()
            .flex_wrap()
            .gap_1()
            .items_center()
            .child(name)
            .child(kit::chip(tone, tr(bardo, state), cx))
            .children(
                shown
                    .filter(|_| !unchanged)
                    .map(|view| Self::marks(view, bardo, cx))
                    .unwrap_or_default(),
            );
        let note = unchanged
            .then(|| Self::muted(tr(bardo, Text::PoseMouthUnchanged), cx).into_any_element());
        let mut actions: Vec<AnyElement> = Vec::new();
        if !screen.linked {
            if let Some(view) = &place.waiting {
                let id = view.picture.id;
                if !unchanged {
                    actions.push(
                        kit::button(
                            ("pose-keep-mouth", ix),
                            tr(bardo, Text::PoseKeep),
                            kit::lead_if(self.leads(slot), kit::Lead::Decision),
                        )
                        .when(self.to_keep() == Some(slot), |keep| {
                            keep.taking_focus(&self.keep_focus)
                        })
                        .disabled(self.ask.is_some())
                        .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                            if event.click_count() < 2 {
                                this.keep(&[id], Place::Picked(slot), window, cx)
                            }
                        }))
                        .into_any_element(),
                    );
                }
                actions.push(
                    kit::button(
                        ("pose-discard-mouth", ix),
                        tr(bardo, Text::PoseDiscard),
                        kit::Rank::Quiet,
                    )
                    .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                        if event.click_count() < 2 {
                            this.discard(id, slot, Text::PoseDiscarded, window, cx)
                        }
                    }))
                    .into_any_element(),
                );
            }
            if shown.is_some() && screen.grows() {
                actions.push(self.ask_again("pose-mouth-again", slot, screen, cx));
            }
            if let Some(kept) = place.kept.as_ref().filter(|_| place.waiting.is_none()) {
                actions.push(self.ask_button(Ask::RemoveMouth(kept.picture.id, slot), screen, cx));
            }
        }
        let missing = place
            .missing
            .as_ref()
            .map(|view| self.render_missing(screen, slot, view, cx));
        let ask = self.render_ask(screen, card, slot.mouth, cx);
        let answer = self.render_answer(Some(Place::Picked(slot)), screen, cx);
        let again = (place.waiting.as_ref())
            .filter(|_| !unchanged && !screen.linked)
            .and_then(|view| self.scenes_line(self.scenes_again(view.picture.id), false, cx));
        v_flex()
            .gap_1()
            .child(heading)
            .children(note)
            .when(!actions.is_empty(), |row| {
                row.child(self.keep_row(slot, kit::buttons().children(actions)))
            })
            .children(again)
            .children(missing)
            .children(ask)
            .children(answer)
            .into_any_element()
    }

    /// The question open on the picked pose, or on its `mouth`.
    fn render_ask(
        &self,
        screen: &PoseScreen,
        card: &PoseCard,
        mouth: Option<Mouth>,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let ask = self.ask.filter(|ask| ask.mouth() == mouth)?;
        let pose = PoseSlot::pose(card.key);
        let cancel = {
            let bardo = self.bardo.read(cx);
            kit::button(
                "pose-ask-cancel",
                tr(bardo, Text::PoseCancel),
                kit::Rank::Quiet,
            )
            .taking_focus(&self.ask_focus)
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.cancel_ask(window, cx)))
            .into_any_element()
        };
        let mouths_go = !card.mouths_at_stake().is_empty() && card.place.kept.is_some();
        let line = |text: Text, this: &Self, cx: &App| {
            div()
                .text_body()
                .child(tr(this.bardo.read(cx), text))
                .into_any_element()
        };
        let stake = |this: &Self, cx: &App| {
            let price = this.prices.at_stake.as_ref()?;
            review_cost(this.bardo.read(cx), price, Text::EstimateCost, cx)
        };
        let body: Vec<AnyElement> = match ask {
            Ask::Again(slot) => {
                let place = card
                    .mouths
                    .iter()
                    .find(|(mouth, _)| slot.mouth == Some(*mouth))
                    .map_or(&card.place, |(_, place)| place);
                let beside = place.kept.is_some() && place.waiting.is_none();
                let title: SharedString = format!(
                    "{}: {}",
                    self.slot_name(screen, slot, self.bardo.read(cx)),
                    self.bardo.read(cx).text(Text::PoseDrawAgain)
                )
                .into();
                let mut body = vec![
                    div()
                        .text_heading()
                        .font_semibold()
                        .child(title)
                        .into_any_element(),
                    line(
                        if beside {
                            Text::PoseAgainBeside
                        } else {
                            Text::PoseAgainInPlace
                        },
                        self,
                        cx,
                    ),
                ];
                if slot == PoseSlot::FIRST && screen.poses.len() > 1 {
                    body.push(line(Text::PoseAgainFirst, self, cx));
                }
                if slot.mouth.is_none() && mouths_go {
                    body.push(line(Text::PoseAgainMouths, self, cx));
                    body.extend(stake(self, cx));
                }
                body.push(
                    self.paid(
                        "pose-again-confirm",
                        Text::PoseDrawAgain,
                        self.prices.one.get(&slot),
                        Draw {
                            place: Place::Picked(slot),
                            slots: vec![slot],
                            again: true,
                        },
                        self.holds(screen),
                        vec![cancel],
                        cx,
                    )
                    .into_any_element(),
                );
                body
            }
            Ask::Keep(id) => {
                let mut body = vec![line(Text::PoseKeepAsk, self, cx)];
                if screen.grows() && screen.work.is_none() {
                    body.push(line(Text::PoseKeepAskCost, self, cx));
                    body.extend(stake(self, cx));
                }
                let bardo = self.bardo.read(cx);
                body.push(
                    kit::buttons()
                        .child(
                            kit::button(
                                "pose-keep-confirm",
                                tr(bardo, Text::PoseKeepNew),
                                kit::Lead::Decision,
                            )
                            .on_click(cx.listener(
                                move |this, event: &ClickEvent, window, cx| {
                                    if event.click_count() < 2 {
                                        this.keep(&[id], Place::Picked(pose), window, cx)
                                    }
                                },
                            )),
                        )
                        .child(cancel)
                        .into_any_element(),
                );
                body
            }
            Ask::RemovePose | Ask::RemoveMouth(..) => {
                let text = match ask {
                    Ask::RemovePose => Text::PoseRemovePoseAsk,
                    _ => Text::PoseRemoveMouthAsk,
                };
                let question = line(text, self, cx);
                let bardo = self.bardo.read(cx);
                let remove = kit::button(
                    "pose-remove-confirm",
                    tr(bardo, Text::PoseRemoveConfirm),
                    kit::Rank::Danger,
                )
                .on_click(cx.listener(
                    move |this, event: &ClickEvent, window, cx| match ask {
                        _ if event.click_count() > 1 => {}
                        Ask::RemoveMouth(id, mouth) => {
                            this.discard(id, mouth, Text::PoseRemoved, window, cx)
                        }
                        _ => this.remove_pose(window, cx),
                    },
                ));
                vec![
                    question,
                    kit::buttons()
                        .child(remove)
                        .child(cancel)
                        .into_any_element(),
                ]
            }
        };
        let question = kit::card(cx)
            .p_3()
            .gap_2()
            .border_color(cx.theme().warning)
            .children(body);
        Some(self.opened(question))
    }

    /// The picked pose, whole.
    fn render_picked(&self, screen: &PoseScreen, cx: &mut Context<Self>) -> Option<AnyElement> {
        let card = screen.card(self.picked)?;
        let slot = PoseSlot::pose(card.key);
        let in_use = self.render_in_use(screen, card, cx);
        let waiting = self.render_waiting(screen, card, cx);
        let missing = card
            .place
            .missing
            .as_ref()
            .map(|view| self.render_missing(screen, slot, view, cx));
        // A pose of the user's that was only described can go too.
        let described = (card.own.is_some() && card.place.kept.is_none() && !screen.linked)
            .then(|| kit::buttons().child(self.ask_button(Ask::RemovePose, screen, cx)));
        let speaking = self.render_speaking(card, cx);
        let mouths: Vec<AnyElement> = card
            .mouths
            .iter()
            .map(|(mouth, place)| {
                self.render_mouth(screen, card, PoseSlot::mouth(card.key, *mouth), place, cx)
            })
            .collect();
        let ask = self.render_ask(screen, card, None, cx);
        let answer = self.render_answer(Some(Place::Picked(slot)), screen, cx);
        // Beside a new picture there is no room for them: they go below
        // what is asked of the two.
        let below = in_use.is_some() && waiting.is_some();
        let has_pictures = in_use.is_some() || waiting.is_some();
        let has_mouths = !mouths.is_empty();
        let mouths = has_mouths.then(|| {
            v_flex()
                .flex_grow(1.)
                .flex_shrink(1.)
                .flex_basis(kit::scaled(240.))
                .min_w_0()
                .max_w_full()
                .gap_4()
                .children(speaking)
                .children(mouths)
        });
        let (beside, below) = match below {
            true => (None, mouths),
            false => (mouths, None),
        };
        // The question of a retry shows under its own button.
        let bardo = self.bardo.read(cx);
        let name = self.slot_name(screen, slot, bardo);
        let gesture = card
            .own
            .as_ref()
            .map(|own| Self::muted(SharedString::from(own.gesture().to_owned()), cx));
        Some(
            kit::well(cx)
                .py_3()
                .relative()
                .when(self.notice.is_none(), |pose| {
                    pose.track_focus(&self.stay_focus)
                })
                .debug_selector(|| "pose-picked".to_owned())
                .child(kit::reveal_from(&self.show_keep))
                .child(
                    v_flex()
                        .gap_4()
                        .child(
                            v_flex()
                                .gap_1()
                                .child(div().text_body().font_semibold().child(name))
                                .children(gesture),
                        )
                        .when(has_pictures || beside.is_some(), |col| {
                            col.child(
                                h_flex()
                                    .flex_wrap()
                                    .items_start()
                                    .gap_4()
                                    .children(in_use)
                                    .children(waiting)
                                    .children(beside),
                            )
                        })
                        .children(missing)
                        .children(described)
                        .children(ask)
                        .children(answer)
                        .children(below.map(IntoElement::into_any_element)),
                )
                .into_any_element(),
        )
    }

    /// The boxes of a step, each a picture to draw or leave out.
    fn render_ticks(
        &self,
        id: &'static str,
        offered: &[PoseSlot],
        screen: &PoseScreen,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let held = self.holds(screen);
        offered
            .iter()
            .enumerate()
            .map(|(ix, slot)| {
                let slot = *slot;
                let ticked = self.is_ticked(slot);
                let bardo = self.bardo.read(cx);
                let name = self.slot_name(screen, slot, bardo);
                kit::checkbox((id, ix), name, ticked)
                    .disabled(held)
                    .on_click(cx.listener(move |this, on: &bool, _, cx| {
                        this.ticks.insert(slot, *on);
                        this.over = None;
                        this.price(cx);
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect()
    }

    fn step_heading(title: Text, note: Text, bardo: &Bardo, cx: &App) -> Div {
        v_flex()
            .gap_1()
            .child(div().text_body().font_semibold().child(tr(bardo, title)))
            .child(Self::muted(tr(bardo, note), cx))
    }

    /// A step's button with its price, or why it has none.
    fn render_step(
        &self,
        id: &'static str,
        label: Text,
        price: Option<&SpendEstimate>,
        draw: Draw,
        screen: &PoseScreen,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let held = self.holds(screen) || self.ask.is_some();
        // Asked for only while a box can be ticked.
        let nothing = (draw.slots.is_empty() && !held)
            .then(|| Self::muted(tr(self.bardo.read(cx), Text::PoseNothingTicked), cx));
        let answer = self.render_answer(Some(draw.place), screen, cx);
        self.paid(id, label, price, draw, held, Vec::new(), cx)
            .children(nothing)
            .children(answer)
            .into_any_element()
    }

    /// *Drawn with* and the model of a first pose, marked while nobody has
    /// compared it.
    fn drawn_with(&self, with: &PoseDrawnWith, cx: &App) -> impl IntoElement + use<> {
        let bardo = self.bardo.read(cx);
        let mut name = bardo.picture_model_name(&with.model);
        if with.not_compared {
            name = bardo.text_with(Text::PoseModelNotCompared, &[("model", &name)]);
        }
        let text = bardo.text_with(Text::PoseDrawnWith, &[("model", &name)]);
        Self::muted(SharedString::from(text), cx)
    }

    /// The models the first pose can be drawn with; nothing once a kept pose
    /// settled it.
    fn render_models(&self, screen: &PoseScreen, cx: &mut Context<Self>) -> Option<AnyElement> {
        if screen.models.is_empty() {
            return None;
        }
        let held = screen.work.is_some() || self.over.is_some();
        let bardo = self.bardo.read(cx);
        let segments = screen.models.iter().map(|model| {
            let name = model.name.to_string();
            let label = match model.figures {
                Some(Figures::NotCompared) => {
                    bardo.text_with(Text::PoseModelNotCompared, &[("model", &name)])
                }
                _ => name,
            };
            kit::Segment::from(label).disabled(held)
        });
        let in_force =
            (screen.models.iter()).position(|model| screen.model.as_ref() == Some(&model.id));
        let ids: Vec<ImageModelRef> = screen.models.iter().map(|m| m.id.clone()).collect();
        let choices = kit::choices_in_columns(
            "pose-model",
            segments,
            in_force,
            1,
            cx.listener(move |this, picked: &usize, _, cx| {
                this.model = ids.get(*picked).cloned();
                this.notice = None;
                this.load(cx);
                cx.notify();
            }),
            cx,
        );
        let hint = Self::muted(tr(bardo, Text::PoseModelHint), cx);
        let field = kit::field(
            tr(bardo, Text::PoseModel),
            None,
            choices.into_any_element(),
            Some(hint.into_any_element()),
        );
        Some(field.into_any_element())
    }

    fn render_first_step(&self, screen: &PoseScreen, cx: &mut Context<Self>) -> AnyElement {
        let draw = Draw {
            place: Place::First,
            slots: vec![PoseSlot::FIRST],
            again: false,
        };
        let button = self.render_step(
            "pose-draw-first",
            Text::PoseFirstDraw,
            self.prices.first.as_ref(),
            draw,
            screen,
            cx,
        );
        let bardo = self.bardo.read(cx);
        v_flex()
            .gap_2()
            .child(Self::step_heading(
                Text::PoseFirstTitle,
                Text::PoseFirstNote,
                bardo,
                cx,
            ))
            .child(button)
            .into_any_element()
    }

    fn render_poses_step(&self, screen: &PoseScreen, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !screen.grows() {
            return None;
        }
        let offered = screen.offered_poses();
        let ticks = self.render_ticks("pose-tick", &offered, screen, cx);
        let step = (!offered.is_empty() || self.answers_at(Place::Poses, screen)).then(|| {
            self.render_step(
                "pose-draw-poses",
                Text::PosePosesDraw,
                self.prices.poses.as_ref(),
                Draw {
                    place: Place::Poses,
                    slots: self.ticked(&offered),
                    again: false,
                },
                screen,
                cx,
            )
        });
        let own = self.render_own(screen, cx);
        let bardo = self.bardo.read(cx);
        Some(
            v_flex()
                .gap_2()
                .child(Self::step_heading(
                    Text::PosePosesTitle,
                    Text::PosePosesNote,
                    bardo,
                    cx,
                ))
                .when(!ticks.is_empty(), |step| {
                    step.child(h_flex().flex_wrap().gap_x_4().gap_y_2().children(ticks))
                })
                .children(own)
                .children(step)
                .into_any_element(),
        )
    }

    /// *Describe a pose…* and its form.
    fn render_own(&self, screen: &PoseScreen, cx: &mut Context<Self>) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        if !screen.takes_own_pose() {
            return Some(
                Self::muted(
                    SharedString::from(
                        bardo.text_with(Text::PoseFull, &[("n", &MAX_POSES.to_string())]),
                    ),
                    cx,
                )
                .into_any_element(),
            );
        }
        let Some(form) = &self.own else {
            return Some(
                kit::buttons()
                    .child(kit::line_start(
                        kit::button("pose-own", tr(bardo, Text::PoseOwnAdd), kit::Rank::Quiet)
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.open_own(window, cx)
                            })),
                    ))
                    .into_any_element(),
            );
        };
        let error = form
            .error
            .clone()
            .map(|error| kit::notice(Tone::Danger, error, cx));
        Some(
            kit::well(cx)
                .py_3()
                .child(
                    v_flex()
                        .gap_3()
                        .child(kit::field(
                            tr(bardo, Text::PoseOwnName),
                            None,
                            kit::input(&form.name).into_any_element(),
                            None,
                        ))
                        .child(kit::field(
                            tr(bardo, Text::PoseOwnGesture),
                            None,
                            kit::text_area(&form.gesture).into_any_element(),
                            None,
                        ))
                        .children(error)
                        .child(
                            kit::buttons()
                                .child(
                                    kit::button(
                                        "pose-own-save",
                                        tr(bardo, Text::PoseOwnSave),
                                        kit::Rank::Secondary,
                                    )
                                    .on_click(cx.listener(
                                        |this, _: &ClickEvent, window, cx| {
                                            this.save_own(window, cx)
                                        },
                                    )),
                                )
                                .child(
                                    kit::button(
                                        "pose-own-cancel",
                                        tr(bardo, Text::PoseOwnCancel),
                                        kit::Rank::Quiet,
                                    )
                                    .on_click(cx.listener(
                                        |this, _: &ClickEvent, _, cx| {
                                            this.own = None;
                                            cx.notify();
                                        },
                                    )),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }

    fn render_mouths_step(
        &self,
        screen: &PoseScreen,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let offered = screen.offered_mouths();
        if offered.is_empty() && !self.answers_at(Place::Mouths, screen) {
            return None;
        }
        let ticks = self.render_ticks("pose-mouth-tick", &offered, screen, cx);
        // One line for each pose, its mouths beside its name.
        let mut rows: Vec<(PoseKey, Vec<AnyElement>)> = Vec::new();
        for (slot, tick) in offered.iter().zip(ticks) {
            match rows.last_mut() {
                Some((pose, ticks)) if *pose == slot.pose => ticks.push(tick),
                _ => rows.push((slot.pose, vec![tick])),
            }
        }
        let slots = self.ticked(&offered);
        let turned = slots.iter().any(|slot| slot.pose.turns_away());
        let step = self.render_step(
            "pose-draw-mouths",
            Text::PoseMouthsDraw,
            self.prices.mouths.as_ref(),
            Draw {
                place: Place::Mouths,
                slots,
                again: false,
            },
            screen,
            cx,
        );
        let bardo = self.bardo.read(cx);
        let rows = rows.into_iter().map(|(pose, ticks)| {
            v_flex()
                .gap_1()
                .child(Self::muted(
                    self.slot_name(screen, PoseSlot::pose(pose), bardo),
                    cx,
                ))
                .child(h_flex().flex_wrap().gap_x_4().gap_y_2().children(ticks))
        });
        Some(
            v_flex()
                .gap_2()
                .child(Self::step_heading(
                    Text::PoseMouthsTitle,
                    Text::PoseMouthsNote,
                    bardo,
                    cx,
                ))
                .children(rows)
                .children(
                    turned.then(|| kit::notice(Tone::Info, tr(bardo, Text::PoseMouthsAway), cx)),
                )
                .child(step)
                .into_any_element(),
        )
    }

    /// The poses of an older first pose, drawn again in one click.
    fn render_outdated(&self, screen: &PoseScreen, cx: &mut Context<Self>) -> Option<AnyElement> {
        let slots = screen.outdated_poses();
        let bardo = self.bardo.read(cx);
        let names: Vec<SharedString> = slots
            .iter()
            .map(|slot| self.slot_name(screen, *slot, bardo))
            .collect();
        let names = names.join(", ");
        if slots.is_empty() && !self.answers_at(Place::Outdated, screen) {
            return None;
        }
        let step = self.render_step(
            "pose-draw-outdated",
            Text::PoseOutdatedDraw,
            self.prices.outdated.as_ref(),
            Draw {
                place: Place::Outdated,
                slots,
                again: true,
            },
            screen,
            cx,
        );
        let bardo = self.bardo.read(cx);
        Some(
            v_flex()
                .gap_2()
                .children((!names.is_empty()).then(|| {
                    kit::notice(
                        Tone::Warning,
                        SharedString::from(
                            bardo.text_with(Text::PoseOutdated, &[("poses", &names)]),
                        ),
                        cx,
                    )
                }))
                .child(step)
                .into_any_element(),
        )
    }

    /// *Keep all* the waiting pictures with nothing to look at, when there
    /// are a few.
    fn render_keep_all(&self, screen: &PoseScreen, cx: &mut Context<Self>) -> Option<AnyElement> {
        let pictures = screen.plainly_kept();
        if pictures.len() < 2 {
            return None;
        }
        let bardo = self.bardo.read(cx);
        let label = bardo.text_with(Text::PoseKeepAll, &[("n", &pictures.len().to_string())]);
        Some(
            v_flex()
                .gap_1()
                .child(
                    kit::buttons().child(
                        kit::button("pose-keep-all", label, kit::Rank::Secondary)
                            .disabled(self.ask.is_some())
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                this.keep(&pictures, Place::KeepAll, window, cx)
                            })),
                    ),
                )
                .children(self.scenes_line(self.all_again, true, cx))
                .into_any_element(),
        )
    }

    fn render_remove_sheet(
        &self,
        screen: &PoseScreen,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if screen.sheet.is_none() || screen.linked {
            return None;
        }
        let answer = self.render_answer(Some(Place::Sheet), screen, cx);
        let bardo = self.bardo.read(cx);
        if !self.confirm_sheet {
            let remove = kit::buttons().child(kit::line_start(
                kit::button(
                    "pose-remove-sheet",
                    tr(bardo, Text::PoseRemoveSheet),
                    kit::Rank::Quiet,
                )
                .disabled(screen.work.is_some())
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.confirm_sheet = true;
                    this.notice = None;
                    this.show_question.set(true);
                    cx.notify();
                })),
            ));
            return Some(
                v_flex()
                    .gap_1()
                    .child(remove)
                    .children(answer)
                    .into_any_element(),
            );
        }
        let question = kit::card(cx)
            .p_3()
            .gap_2()
            .border_color(cx.theme().danger)
            .child(div().text_body().child(tr(bardo, Text::PoseRemoveSheetAsk)))
            .child(
                kit::buttons()
                    .child(
                        kit::button(
                            "pose-remove-sheet-confirm",
                            tr(bardo, Text::PoseRemoveConfirm),
                            kit::Rank::Danger,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| this.remove_sheet(window, cx),
                        )),
                    )
                    .child(
                        kit::button(
                            "pose-remove-sheet-cancel",
                            tr(bardo, Text::PoseCancel),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| {
                                this.confirm_sheet = false;
                                cx.notify();
                            },
                        )),
                    ),
            );
        Some(self.opened(question))
    }
}

impl Render for PoseSheetPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(screen) = self.screen.clone() else {
            return div().into_any_element();
        };
        let models = self.render_models(&screen, cx);
        let mut body = self.render_notices(&screen, cx);
        body.extend(self.render_answer(None, &screen, cx));
        if !screen.poses.is_empty() {
            body.push(self.render_strip(&screen, window, cx));
            body.extend(self.render_keep_all(&screen, cx));
            body.extend(self.render_answer(Some(Place::KeepAll), &screen, cx));
            body.extend(self.render_picked(&screen, cx));
        }
        if screen.is_blank() && !screen.linked {
            body.push(self.render_first_step(&screen, cx));
        }
        body.extend(self.render_outdated(&screen, cx));
        body.extend(self.render_poses_step(&screen, cx));
        body.extend(self.render_mouths_step(&screen, cx));
        body.extend(self.render_remove_sheet(&screen, cx));
        let bardo = self.bardo.read(cx);
        let drawn_with = (screen.drawn_with.as_ref()).map(|with| self.drawn_with(with, cx));
        kit::card(cx)
            .relative()
            .p_4()
            .gap_4()
            // Over the whole of it, so that it starts at the top of the pane.
            .child(kit::reveal_once(
                Rc::clone(&self.show_section),
                Some(&self.scroll),
            ))
            .child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(kit::section_heading(tr(bardo, Text::PoseTitle)))
                    .child(guide::info(
                        bardo,
                        "pose-sheet-info",
                        tr(bardo, Text::PoseHint),
                        guide::refs::WORLD_POSES,
                    )),
            )
            .child(kit::field(
                tr(bardo, Text::PoseLook),
                None,
                kit::select(&self.look)
                    .search_placeholder(tr(bardo, Text::SelectSearch))
                    .placeholder(tr(
                        bardo,
                        if self.choices.is_empty() {
                            Text::WorldPictureNoLooks
                        } else {
                            Text::PoseLook
                        },
                    ))
                    .into_any_element(),
                drawn_with.map(IntoElement::into_any_element),
            ))
            .children(models)
            .children(body)
            .into_any_element()
    }
}
