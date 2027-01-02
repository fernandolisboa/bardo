//! The question before something else takes the place of what was typed in
//! a form and not saved (#988, #879): *Save and open*, *Open without saving*
//! or *Keep editing*. One for every form with a list: for another record,
//! by a click or by a key, for the *New* button, for another kind and for
//! a version of before.

use std::rc::Rc;

use bardo_app::{Bardo, SaveBar, Text};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, Entity, FocusHandle, Global, KeyDownEvent, SharedString,
    Window, div,
};

use crate::appearance::look;
use crate::kit::{self, LeadTo, TextRoles as _};
use crate::shell::tr;

/// What a screen was asked to show in place of the form.
struct Next<S: 'static> {
    /// Its name; none for a new record.
    name: Option<SharedString>,
    go: Go<S>,
}

pub type Go<S> = Rc<dyn Fn(&mut S, &mut Window, &mut Context<S>)>;

pub struct Leaving<S: 'static> {
    /// What waits while the question is up.
    to: Option<Next<S>>,
    /// What waits for the form's own question about its save (*Save
    /// anyway*), after *Save and open*.
    after: Option<Next<S>>,
    focus: FocusHandle,
}

impl<S: 'static> Leaving<S> {
    pub fn new(cx: &App) -> Self {
        Self {
            to: None,
            after: None,
            focus: cx.focus_handle(),
        }
    }

    /// Puts the question away, and gives what *Save and open* does after the
    /// save.
    #[cfg(test)]
    pub(crate) fn answer_for_tests(&mut self) -> Go<S> {
        self.to.take().expect("the question is up").go
    }

    /// Whether the question is up: the form's own *Save* does not lead then.
    pub fn asks(&self) -> bool {
        self.to.is_some()
    }

    /// Another save starts, or its question is put away: what waited for
    /// the one before opens no more.
    pub fn forget(&mut self) {
        self.after = None;
    }
}

/// A screen whose list opens records in a form.
pub trait RecordForm: Sized + 'static {
    /// What tells one record of the list from another.
    type Record: Copy + PartialEq + 'static;

    fn leaving(&mut self) -> &mut Leaving<Self>;
    fn asked(&self) -> &Leaving<Self>;
    fn app(&self) -> &Entity<Bardo>;
    /// The record on the form; none while it is a new one's.
    fn on_form(&self) -> Option<Self::Record>;
    /// Whether the form holds words that opening another record would drop.
    fn unsaved(&self, cx: &App) -> bool;
    /// Why the form cannot be saved as it is.
    fn save_held(&self, cx: &App) -> Option<Text>;
    /// Saves the form as its own *Save* does. What is still unsaved after it
    /// says why on the form, which comes to the front.
    fn save_form(&mut self, window: &mut Window, cx: &mut Context<Self>);
    fn open_record(&mut self, record: Self::Record, window: &mut Window, cx: &mut Context<Self>);
    /// Lets go of what was typed: its project is no longer the open one.
    fn drop_words(&mut self, window: &mut Window, cx: &mut Context<Self>);
    /// Shows the part of the screen the unsaved words are on.
    fn show_words(&mut self, _: &mut Context<Self>) {}
    /// The first field to put right before the form can be saved, on the
    /// part [`Self::show_words`] shows; none where no field is wrong.
    fn to_fix(&self, cx: &App) -> Option<LeadTo>;
    /// The first field its own *Save* refused; [`Self::to_fix`] where no
    /// part of the form has a save of its own.
    fn refused(&self, cx: &App) -> Option<LeadTo> {
        self.to_fix(cx)
    }
}

/// What runs once a question is answered.
pub type Then = Rc<dyn Fn(&mut Window, &mut App)>;

/// A [`RecordForm`] whatever its records are, for the shell, which asks for
/// all of them before another project opens (#1004).
pub trait Form {
    fn unsaved(&self, cx: &App) -> bool;
    fn held(&self, cx: &App) -> Option<Text>;
    fn save(&self, window: &mut Window, cx: &mut App);
    fn drop_words(&self, window: &mut Window, cx: &mut App);
    fn show_words(&self, cx: &mut App);
    /// The first field to put right ([`RecordForm::to_fix`]).
    fn to_fix(&self, cx: &App) -> Option<LeadTo>;
    /// Puts away a question of its own, and what waited for one.
    fn settle(&self, cx: &mut App);
    /// Runs `then` once the form's own question about its save is accepted.
    fn wait(&self, then: Then, cx: &mut App);
}

impl<S: RecordForm> Form for Entity<S> {
    fn unsaved(&self, cx: &App) -> bool {
        self.read(cx).unsaved(cx)
    }

    fn held(&self, cx: &App) -> Option<Text> {
        self.read(cx).save_held(cx)
    }

    fn save(&self, window: &mut Window, cx: &mut App) {
        self.update(cx, |form, cx| form.save_form(window, cx));
    }

    fn drop_words(&self, window: &mut Window, cx: &mut App) {
        self.update(cx, |form, cx| form.drop_words(window, cx));
    }

    fn show_words(&self, cx: &mut App) {
        self.update(cx, |form, cx| form.show_words(cx));
    }

    fn to_fix(&self, cx: &App) -> Option<LeadTo> {
        self.read(cx).to_fix(cx)
    }

    fn settle(&self, cx: &mut App) {
        self.update(cx, |form, cx| {
            form.leaving().forget();
            if form.leaving().to.take().is_some() {
                cx.notify();
            }
        });
    }

    fn wait(&self, then: Then, cx: &mut App) {
        let go = move |_: &mut S, window: &mut Window, cx: &mut Context<S>| {
            let then = Rc::clone(&then);
            // The form is still busy with its save.
            window.defer(cx, move |window, cx| then(window, cx));
        };
        self.update(cx, |form, _| {
            form.leaving().after = Some(Next {
                name: None,
                go: Rc::new(go),
            });
        });
    }
}

/// What takes the open project's place, for the words of the answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Away {
    /// Another project, a new one or *No project*, by its name; none where
    /// it is not known yet.
    Open(Option<SharedString>),
    /// The open project is archived.
    Archive,
}

type Asks = dyn Fn(Away, Then, &mut App) -> bool;

/// How whatever changes the open project asks the shell first (#1004).
#[derive(Clone)]
pub struct ProjectGuard(pub Rc<Asks>);

impl Global for ProjectGuard {}

/// Whether forms hold words that the change of project would drop: the
/// question is up then, and `go` runs once it is answered so. `false` is for
/// the caller to go on by itself.
pub fn project_asks(
    away: Away,
    go: impl Fn(&mut Window, &mut App) + 'static,
    cx: &mut App,
) -> bool {
    match cx.try_global::<ProjectGuard>().cloned() {
        Some(guard) => (guard.0)(away, Rc::new(go), cx),
        None => false,
    }
}

/// Why a form with the bar `bar` cannot be saved.
pub fn held(bar: SaveBar) -> Option<Text> {
    match bar {
        SaveBar::Missing(why) => Some(why),
        SaveBar::Blocked(block) => Some(block.reason()),
        SaveBar::Unchanged | SaveBar::Changed | SaveBar::Asking => None,
    }
}

/// Opens `record`, called `name`, from its row; asks first where that would
/// drop what was typed. The record already open keeps what was typed in it.
pub fn open<S: RecordForm>(
    screen: &mut S,
    record: S::Record,
    name: SharedString,
    window: &mut Window,
    cx: &mut Context<S>,
) {
    if screen.on_form() == Some(record) && screen.unsaved(cx) {
        return;
    }
    let go = move |screen: &mut S, window: &mut Window, cx: &mut Context<S>| {
        screen.open_record(record, window, cx)
    };
    ask(screen, Some(name), go, window, cx);
}

/// Does `go`, which shows what is called `name`, or a new record when it
/// has none, in place of the form; asks first where that would drop what
/// was typed.
pub fn ask<S: RecordForm>(
    screen: &mut S,
    name: Option<SharedString>,
    go: impl Fn(&mut S, &mut Window, &mut Context<S>) + 'static,
    window: &mut Window,
    cx: &mut Context<S>,
) {
    screen.leaving().forget();
    if !screen.unsaved(cx) {
        go(screen, window, cx);
        return;
    }
    let go = Rc::new(go);
    screen.leaving().to = Some(Next { name, go });
    cx.notify();
}

/// The form's *Save* was refused: the keyboard goes to the field to put
/// right.
pub fn refused<S: RecordForm>(screen: &S, window: &mut Window, cx: &mut Context<S>) {
    if let Some(field) = screen.refused(cx) {
        kit::lead_to(field, window, cx);
    }
}

/// After the form's own question about a save, which was accepted: what
/// *Save and open* was to show opens now.
pub fn saved<S: RecordForm>(screen: &mut S, window: &mut Window, cx: &mut Context<S>) {
    if screen.unsaved(cx) {
        // It asks or refuses on the form, which may be out of sight.
        kit::show_answer();
        if let Some(field) = screen.to_fix(cx) {
            kit::lead_to(field, window, cx);
        }
        return;
    }
    if let Some(next) = screen.leaving().after.take() {
        kit::stepped();
        (next.go)(screen, window, cx);
    }
}

/// The question, over the screen; none while nothing waits to open.
pub fn question<S: RecordForm>(screen: &S, cx: &mut Context<S>) -> Option<AnyElement> {
    let next = screen.asked().to.as_ref()?;
    let held = screen.save_held(cx);
    // What cannot be saved, or was refused, is put right next: the keyboard
    // goes there. Else it goes back to where it was.
    let stay = |this: &mut S, window: &mut Window, cx: &mut Context<S>| {
        this.leaving().to = None;
        if this.save_held(cx).is_some() || this.to_fix(cx).is_some() {
            this.show_words(cx);
            if let Some(field) = this.to_fix(cx) {
                kit::lead_to(field, window, cx);
            }
        }
        cx.notify();
    };
    let on_keys = cx.listener(move |this, event: &KeyDownEvent, window, cx| {
        if event.keystroke.key == "escape" {
            stay(this, window, cx);
        }
        // The list behind is not stepped through from here.
        if matches!(
            event.keystroke.key.as_str(),
            "escape" | "up" | "down" | "home" | "end"
        ) {
            cx.stop_propagation();
        }
    });
    let on_save = cx.listener(|this, _: &ClickEvent, window, cx| {
        let next = this.leaving().to.take();
        this.save_form(window, cx);
        this.leaving().after = next;
        saved(this, window, cx);
        cx.notify();
    });
    let on_drop = cx.listener(|this, _: &ClickEvent, window, cx| {
        if let Some(next) = this.leaving().to.take() {
            kit::stepped();
            (next.go)(this, window, cx);
        }
        cx.notify();
    });
    let on_stay = cx.listener(move |this, _: &ClickEvent, window, cx| stay(this, window, cx));
    let bardo = screen.app().read(cx);
    let (body, save, drop) = match &next.name {
        Some(name) => (
            bardo.text_with(Text::LeavingBody, &[("name", name)]),
            Text::LeavingSave,
            Text::LeavingDrop,
        ),
        None => (
            bardo.text(Text::LeavingBodyNew).into_owned(),
            Text::LeavingSaveNew,
            Text::LeavingDropNew,
        ),
    };
    let held = held.map(|why| {
        SharedString::from(bardo.text_with(Text::LeavingHeld, &[("why", &tr(bardo, why))]))
    });
    let asked = Question {
        body: body.into(),
        held: held.into_iter().collect(),
        save: tr(bardo, save),
        drop: tr(bardo, drop),
        stay: tr(bardo, Text::LeavingStay),
        title: tr(bardo, Text::LeavingTitle),
    };
    let answers = Answers {
        save: Box::new(on_save),
        drop: Box::new(on_drop),
        stay: Box::new(on_stay),
        keys: Box::new(on_keys),
    };
    Some(draw(asked, answers, &screen.asked().focus, cx))
}

/// The words of a question about what is not saved.
pub struct Question {
    pub title: SharedString,
    pub body: SharedString,
    /// Why it cannot be saved: *Save* is not offered then.
    pub held: Vec<SharedString>,
    pub save: SharedString,
    pub drop: SharedString,
    pub stay: SharedString,
}

type On<E> = Box<dyn Fn(&E, &mut Window, &mut App)>;

pub struct Answers {
    pub save: On<ClickEvent>,
    pub drop: On<ClickEvent>,
    pub stay: On<ClickEvent>,
    pub keys: On<KeyDownEvent>,
}

/// `asked` over what is behind it, with the keyboard on an answer.
pub fn draw(asked: Question, answers: Answers, focus: &FocusHandle, cx: &App) -> AnyElement {
    let t = &look(cx).tokens;
    let holds = !asked.held.is_empty();
    let card = kit::overlay(cx)
        .debug_selector(|| "leaving-card".into())
        .w(kit::scaled(480.))
        .max_w_full()
        .p_4()
        .gap_3()
        .border_color(t.accent_edge)
        .child(kit::title(asked.title))
        .child(div().text_body().text_color(t.text2).child(asked.body))
        .children((asked.held.into_iter()).map(|why| div().text_body().child(why)))
        .child(
            kit::buttons()
                .children((!holds).then(|| {
                    kit::button(
                        "leaving-save",
                        asked.save,
                        kit::lead_if(true, kit::Lead::Decision),
                    )
                    .on_click(answers.save)
                }))
                .child(
                    kit::button("leaving-drop", asked.drop, kit::Rank::Secondary)
                        .on_click(answers.drop),
                )
                .child(
                    kit::button("leaving-stay", asked.stay, kit::Rank::Quiet)
                        .on_click(answers.stay),
                ),
        );
    let layer = div()
        .id("leaving")
        .absolute()
        .inset_0()
        .occlude()
        .on_key_down(answers.keys)
        .p_6()
        .flex()
        .items_center()
        .justify_center()
        .bg(t.app.opacity(0.8))
        .child(card);
    // Where the form cannot be saved, the first answer drops the words.
    kit::question(layer, focus, holds)
}
