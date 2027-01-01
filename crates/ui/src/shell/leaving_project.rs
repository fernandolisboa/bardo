//! The question before another project takes the place of the open one
//! while forms hold words not saved (#1004). The forms of Channels,
//! Accounts, World, Narrators, Products, Styles, Templates and Highlights
//! show the open project's records, on screen or not, so the shell asks for
//! all of them at once; with them, an idea on Ideas, a new loose video and
//! the project's keys and budgets (#1007). The niches typed on Research
//! are not asked about: they stay with their channel.

use super::*;
use crate::leaving::{self, Answers, Form, Question, Then};

/// What waits for the answer.
pub(super) struct ToLeave {
    away: Away,
    /// The places that hold words.
    places: Vec<Destination>,
    go: Then,
}

impl Shell {
    /// The forms over the open project's records, with where each is.
    pub(super) fn forms(&self, cx: &App) -> [(Destination, Box<dyn Form>); 11] {
        [
            (Destination::Themes, Box::new(self.themes.clone())),
            (Destination::Channels, Box::new(self.channels.clone())),
            (
                Destination::Accounts,
                Box::new(self.accounts.read(cx).form()),
            ),
            (Destination::World, Box::new(self.world.clone())),
            (Destination::Styles, Box::new(self.styles.clone())),
            (Destination::Narrators, Box::new(self.personas.clone())),
            (Destination::Products, Box::new(self.products.clone())),
            (Destination::Templates, Box::new(self.templates.clone())),
            (Destination::Highlights, Box::new(self.highlights.clone())),
            (Destination::Videos, Box::new(self.projects.clone())),
            (Destination::Settings, Box::new(self.settings.clone())),
        ]
    }

    /// Asks before `go` changes the open project. `false` where no form
    /// holds words: nothing is asked and `go` is not run.
    pub(super) fn leave_project(&mut self, away: Away, go: Then, cx: &mut Context<Self>) -> bool {
        let forms = self.forms(cx);
        for (_, form) in &forms {
            // A question of one form is about a record of this project.
            form.settle(cx);
        }
        let places: Vec<Destination> = (forms.iter())
            .filter(|(_, form)| form.unsaved(cx))
            .map(|(place, _)| *place)
            .collect();
        let asks = !places.is_empty();
        self.to_leave = asks.then_some(ToLeave { away, places, go });
        cx.notify();
        asks
    }

    /// Drops what every form holds: its project is no longer open.
    pub(super) fn drop_words(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for (_, form) in self.forms(cx) {
            form.settle(cx);
            if form.unsaved(cx) {
                form.drop_words(window, cx);
            }
        }
    }

    /// Saves every form that holds words, then goes on with `go`. The first
    /// that is not saved comes to the front and says why, and the project
    /// stays; once its own question (*Save anyway*) is accepted, the rest
    /// follows.
    fn save_and_leave(&mut self, go: Then, window: &mut Window, cx: &mut Context<Self>) {
        for (place, form) in self.forms(cx) {
            if !form.unsaved(cx) {
                continue;
            }
            if form.held(cx).is_none() {
                form.save(window, cx);
                if !form.unsaved(cx) {
                    continue;
                }
            }
            self.bring_words(place, &*form, window, cx);
            cx.notify();
            if form.held(cx).is_some() {
                return;
            }
            // Coming to the front may have put its answer away.
            form.save(window, cx);
            let shell = cx.entity().downgrade();
            let then = move |window: &mut Window, cx: &mut App| {
                let go = Rc::clone(&go);
                let _ = shell.update(cx, |shell, cx| shell.save_and_leave(go, window, cx));
            };
            form.wait(Rc::new(then), cx);
            kit::show_answer();
            if let Some(field) = form.to_fix(cx) {
                kit::lead_to(field, window, cx);
            }
            return;
        }
        // It may change the shell in turn.
        window.defer(cx, move |window, cx| go(window, cx));
    }

    /// Shows `place`, where `form` holds words.
    fn bring_words(
        &mut self,
        place: Destination,
        form: &dyn Form,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.screen != place {
            self.go(GuidePlace::Screen(place), window, cx);
        }
        form.show_words(cx);
        if let Some(field) = form.to_fix(cx) {
            kit::lead_to(field, window, cx);
        }
    }

    /// *Keep editing*: nothing changes. A form that cannot be saved, or whose
    /// save was refused, comes to the front.
    fn keep_editing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.to_leave = None;
        let held = (self.forms(cx).into_iter())
            .find(|(_, form)| {
                form.unsaved(cx) && (form.held(cx).is_some() || form.to_fix(cx).is_some())
            });
        if let Some((place, form)) = held {
            self.bring_words(place, &*form, window, cx);
        }
        cx.notify();
    }

    /// The words of the question: places and reasons, never what is typed
    /// there, which may be a key.
    fn leaving_question(&self, cx: &App) -> Option<Question> {
        let ToLeave { away, places, .. } = self.to_leave.as_ref()?;
        let bardo = self.bardo.read(cx);
        let name = |place: Destination| tr(bardo, Text::DestinationName(place));
        let named: Vec<SharedString> = places.iter().map(|place| name(*place)).collect();
        let held = (self.forms(cx).iter())
            .filter(|(place, form)| places.contains(place) && form.unsaved(cx))
            .filter_map(|(place, form)| {
                let why = tr(bardo, form.held(cx)?);
                let said = [("place", &*name(*place)), ("why", &*why)];
                Some(bardo.text_with(Text::LeavingHeldIn, &said).into())
            })
            .collect();
        let (save, drop) = match away {
            Away::Open(_) => (Text::LeavingSave, Text::LeavingDrop),
            Away::Archive => (Text::LeavingSaveArchive, Text::LeavingDropArchive),
        };
        let places = named.join(", ");
        let body = match away {
            Away::Open(Some(name)) => bardo.text_with(
                Text::LeavingBodyProjectNamed,
                &[("places", &places), ("name", name)],
            ),
            Away::Open(None) | Away::Archive => {
                bardo.text_with(Text::LeavingBodyProject, &[("places", &places)])
            }
        };
        Some(Question {
            title: tr(bardo, Text::LeavingTitle),
            body: body.into(),
            held,
            save: tr(bardo, save),
            drop: tr(bardo, drop),
            stay: tr(bardo, Text::LeavingStay),
        })
    }

    #[cfg(test)]
    pub(crate) fn leaving_words_for_tests(&self, cx: &App) -> Vec<SharedString> {
        let Some(asked) = self.leaving_question(cx) else {
            return Vec::new();
        };
        let mut words = asked.held;
        words.extend([asked.title, asked.body, asked.save, asked.drop, asked.stay]);
        words
    }

    /// The question, over the screens; none while no project waits.
    pub(super) fn render_leaving(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let asked = self.leaving_question(cx)?;
        let on_save = cx.listener(|this, _: &ClickEvent, window, cx| {
            if let Some(leave) = this.to_leave.take() {
                this.save_and_leave(leave.go, window, cx);
            }
            cx.notify();
        });
        let on_drop = cx.listener(|this, _: &ClickEvent, window, cx| {
            if let Some(leave) = this.to_leave.take() {
                window.defer(cx, move |window, cx| (leave.go)(window, cx));
            }
            cx.notify();
        });
        let on_stay = cx.listener(|this, _: &ClickEvent, window, cx| this.keep_editing(window, cx));
        let on_keys = cx.listener(|this, event: &KeyDownEvent, window, cx| {
            if event.keystroke.key == "escape" {
                this.keep_editing(window, cx);
                cx.stop_propagation();
            }
        });
        let answers = Answers {
            save: Box::new(on_save),
            drop: Box::new(on_drop),
            stay: Box::new(on_stay),
            keys: Box::new(on_keys),
        };
        Some(leaving::draw(asked, answers, &self.leave_focus, cx))
    }
}
