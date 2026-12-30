//! The question before another record opens over what was typed in this one
//! and not saved (#988): *Save and open*, *Open without saving* or *Keep
//! editing*. One for every list whose records open in a form, for a click
//! on a row and for a key of the list alike.

use bardo_app::{Bardo, SaveBar, Text};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, Entity, FocusHandle, KeyDownEvent, SharedString, Window,
    div,
};

use crate::appearance::look;
use crate::kit::{self, TextRoles as _};
use crate::shell::tr;

/// The record a screen was asked to open, while the question is up.
pub struct Leaving<R> {
    to: Option<(R, SharedString)>,
    focus: FocusHandle,
}

impl<R> Leaving<R> {
    pub fn new(cx: &App) -> Self {
        Self {
            to: None,
            focus: cx.focus_handle(),
        }
    }

    /// Whether the question is up: the form's own *Save* does not lead then.
    pub fn asks(&self) -> bool {
        self.to.is_some()
    }
}

/// A screen whose list opens records in a form.
pub trait RecordForm: Sized + 'static {
    /// What tells one record of the list from another.
    type Record: Copy + PartialEq + 'static;

    fn leaving(&mut self) -> &mut Leaving<Self::Record>;
    fn asked(&self) -> &Leaving<Self::Record>;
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
    if !screen.unsaved(cx) {
        screen.open_record(record, window, cx);
    } else if screen.on_form() != Some(record) {
        screen.leaving().to = Some((record, name));
        cx.notify();
    }
}

/// The question, over the screen; none while nothing waits to open.
pub fn question<S: RecordForm>(screen: &S, cx: &mut Context<S>) -> Option<AnyElement> {
    let (_, name) = screen.asked().to.as_ref()?;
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
        let Some((record, _)) = this.leaving().to.take() else {
            return;
        };
        this.save_form(window, cx);
        if !this.unsaved(cx) {
            kit::stepped();
            this.open_record(record, window, cx);
        }
        cx.notify();
    });
    let on_drop = cx.listener(|this, _: &ClickEvent, window, cx| {
        if let Some((record, _)) = this.leaving().to.take() {
            kit::stepped();
            this.open_record(record, window, cx);
        }
        cx.notify();
    });
    let on_stay = cx.listener(move |this, _: &ClickEvent, _, cx| stay(this, cx));
    let bardo = screen.app().read(cx);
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
                .child(SharedString::from(
                    bardo.text_with(Text::LeavingBody, &[("name", name)]),
                )),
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
                        tr(bardo, Text::LeavingSave),
                        kit::lead_if(true, kit::Lead::Decision),
                    )
                    .on_click(on_save)
                }))
                .child(
                    kit::button(
                        "leaving-drop",
                        tr(bardo, Text::LeavingDrop),
                        kit::Rank::Secondary,
                    )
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
    Some(kit::dialog(layer, &screen.asked().focus))
}
