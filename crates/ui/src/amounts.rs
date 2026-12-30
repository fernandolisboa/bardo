//! Amounts typed in the rows of a list, each in a field of its own
//! (#1011): the budget or the price typed for one row is never replaced by
//! opening another's.

use bardo_app::Text;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Entity, SharedString, Subscription, Window};

/// An amount being typed for the row `of`.
pub(crate) struct Amount<K> {
    of: K,
    input: Entity<InputState>,
    /// What the field opened on.
    was: SharedString,
    /// Why the last save did not happen.
    pub(crate) error: Option<Text>,
    _typed: Subscription,
}

impl<K> Amount<K> {
    pub(crate) fn input(&self) -> &Entity<InputState> {
        &self.input
    }

    pub(crate) fn typed(&self, cx: &App) -> SharedString {
        self.input.read(cx).value()
    }

    /// Whether it is another amount than the one saved.
    pub(crate) fn is_changed(&self, cx: &App) -> bool {
        self.typed(cx).trim() != self.was.trim()
    }
}

/// The amounts open in a list, the last one opened last.
pub(crate) struct Amounts<K>(Vec<Amount<K>>);

impl<K> Default for Amounts<K> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

/// Where a view keeps its amounts, and how it saves one.
pub(crate) struct Of<T: 'static, K: 'static> {
    pub(crate) list: fn(&mut T) -> &mut Amounts<K>,
    pub(crate) save: fn(&mut T, &K, &mut Window, &mut Context<T>),
}

impl<K: Clone + PartialEq + 'static> Amounts<K> {
    /// Opens the field of `of` on `was`, with the keyboard in it. Fields
    /// left as they opened close; one with something typed stays.
    pub(crate) fn open<T: 'static>(
        &mut self,
        of: K,
        was: impl Into<SharedString>,
        placeholder: SharedString,
        view: Of<T, K>,
        window: &mut Window,
        cx: &mut Context<T>,
    ) {
        self.0.retain(|amount| amount.is_changed(cx));
        if let Some(open) = self.get(&of) {
            open.input.update(cx, |input, cx| input.focus(window, cx));
            return;
        }
        let was = was.into();
        let input = cx.new(|cx| {
            let mut input = InputState::new(window, cx).placeholder(placeholder);
            input.set_value(was.clone(), window, cx);
            input.focus(window, cx);
            input
        });
        let row = of.clone();
        let typed = cx.subscribe_in(
            &input,
            window,
            move |this, _, event, window, cx| match event {
                InputEvent::Change => {
                    if let Some(amount) = (view.list)(this).get_mut(&row) {
                        amount.error = None;
                    }
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => (view.save)(this, &row, window, cx),
                _ => {}
            },
        );
        self.0.push(Amount {
            of,
            input,
            was,
            error: None,
            _typed: typed,
        });
    }

    pub(crate) fn get(&self, of: &K) -> Option<&Amount<K>> {
        self.0.iter().find(|amount| amount.of == *of)
    }

    pub(crate) fn get_mut(&mut self, of: &K) -> Option<&mut Amount<K>> {
        self.0.iter_mut().find(|amount| amount.of == *of)
    }

    /// Whether the field of `of` is the last one opened: its *Save* leads.
    pub(crate) fn leads(&self, of: &K) -> bool {
        self.0.last().is_some_and(|amount| amount.of == *of)
    }

    pub(crate) fn close(&mut self, of: &K) {
        self.0.retain(|amount| amount.of != *of);
    }

    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }

    /// The fields' placeholder, in the language now.
    pub(crate) fn relabel(&self, placeholder: &SharedString, window: &mut Window, cx: &mut App) {
        for amount in &self.0 {
            amount.input.update(cx, |input, cx| {
                input.set_placeholder(placeholder.clone(), window, cx)
            });
        }
    }
}
