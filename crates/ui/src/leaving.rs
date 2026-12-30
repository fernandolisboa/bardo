//! The question before something else takes the place of what was typed in
//! a form and not saved (#988, #879): *Save and open*, *Open without saving*
//! or *Keep editing*. One for every form with a list: for another record,
//! by a click or by a key, for the *New* button, for another kind and for
//! a version of before.

use std::rc::Rc;

use bardo_app::{Bardo, SaveBar, Text};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, Entity, FocusHandle, KeyDownEvent, SharedString, Window,
    div,
};

use crate::appearance::look;
use crate::kit::{self, TextRoles as _};
use crate::shell::tr;

/// What a screen was asked to show in place of the form.
struct Next<S: 'static> {
    /// Its name; none for a new record.
    name: Option<SharedString>,
    go: Go<S>,
}

type Go<S> = Rc<dyn Fn(&mut S, &mut Window, &mut Context<S>)>;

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

/// After the form's own question about a save, which was accepted: what
/// *Save and open* was to show opens now.
pub fn saved<S: RecordForm>(screen: &mut S, window: &mut Window, cx: &mut Context<S>) {
    if screen.unsaved(cx) {
        // It asks or refuses on the form, which may be out of sight.
        kit::show_answer();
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
    let stay = |this: &mut S, cx: &mut Context<S>| {
        this.leaving().to = None;
        cx.notify();
    };
    let on_keys = cx.listener(move |this, event: &KeyDownEvent, _, cx| {
        if event.keystroke.key == "escape" {
            stay(this, cx);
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
    let on_stay = cx.listener(move |this, _: &ClickEvent, _, cx| stay(this, cx));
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
    let t = &look(cx).tokens;
    let card = kit::overlay(cx)
        .debug_selector(|| "leaving-card".into())
        .w(kit::scaled(480.))
        .max_w_full()
        .p_4()
        .gap_3()
        .border_color(t.accent_edge)
        .child(kit::title(tr(bardo, Text::LeavingTitle)))
        .child(
            div()
                .text_body()
                .text_color(t.text2)
                .child(SharedString::from(body)),
        )
        .children(held.map(|why| {
            div().text_body().child(SharedString::from(
                bardo.text_with(Text::LeavingHeld, &[("why", &tr(bardo, why))]),
            ))
        }))
        .child(
            kit::buttons()
                .children(held.is_none().then(|| {
                    kit::button(
                        "leaving-save",
                        tr(bardo, save),
                        kit::lead_if(true, kit::Lead::Decision),
                    )
                    .on_click(on_save)
                }))
                .child(
                    kit::button("leaving-drop", tr(bardo, drop), kit::Rank::Secondary)
                        .on_click(on_drop),
                )
                .child(
                    kit::button(
                        "leaving-stay",
                        tr(bardo, Text::LeavingStay),
                        kit::Rank::Quiet,
                    )
                    .on_click(on_stay),
                ),
        );
    let layer = div()
        .id("leaving")
        .absolute()
        .inset_0()
        .occlude()
        .on_key_down(on_keys)
        .p_6()
        .flex()
        .items_center()
        .justify_center()
        .bg(t.app.opacity(0.8))
        .child(card);
    // Where the form cannot be saved, the first answer drops the words.
    Some(kit::question(layer, &screen.asked().focus, held.is_some()))
}
