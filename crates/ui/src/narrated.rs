//! What a narrator says around a highlight (#715): the fields a batch asks
//! it with, and one end of a highlight on its stage, from having the text
//! written to hearing it in the cut. The rules live in `bardo_app`.

use bardo_app::bardo_domain::{
    Job, JobFailureKind, JobState, NarratedPart, PART_TEXT_LIMIT, PartBackdrop, PartBasis,
    PartChoice, PartKind, PartPlace, PartStanding, Persona, PersonaId, UiLanguage, VideoProjectId,
};
use bardo_app::{
    Bardo, BudgetConsent, HighlightError, PartChange, PartDraft, PartPlan, PartStep, PartView,
    PartsView, SpendEstimate, Text, making_failure,
};
use gpui_kit::component::input::{InputEvent, TextareaState};
use gpui_kit::component::searchable_list::SearchableVec;
use gpui_kit::component::select::SelectEvent;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Entity, EventEmitter, SharedString, Subscription, Window, div,
};

use crate::highlights::{Choice, Picker, how_it_goes, open_keys};
use crate::kit::{self, TextRoles as _, Tone};
use crate::shell::tr;
use crate::sound::{fill, picker};
use crate::spend::{budget_question, estimate_note};

/// How many letters of what the highlight says show under a text.
const SAID_SHOWN: usize = 160;

/// Who can read, and their name.
type Reader = (PersonaId, String);
/// `None` is whoever the video or the channel has.
type NarratorPicked = SelectEvent<SearchableVec<Choice<Option<PersonaId>>>>;

fn readers(narrators: &[Persona]) -> Vec<Reader> {
    narrators
        .iter()
        .map(|persona| (persona.id, persona.details.name().to_owned()))
        .collect()
}

/// The choices of who reads: the `usual` narrator first, where there is
/// one.
fn narrator_choices(
    usual: Option<SharedString>,
    narrators: &[Reader],
) -> Vec<Choice<Option<PersonaId>>> {
    usual
        .map(|title| Choice { value: None, title })
        .into_iter()
        .chain(narrators.iter().map(|(id, name)| Choice {
            value: Some(*id),
            title: name.clone().into(),
        }))
        .collect()
}

pub(crate) fn place_name(place: PartPlace) -> Text {
    match place {
        PartPlace::Opening => Text::PartOpening,
        PartPlace::Closing => Text::PartClosing,
    }
}

/// What the picture does while the narrator speaks.
fn backdrop_field(
    id: &'static str,
    chosen: PartBackdrop,
    bardo: &Bardo,
    on_pick: impl Fn(PartBackdrop, &mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let control = kit::segmented(
        id,
        PartBackdrop::ALL.map(|backdrop| tr(bardo, Text::PartBackdropName(backdrop))),
        PartBackdrop::ALL
            .into_iter()
            .position(|backdrop| backdrop == chosen),
        move |picked: &usize, window, cx| {
            if let Some(backdrop) = PartBackdrop::ALL.get(*picked) {
                on_pick(*backdrop, window, cx);
            }
        },
        cx,
    );
    kit::field(
        tr(bardo, Text::PartOver),
        None,
        h_flex().child(control).into_any_element(),
        None,
    )
    .into_any_element()
}

/// The user asks something else of a batch's narrator.
pub(crate) struct PartsAsked(pub(crate) PartChoice);

/// What a batch has a narrator say around every highlight.
pub(crate) struct PartOptions {
    bardo: Entity<Bardo>,
    choice: PartChoice,
    narrators: Vec<Reader>,
    /// The videos are a channel's, which may have a narrator.
    in_channel: bool,
    narrator: Picker<Option<PersonaId>>,
    shown_in: Option<UiLanguage>,
    _picked: Subscription,
}

impl EventEmitter<PartsAsked> for PartOptions {}

impl PartOptions {
    pub(crate) fn new(bardo: Entity<Bardo>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let narrator = picker(window, cx);
        let picked = cx.subscribe(
            &narrator,
            |this: &mut Self, _, event: &NarratorPicked, cx| {
                if let SelectEvent::Confirm(Some(narrator)) = event {
                    let narrator = *narrator;
                    this.ask(|choice| choice.narrator = narrator, cx);
                }
            },
        );
        Self {
            bardo,
            choice: PartChoice::default(),
            narrators: Vec::new(),
            in_channel: false,
            narrator,
            shown_in: None,
            _picked: picked,
        }
    }

    pub(crate) fn show(
        &mut self,
        choice: PartChoice,
        narrators: &[Persona],
        in_channel: bool,
        cx: &mut Context<Self>,
    ) {
        let narrators = readers(narrators);
        if (self.choice, &self.narrators, self.in_channel) == (choice, &narrators, in_channel) {
            return;
        }
        self.choice = choice;
        self.narrators = narrators;
        self.in_channel = in_channel;
        self.shown_in = None;
        cx.notify();
    }

    fn ask(&mut self, change: impl FnOnce(&mut PartChoice), cx: &mut Context<Self>) {
        change(&mut self.choice);
        self.shown_in = None;
        cx.emit(PartsAsked(self.choice));
        cx.notify();
    }

    fn relabel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        let language = bardo.ui_language();
        if self.shown_in == Some(language) {
            return;
        }
        self.shown_in = Some(language);
        let usual = (self.in_channel).then(|| tr(bardo, Text::PartNarratorChannel));
        let choices = narrator_choices(usual, &self.narrators);
        let chosen = Some(self.choice.narrator);
        fill(&self.narrator, choices, chosen.as_ref(), window, cx);
    }

    /// Whether anything is said at `place`, and what it does.
    fn kind_field(&self, place: PartPlace, cx: &Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let kinds = [None].into_iter().chain(PartKind::ALL.map(Some));
        let named = kinds.clone().map(|kind| match kind {
            None => tr(bardo, Text::PartNone),
            Some(kind) => tr(bardo, Text::PartKindName(kind)),
        });
        let chosen = self.choice.at(place);
        let id = match place {
            PartPlace::Opening => "batch-said-before",
            PartPlace::Closing => "batch-said-after",
        };
        let control = kit::segmented(
            id,
            named.collect::<Vec<_>>(),
            kinds.clone().position(|kind| kind == chosen),
            cx.listener(move |this, picked: &usize, _, cx| {
                let kind = picked.checked_sub(1).and_then(|at| PartKind::ALL.get(at));
                this.ask(|choice| choice.set(place, kind.copied()), cx);
            }),
            cx,
        );
        kit::field(
            tr(bardo, place_name(place)),
            None,
            h_flex().child(control).into_any_element(),
            None,
        )
        .into_any_element()
    }
}

impl Render for PartOptions {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.relabel(window, cx);
        let bardo = self.bardo.read(cx);
        let choice = self.choice;
        let more = choice.any().then(|| {
            let narrator = if self.narrators.is_empty() {
                kit::notice(Tone::Warning, tr(bardo, Text::SoundNarratorsNone), cx)
                    .into_any_element()
            } else {
                kit::select(&self.narrator)
                    .placeholder(tr(bardo, Text::PartNarratorPick))
                    .into_any_element()
            };
            let this = cx.entity();
            let over = backdrop_field(
                "batch-said-over",
                choice.backdrop,
                bardo,
                move |backdrop, _, cx| {
                    this.update(cx, |this, cx| {
                        this.ask(|choice| choice.backdrop = backdrop, cx);
                    })
                },
                cx,
            );
            let straight_on = kit::checkbox(
                "batch-said-straight-on",
                tr(bardo, Text::PartStraightOn),
                choice.straight_on,
            )
            .on_click(cx.listener(|this, on: &bool, _, cx| {
                let on = *on;
                this.ask(|choice| choice.straight_on = on, cx);
            }));
            let waits = if choice.straight_on {
                Text::PartStraightOnHint
            } else {
                Text::PartWaitHint
            };
            v_flex()
                .gap_3()
                .child(kit::field(
                    tr(bardo, Text::PartNarrator),
                    None,
                    narrator,
                    None,
                ))
                .child(over)
                .child(
                    v_flex()
                        .gap_1()
                        .child(straight_on)
                        .child(kit::field_note(tr(bardo, waits), cx)),
                )
        });
        v_flex()
            .gap_3()
            .child(kit::field_note(tr(bardo, Text::PartHint), cx))
            .children(PartPlace::ALL.map(|place| self.kind_field(place, cx)))
            .children(more)
    }
}

/// Something of a part changed: the video has another cut, or a job.
pub(crate) struct PartMoved;

/// One end of a highlight on its stage.
pub(crate) struct PartFields {
    bardo: Entity<Bardo>,
    place: PartPlace,
    video: Option<VideoProjectId>,
    view: Option<PartView>,
    narrators: Vec<Reader>,
    /// Who reads a part that names nobody, by name.
    usual: Option<String>,
    text: Entity<TextareaState>,
    /// The text the field was last given.
    filled: String,
    /// The field shows although nothing is written yet.
    typing: bool,
    /// What another text would be shows under the one there is.
    rewriting: bool,
    /// Whether the part goes, with what was read, is being asked.
    removing: bool,
    draft: PartDraft,
    narrator: Picker<Option<PersonaId>>,
    shown_in: Option<UiLanguage>,
    write: Option<Result<PartPlan, Text>>,
    read: Option<Result<PartPlan, Text>>,
    /// A step would pass a budget: what it costs, for the user to answer.
    ask: Option<(PartStep, SpendEstimate)>,
    problem: Option<Text>,
    /// The video waits for this text to go on.
    leads: bool,
    _changes: [Subscription; 2],
}

impl EventEmitter<PartMoved> for PartFields {}

impl PartFields {
    pub(crate) fn new(
        bardo: Entity<Bardo>,
        place: PartPlace,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let text = cx.new(|cx| TextareaState::new(window, cx).auto_grow(2, 6));
        let narrator = picker(window, cx);
        let changes = [
            cx.subscribe(&text, |this: &mut Self, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.problem = None;
                    cx.notify();
                }
            }),
            cx.subscribe(
                &narrator,
                |this: &mut Self, _, event: &NarratorPicked, cx| {
                    if let SelectEvent::Confirm(Some(narrator)) = event {
                        this.take_narrator(*narrator, cx);
                    }
                },
            ),
        ];
        Self {
            bardo,
            place,
            video: None,
            view: None,
            narrators: Vec::new(),
            usual: None,
            text,
            filled: String::new(),
            typing: false,
            rewriting: false,
            removing: false,
            draft: PartDraft::default(),
            narrator,
            shown_in: None,
            write: None,
            read: None,
            ask: None,
            problem: None,
            leads: false,
            _changes: changes,
        }
    }

    /// Shows this end of `video`, as `view` has it; what is being typed
    /// stays. `leads` while a batch waits for it.
    pub(crate) fn show(
        &mut self,
        video: VideoProjectId,
        view: &PartsView,
        leads: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let another = self.video != Some(video);
        if another {
            self.close(cx);
            self.video = Some(video);
            self.draft = PartDraft::default();
        }
        let part = view.at(self.place);
        let before = self.view.replace(part.clone());
        self.narrators = readers(&view.narrators);
        self.usual = (view.narrator.as_ref()).map(|persona| persona.details.name().to_owned());
        self.leads = leads;
        self.shown_in = None;
        let had = before.and_then(|before| before.part);
        if let Some(now) = &part.part
            && had.as_ref() != Some(now)
        {
            self.draft = PartDraft {
                kind: now.kind,
                narrator: now.narrator,
            };
        }
        let stored = part.part.as_ref().map_or("", |part| part.text.as_str());
        if another || stored != self.filled {
            self.filled = stored.to_owned();
            let text = self.filled.clone();
            self.text
                .update(cx, |input, cx| input.set_value(text, window, cx));
        }
        if !stored.is_empty() {
            self.typing = false;
        }
        self.plan(cx);
        cx.notify();
    }

    /// Keeps what is typed: the video is left, or nothing is cut any more.
    pub(crate) fn close(&mut self, cx: &mut Context<Self>) {
        if self.is_changed(cx) && !self.typed(cx).is_empty() {
            self.keep_text(cx);
        }
        self.video = None;
        self.view = None;
        self.typing = false;
        self.rewriting = false;
        self.removing = false;
        self.ask = None;
        self.problem = None;
    }

    fn part(&self) -> Option<&NarratedPart> {
        self.view.as_ref()?.part.as_ref()
    }

    /// The part, once it says something.
    fn written(&self) -> Option<&NarratedPart> {
        self.part().filter(|part| !part.text.is_empty())
    }

    fn typed(&self, cx: &App) -> String {
        self.text.read(cx).value().trim().to_owned()
    }

    fn is_changed(&self, cx: &App) -> bool {
        self.video.is_some() && self.typed(cx) != self.filled
    }

    fn plan(&mut self, cx: &App) {
        let Some(video) = self.video else {
            return;
        };
        let bardo = self.bardo.read(cx);
        let of = |step| {
            bardo
                .part_plan(video, self.place, step, self.draft)
                .map_err(|error| error.message())
        };
        self.write = Some(of(PartStep::Write));
        self.read = self.written().is_some().then(|| of(PartStep::Read));
    }

    /// Does `change` to the part and has the stage read it again.
    fn does(
        &mut self,
        change: impl FnOnce(&Bardo, VideoProjectId, PartPlace) -> Result<(), HighlightError>,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(video) = self.video else {
            return false;
        };
        let done = change(self.bardo.read(cx), video, self.place);
        self.ask = None;
        self.problem = done.as_ref().err().map(|error| {
            tracing::info!("what a narrator says did not change: {error}");
            error.message()
        });
        cx.emit(PartMoved);
        cx.notify();
        done.is_ok()
    }

    fn change(&mut self, change: PartChange, cx: &mut Context<Self>) {
        self.does(|bardo, video, at| bardo.change_part(video, at, change), cx);
    }

    fn take_narrator(&mut self, narrator: Option<PersonaId>, cx: &mut Context<Self>) {
        self.draft.narrator = narrator;
        if self.written().is_some() {
            self.change(PartChange::Narrator(narrator), cx);
        } else {
            self.plan(cx);
            cx.notify();
        }
    }

    fn keep_text(&mut self, cx: &mut Context<Self>) {
        let text = self.typed(cx);
        let narrator = self.draft.narrator;
        let new = self.written().is_none();
        self.does(
            |bardo, video, at| {
                bardo.set_part_text(video, at, &text)?;
                if new {
                    bardo.change_part(video, at, PartChange::Narrator(narrator))?;
                }
                Ok(())
            },
            cx,
        );
    }

    fn step(&mut self, step: PartStep, consent: BudgetConsent, cx: &mut Context<Self>) {
        let Some(video) = self.video else {
            return;
        };
        let bardo = self.bardo.read(cx);
        let done = match step {
            PartStep::Write => bardo.write_part(video, self.place, self.draft, consent),
            PartStep::Read => bardo.read_part(video, self.place, consent),
        };
        self.ask = None;
        self.problem = None;
        match done {
            Ok(()) => {
                self.typing = false;
                self.rewriting = false;
            }
            Err(HighlightError::OverBudget(estimate)) => self.ask = Some((step, estimate)),
            Err(error) => {
                tracing::info!("what a narrator says was not made: {error}");
                self.problem = Some(error.message());
            }
        }
        cx.emit(PartMoved);
        cx.notify();
    }

    fn relabel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        let language = bardo.ui_language();
        if self.shown_in == Some(language) {
            return;
        }
        self.shown_in = Some(language);
        let usual = (self.usual.as_ref()).map(|name| {
            bardo
                .text_with(Text::PartNarratorVideoNamed, &[("narrator", name)])
                .into()
        });
        let placeholder = tr(bardo, Text::PartPlaceholder);
        let choices = narrator_choices(usual, &self.narrators);
        let chosen = Some(self.draft.narrator);
        fill(&self.narrator, choices, chosen.as_ref(), window, cx);
        self.text.update(cx, |input, cx| {
            input.set_placeholder(placeholder, window, cx)
        });
    }

    fn narrator_field(&self, cx: &Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let control = if self.narrators.is_empty() {
            kit::notice(Tone::Warning, tr(bardo, Text::SoundNarratorsNone), cx).into_any_element()
        } else {
            kit::select(&self.narrator)
                .placeholder(tr(bardo, Text::PartNarratorPick))
                .into_any_element()
        };
        kit::field(tr(bardo, Text::PartNarrator), None, control, None).into_any_element()
    }

    fn kind_choice(&self, cx: &Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let kinds = kit::segmented(
            "part-kind",
            PartKind::ALL.map(|kind| tr(bardo, Text::PartKindName(kind))),
            PartKind::ALL
                .into_iter()
                .position(|kind| kind == self.draft.kind),
            cx.listener(|this, picked: &usize, _, cx| {
                if let Some(kind) = PartKind::ALL.get(*picked) {
                    this.draft.kind = *kind;
                    this.plan(cx);
                    cx.notify();
                }
            }),
            cx,
        );
        kit::field(
            tr(bardo, Text::PartKindLabel),
            None,
            h_flex().child(kinds).into_any_element(),
            None,
        )
        .into_any_element()
    }

    /// Whether a step that passes a budget is done anyway.
    fn budget(&self, step: PartStep, cx: &Context<Self>) -> Option<AnyElement> {
        let (_, estimate) = self.ask.as_ref().filter(|(asked, _)| *asked == step)?;
        Some(budget_question(
            "part-budget",
            self.bardo.read(cx),
            estimate,
            cx,
            cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.step(step, BudgetConsent::Confirmed, cx)
            }),
            cx.listener(|this, _: &ClickEvent, _, cx| {
                this.ask = None;
                cx.notify();
            }),
        ))
    }

    /// What a step sends and costs, over its button.
    fn paid(
        &self,
        step: PartStep,
        sends: SharedString,
        button: (Text, kit::Asked),
        beside: Vec<AnyElement>,
        cx: &Context<Self>,
    ) -> AnyElement {
        if let Some(question) = self.budget(step, cx) {
            return question;
        }
        let bardo = self.bardo.read(cx);
        let plan = match step {
            PartStep::Write => &self.write,
            PartStep::Read => &self.read,
        };
        let row = h_flex().flex_wrap().gap_2().items_center();
        let plan = match plan {
            Some(Ok(plan)) => plan,
            Some(Err(problem)) => {
                return v_flex()
                    .gap_2()
                    .child(kit::notice(Tone::Warning, tr(bardo, *problem), cx))
                    .child(row.children(beside))
                    .into_any_element();
            }
            None => return row.children(beside).into_any_element(),
        };
        let (id, keys, no_key) = match step {
            PartStep::Write => ("write-part", "open-keys-to-write", Text::PartNoWriterKey),
            PartStep::Read => ("read-part", "open-keys-to-read", Text::PartNoVoiceKey),
        };
        let missing = plan.missing_key.is_some();
        let (says, rank) = button;
        // What is to be done first leads: the key, while there is none.
        let act_rank = if missing {
            kit::Rank::Secondary.into()
        } else {
            rank
        };
        let act = kit::button(id, tr(bardo, says), act_rank)
            .disabled(missing || self.ask.is_some())
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.step(step, BudgetConsent::Ask, cx)
            }));
        v_flex()
            .gap_2()
            .child(
                v_flex()
                    .gap_1()
                    .child(kit::field_note(sends, cx))
                    .children(estimate_note(bardo, &plan.estimate, Text::EstimateCost, cx)),
            )
            .children(missing.then(|| kit::notice(Tone::Warning, tr(bardo, no_key), cx)))
            .child(
                row.children(missing.then(|| open_keys(keys, rank, bardo)))
                    .child(act)
                    .children(beside),
            )
            .into_any_element()
    }

    /// What the text would be, and having it written.
    fn writing(&self, again: bool, beside: Vec<AnyElement>, cx: &Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let _writing = self.video.map(|video| bardo.writing_for(video));
        let says = if again {
            Text::PartWriteAgain
        } else {
            Text::PartWrite
        };
        v_flex()
            .gap_3()
            .child(self.kind_choice(cx))
            .children((!again).then(|| self.narrator_field(cx)))
            .child(self.paid(
                PartStep::Write,
                tr(bardo, Text::PartWriteSends),
                (says, kit::Rank::Secondary.into()),
                beside,
                cx,
            ))
            .into_any_element()
    }

    /// The job at work: what it does, how far it is and stopping it.
    fn at_work(&self, step: PartStep, job: &Job, cx: &Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let usual = match step {
            PartStep::Write => Text::PartWriting,
            PartStep::Read => Text::PartReading,
        };
        let percent = job.progress().percent();
        let id = job.id();
        v_flex()
            .gap_1()
            .child(div().text_body().child(tr(bardo, how_it_goes(job, usual))))
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().flex_1().child(kit::progress(
                        "part-progress",
                        f32::from(percent),
                        None,
                        cx,
                    )))
                    .child(
                        kit::button("stop-part", tr(bardo, Text::ReadingStop), kit::Rank::Quiet)
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                if let Err(error) = this.bardo.read(cx).cancel_job(id) {
                                    tracing::info!("a narrator's job was not stopped: {error}");
                                }
                                cx.emit(PartMoved);
                            })),
                    ),
            )
            .into_any_element()
    }

    /// Why the last job ended with nothing.
    fn ended_badly(&self, step: PartStep, job: &Job, cx: &Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let failure = (job.state() == JobState::Failed)
            .then(|| job.failure())
            .flatten();
        let Some(failure) = failure else {
            return kit::notice(Tone::Neutral, tr(bardo, Text::PartStopped), cx).into_any_element();
        };
        let failed = match step {
            PartStep::Write => Text::PartWriteFailed,
            PartStep::Read => Text::PartReadFailed,
        };
        let says = format!(
            "{} {}",
            bardo.text(failed),
            bardo.text(making_failure(failure))
        );
        let keys = (failure.kind == JobFailureKind::MissingKey)
            .then(|| open_keys("open-keys-to-part-again", kit::Rank::Secondary, bardo));
        v_flex()
            .gap_1()
            .child(kit::notice(Tone::Danger, says, cx))
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .items_center()
                    .children(keys)
                    .child(kit::details(
                        "part-failure",
                        tr(bardo, Text::Details),
                        vec![SharedString::from(failure.detail.clone())],
                    )),
            )
            .into_any_element()
    }

    /// What the text rests on, as far as Bardo can tell.
    fn basis(&self, part: &NarratedPart, cx: &App) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let warns = |says: SharedString| kit::notice(Tone::Warning, says, cx).into_any_element();
        let notes = |says: SharedString| kit::field_note(says, cx).into_any_element();
        match &part.basis {
            PartBasis::Own => None,
            PartBasis::View => Some(notes(tr(bardo, Text::PartView))),
            PartBasis::Said(said) => {
                let all = said.join(" … ");
                let mut sentence: String = all.chars().take(SAID_SHOWN).collect();
                if sentence.len() < all.len() {
                    sentence = format!("{}…", sentence.trim_end());
                }
                let says = bardo.text_with(Text::PartSaid, &[("sentence", &sentence)]);
                Some(notes(says.into()))
            }
            PartBasis::Unfounded(words) if words.is_empty() => {
                Some(warns(tr(bardo, Text::PartUnsourced)))
            }
            PartBasis::Unfounded(words) => {
                let says = bardo.text_with(Text::PartUnfounded, &[("words", &words.join(", "))]);
                Some(warns(says.into()))
            }
        }
    }

    /// The field, and what is said about what is in it.
    fn text_field(&self, cx: &Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let count = self.typed(cx).chars().count();
        let counted = bardo.text_with(
            Text::PartCount,
            &[
                ("count", &count.to_string()),
                ("limit", &PART_TEXT_LIMIT.to_string()),
            ],
        );
        let counted = if count > PART_TEXT_LIMIT {
            kit::notice(Tone::Danger, counted, cx)
        } else {
            kit::field_note(counted, cx)
        };
        let basis = (self.written())
            .filter(|_| !self.is_changed(cx))
            .and_then(|part| self.basis(part, cx));
        kit::field(
            tr(bardo, Text::PartText),
            None,
            kit::text_area(&self.text).into_any_element(),
            Some(
                v_flex()
                    .gap_1()
                    .child(counted)
                    .children(basis)
                    .into_any_element(),
            ),
        )
        .into_any_element()
    }

    fn remove_button(&self, cx: &Context<Self>) -> AnyElement {
        kit::button(
            "remove-part",
            tr(self.bardo.read(cx), Text::PartRemove),
            kit::Rank::Quiet,
        )
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
            // A reading was paid for: it does not go at one click.
            if this.part().is_some_and(|part| part.read.is_some()) {
                this.removing = true;
                this.ask = None;
                cx.notify();
            } else {
                this.does(Bardo::remove_part, cx);
            }
        }))
        .into_any_element()
    }

    /// Whether the text goes with what was read of it.
    fn remove_question(&self, cx: &Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let remove = kit::button(
            "confirm-remove-part",
            tr(bardo, Text::PartRemove),
            kit::Rank::Danger,
        )
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
            this.removing = false;
            this.does(Bardo::remove_part, cx);
        }));
        let keep = kit::button(
            "keep-read-part",
            tr(bardo, Text::PartCancel),
            kit::Rank::Quiet,
        )
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
            this.removing = false;
            cx.notify();
        }));
        v_flex()
            .gap_2()
            .child(kit::notice(
                Tone::Warning,
                tr(bardo, Text::PartRemoveAsk),
                cx,
            ))
            .child(h_flex().flex_wrap().gap_2().child(remove).child(keep))
            .into_any_element()
    }

    /// Who read it and how long it takes, and having it read when it was
    /// not, or by somebody else.
    fn reading(&self, part: &NarratedPart, cx: &Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let (standing, narrator) = (part.standing(), self.view.as_ref());
        let narrator = narrator.and_then(|view| view.narrator.as_ref());
        // Read as it is written, by whom it asks for: nothing is due.
        let same_voice = part.read.as_ref().is_some_and(|read| {
            narrator.is_none_or(|narrator| narrator.details.voice() == &read.voice)
        });
        let as_read = standing == PartStanding::Read && same_voice;
        let in_cut = self.view.as_ref().is_some_and(|view| view.in_cut);
        let read = part.read.as_ref().map(|read| {
            let says = if in_cut && !as_read {
                Text::PartStillOld
            } else {
                Text::PartReadBy
            };
            let length = bardo.clock(read.length.as_millis().div_ceil(1000) as u64);
            let by = [("narrator", read.narrator.as_str()), ("length", &length)];
            kit::field_note(bardo.text_with(says, &by), cx)
        });
        let rest = v_flex().gap_2();
        let mut beside = vec![self.rewrite_button(cx)];
        beside.push(self.remove_button(cx));
        if as_read {
            return rest
                .children(read)
                .child(h_flex().flex_wrap().gap_2().children(beside))
                .into_any_element();
        }
        let name = narrator.map_or("", |narrator| narrator.details.name());
        let provider = narrator.map(|narrator| narrator.details.voice().provider());
        let sends = provider.map_or_else(String::new, |provider| {
            let provider = bardo.text(Text::ProviderName(provider));
            bardo.text_with(
                Text::PartReadSends,
                &[("narrator", name), ("provider", &provider)],
            )
        });
        let says = if part.read.is_some() {
            Text::PartReadAgain
        } else {
            Text::PartRead
        };
        let rank = if self.leads {
            kit::lead_if(self.ask.is_none(), kit::Lead::NextStep)
        } else {
            kit::Rank::Secondary.into()
        };
        rest.children(read)
            .child(self.paid(PartStep::Read, sends.into(), (says, rank), beside, cx))
            .into_any_element()
    }

    fn rewrite_button(&self, cx: &Context<Self>) -> AnyElement {
        kit::button(
            "rewrite-part",
            tr(self.bardo.read(cx), Text::PartWriteAgain),
            kit::Rank::Quiet,
        )
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
            this.rewriting = true;
            cx.notify();
        }))
        .into_any_element()
    }

    /// Leaves the text as it is.
    fn keep_button(&self, cx: &Context<Self>) -> AnyElement {
        kit::button(
            "keep-part",
            tr(self.bardo.read(cx), Text::PartCancel),
            kit::Rank::Quiet,
        )
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
            this.rewriting = false;
            this.ask = None;
            cx.notify();
        }))
        .into_any_element()
    }

    /// Nothing is said here yet: having it written, or typing it.
    fn empty(&self, cx: &Context<Self>) -> AnyElement {
        if self.rewriting {
            return self.writing(false, vec![self.keep_button(cx)], cx);
        }
        let bardo = self.bardo.read(cx);
        let write = kit::button(
            "open-write-part",
            tr(bardo, Text::PartWriteOpen),
            kit::Rank::Secondary,
        )
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
            this.rewriting = true;
            cx.notify();
        }));
        let type_it = kit::button("type-part", tr(bardo, Text::PartTypeIt), kit::Rank::Quiet)
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                this.typing = true;
                this.ask = None;
                this.text.update(cx, |input, cx| input.focus(window, cx));
                cx.notify();
            }));
        h_flex()
            .flex_wrap()
            .gap_2()
            .child(write)
            .child(type_it)
            .into_any_element()
    }

    /// The text is being typed or changed: it is kept before anything else.
    fn keeping(&self, cx: &Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let count = self.typed(cx).chars().count();
        let save = kit::button(
            "save-part",
            tr(bardo, Text::PartSaveText),
            kit::Rank::Secondary,
        )
        .disabled(count == 0 || count > PART_TEXT_LIMIT)
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.keep_text(cx)));
        let cancel = kit::button("undo-part", tr(bardo, Text::PartCancel), kit::Rank::Quiet)
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                this.typing = false;
                this.problem = None;
                let text = this.filled.clone();
                this.text
                    .update(cx, |input, cx| input.set_value(text, window, cx));
                cx.notify();
            }));
        h_flex()
            .flex_wrap()
            .gap_2()
            .child(save)
            .child(cancel)
            .into_any_element()
    }

    /// The cut plays what is read unless the user took it out in the
    /// editor.
    fn out_of_cut(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let view = self.view.as_ref()?;
        if view.in_cut || view.part.as_ref()?.read.is_none() {
            return None;
        }
        let bardo = self.bardo.read(cx);
        let back = kit::button(
            "put-part-back",
            tr(bardo, Text::PartPutBack),
            kit::Rank::Secondary,
        )
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
            this.does(|bardo, video, at| bardo.play_part(video, at, true), cx);
        }));
        Some(
            v_flex()
                .gap_2()
                .child(kit::notice(
                    Tone::Neutral,
                    tr(bardo, Text::PartOutOfCut),
                    cx,
                ))
                .child(h_flex().child(back))
                .into_any_element(),
        )
    }
}

impl Render for PartFields {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.relabel(window, cx);
        let job = (self.view.as_ref()).and_then(|view| view.job.as_ref());
        let working = job.is_some_and(|(_, job)| job.state().is_active());
        let how = job.map(|(step, job)| {
            if working {
                self.at_work(*step, job, cx)
            } else {
                self.ended_badly(*step, job, cx)
            }
        });
        let mut body = Vec::new();
        if !working {
            match self.written() {
                None if !self.typing => body.push(self.empty(cx)),
                None => body.extend([self.text_field(cx), self.keeping(cx)]),
                Some(part) => {
                    body.push(self.text_field(cx));
                    let changed = self.is_changed(cx);
                    if changed {
                        body.push(self.keeping(cx));
                    }
                    body.push(self.narrator_field(cx));
                    let this = cx.entity();
                    body.push(backdrop_field(
                        "part-over",
                        part.backdrop,
                        self.bardo.read(cx),
                        move |backdrop, _, cx| {
                            this.update(cx, |this, cx| {
                                this.change(PartChange::Backdrop(backdrop), cx)
                            })
                        },
                        cx,
                    ));
                    if changed {
                        // What it says is kept first.
                    } else if self.removing {
                        body.push(self.remove_question(cx));
                    } else if self.rewriting {
                        body.push(self.writing(true, vec![self.keep_button(cx)], cx));
                    } else {
                        body.push(self.reading(part, cx));
                    }
                    body.extend(self.out_of_cut(cx));
                }
            }
        } else if let Some(part) = self.written() {
            body.push(
                div()
                    .text_body()
                    .child(SharedString::from(part.text.clone()))
                    .into_any_element(),
            );
        }
        let bardo = self.bardo.read(cx);
        v_flex()
            .id(self.place.code())
            .gap_3()
            .when(self.place == PartPlace::Closing, |closing| {
                closing.pt_4().border_t_1().border_color(cx.theme().border)
            })
            .child(
                div()
                    .text_body()
                    .font_semibold()
                    .child(tr(bardo, place_name(self.place))),
            )
            .children(
                self.problem
                    .map(|problem| kit::notice(Tone::Danger, tr(bardo, problem), cx)),
            )
            .children(how)
            .children(body)
    }
}
