//! A popover goes with what opened it (issue #1069): it is drawn over the
//! page and not in it, so once the page rolls its button out of sight it
//! would stay, held at the window's edge, over something else.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::component::Selectable;
use gpui_kit::component::popover::PopoverState;
use gpui_kit::prelude::*;
use gpui_kit::{App, Entity, Window, canvas, div};

use super::Button;

/// A popover's button, which notes whether any of it is in sight.
#[derive(IntoElement)]
pub(super) struct Watched {
    button: Button,
    gone: Rc<Cell<bool>>,
}

/// What closes the popover of a [`Watched`] button.
#[derive(Clone)]
pub(super) struct Keeper(Rc<Cell<bool>>);

/// `button`, watched, and what its popover has in it to close with it.
pub(super) fn in_sight(button: Button) -> (Watched, Keeper) {
    let gone = Rc::new(Cell::new(false));
    let keeper = Keeper(Rc::clone(&gone));
    (Watched { button, gone }, keeper)
}

impl Selectable for Watched {
    fn selected(mut self, selected: bool) -> Self {
        self.button = self.button.selected(selected);
        self
    }

    fn is_selected(&self) -> bool {
        self.button.is_selected()
    }

    fn open(mut self, open: bool) -> Self {
        self.button = Selectable::open(self.button, open);
        self
    }

    fn is_open(&self) -> bool {
        Selectable::is_open(&self.button)
    }
}

impl RenderOnce for Watched {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let gone = self.gone;
        let probe = canvas(
            move |bounds, window, _| {
                let view = window.content_mask().bounds;
                // What stands at the top of the view hides it as well.
                let cover = bounds.top() - super::uncovered(bounds).top();
                let hidden =
                    bounds.intersect(&view).is_empty() || bounds.bottom() <= view.top() + cover;
                gone.set(hidden);
            },
            |_, (), _, _| (),
        );
        div()
            .relative()
            .child(self.button)
            .child(probe.absolute().top_0().left_0().size_full())
    }
}

impl Keeper {
    /// Goes inside `popover`, which is drawn after its button: closes it in
    /// the frame that has the button out of sight.
    pub(super) fn keeps(&self, popover: &Entity<PopoverState>) -> impl IntoElement + use<> {
        let (gone, popover) = (Rc::clone(&self.0), popover.clone());
        canvas(
            move |_, window, cx| {
                if gone.get() {
                    window.defer(cx, move |window, cx| {
                        super::reach::focus_returns();
                        popover.update(cx, |popover, cx| popover.dismiss(window, cx));
                        window.refresh();
                    });
                }
            },
            |_, (), _, _| (),
        )
        .absolute()
        .size_0()
    }
}
