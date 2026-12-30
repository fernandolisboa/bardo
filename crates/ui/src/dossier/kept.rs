//! What is typed on the Dossier stage and not saved (#1011). The panel
//! alone knows what its fields hold and where its editors open; the
//! projects screen keeps the words with their video, beside those of the
//! other stages, and gives them back when it opens again.

use bardo_app::bardo_domain::{
    DossierText, EntryDraft, MediaTerm, Said, UnsavedText, VideoProjectId,
};
use bardo_app::{KeptBasis, KeptForm, Text};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Context, Entity, Point, ScrollHandle, Window};

use gpui_kit::component::input::InputState;

use super::{DossierPanel, DossierTab, Form, researched};
use crate::aside::{Stands, Words, form_words, named, reveal};
use crate::kit;

/// The open question that says `text`: it has no id of its own.
pub(super) fn question(text: &str) -> DossierText {
    DossierText::Question(Said::of(text))
}

/// The tab `of` is typed on.
fn tab_of(of: DossierText) -> DossierTab {
    match of {
        DossierText::Instruction
        | DossierText::Wish
        | DossierText::NewQuestion
        | DossierText::Question(_) => DossierTab::Research,
        DossierText::NewEntry | DossierText::Entry(_) => DossierTab::Entries,
        DossierText::NewImport(_)
        | DossierText::Import(_)
        | DossierText::NewTerm
        | DossierText::Term(_)
        | DossierText::Look(_) => DossierTab::Media,
    }
}

/// Whether what is typed for `of` is sent with what it asks for, and never
/// saved.
pub(crate) fn is_sent(of: DossierText) -> bool {
    matches!(of, DossierText::Instruction | DossierText::Wish)
}

/// What was typed for `of`, to be read; `None` when another version of
/// Bardo kept it in a way this one cannot read.
pub(crate) fn words_of(of: DossierText, kept: &str) -> Option<String> {
    match of {
        DossierText::NewEntry | DossierText::Entry(_) => {
            EntryDraft::read(kept).map(|form| form.words())
        }
        DossierText::NewImport(_) | DossierText::Import(_) => {
            KeptBasis::read(kept).map(|form| form.words())
        }
        DossierText::NewTerm | DossierText::Term(_) => {
            MediaTerm::read(kept).map(|form| form.words())
        }
        DossierText::Instruction
        | DossierText::Wish
        | DossierText::NewQuestion
        | DossierText::Question(_)
        | DossierText::Look(_) => Some(kept.to_owned()),
    }
}

impl DossierPanel {
    pub(super) fn reveal(&self) -> Option<AnyElement> {
        let (pending, page) = self.name_shown.as_ref()?;
        Some(kit::reveal_once(pending.clone(), Some(page)).into_any_element())
    }

    pub(super) fn form_typed(&self, cx: &App) -> Option<Words> {
        let form = self.form?;
        let (draft, was) = (self.draft(cx), &self.form_was);
        match form {
            Form::Add if draft.words().is_empty() => None,
            Form::Add => Some(form_words(form.text(), &draft, None)),
            Form::Edit(_) => (draft != *was).then(|| form_words(form.text(), &draft, Some(was))),
        }
    }

    pub(super) fn question_typed(&self, cx: &App) -> Option<Words> {
        let was = self.editing_question.as_ref()?;
        let words = UnsavedText {
            text: self.question_edit.read(cx).value().to_string(),
            over: was.clone(),
        };
        (words.text.trim() != was.trim()).then(|| (question(was), words))
    }

    /// Where the question being edited is now.
    pub(super) fn question_open(&self) -> Option<usize> {
        let was = self.editing_question.as_ref()?;
        let questions = self.dossier()?.questions();
        questions.iter().position(|question| question.text == *was)
    }

    /// The entry or the question being edited is gone from the dossier, or
    /// a run wrote it again: what was typed for it is put aside.
    pub(super) fn leave_gone(&mut self, cx: &App) {
        let Some(dossier) = self.dossier() else {
            return;
        };
        if let Some(Form::Edit(entry)) = self.form
            && dossier.entry(entry).is_none()
        {
            self.aside.put(self.form_typed(cx));
            self.form = None;
        }
        if self.editing_question.is_some() && self.question_open().is_none() {
            self.aside.put(self.question_typed(cx));
            self.editing_question = None;
        }
    }

    /// The video whose words, kept while it was closed, are in the fields:
    /// what of it `typed` does not have was let go of.
    pub fn holds(&self) -> Option<VideoProjectId> {
        self.holds
    }

    /// The fields always there, one of each.
    fn lines(&self) -> [(DossierText, &Entity<InputState>); 3] {
        [
            (DossierText::Instruction, &self.instruction),
            (DossierText::Wish, &self.wish),
            (DossierText::NewQuestion, &self.new_question),
        ]
    }

    /// Everything typed on the stage and not saved, or not sent.
    pub fn typed(&self, cx: &App) -> Vec<Words> {
        let lines = self.lines().map(|(of, line)| {
            let text = line.read(cx).value().to_string();
            let over = String::new();
            (!text.trim().is_empty()).then_some((of, UnsavedText { text, over }))
        });
        let editors = [self.form_typed(cx), self.question_typed(cx)];
        let mut all = self.aside.with(lines.into_iter().chain(editors));
        all.extend(self.media.read(cx).typed(cx));
        all
    }

    /// Where what was typed for `of` is; `None` for what is only sent, and
    /// while the dossier could not be read.
    pub fn stands(&self, of: DossierText, cx: &App) -> Option<Stands> {
        let dossier = self.dossier()?;
        let unreadable =
            (self.aside.get(of)).is_some_and(|words| words_of(of, &words.text).is_none());
        let stands = match of {
            _ if is_sent(of) => return None,
            _ if unreadable => Stands::Gone,
            DossierText::NewQuestion => {
                let asks = researched(dossier.marks()) || !dossier.questions().is_empty();
                Stands::of(asks, true)
            }
            DossierText::Question(_) => {
                let there = |text: &str| question(text) == of;
                let open = (self.editing_question.as_deref()).is_some_and(there);
                Stands::of(dossier.questions().iter().any(|q| there(&q.text)), open)
            }
            DossierText::NewEntry => Stands::of(true, self.form == Some(Form::Add)),
            DossierText::Entry(entry) => {
                let open = self.form == Some(Form::Edit(entry));
                Stands::of(dossier.entry(entry).is_some(), open)
            }
            of => self.media.read(cx).stands(of, cx)?,
        };
        Some(stands.on(self.tab == tab_of(of)))
    }

    /// Puts in the fields what was kept of the video, which just opened,
    /// and opens the editors that hold some.
    pub fn take_kept(&mut self, kept: Vec<Words>, window: &mut Window, cx: &mut Context<Self>) {
        self.holds = self.video;
        let (media, ours): (Vec<_>, Vec<_>) =
            (kept.into_iter()).partition(|(of, _)| tab_of(*of) == DossierTab::Media);
        let mut opened = Vec::new();
        for (of, words) in ours {
            let line = (self.lines().into_iter()).find(|(line, _)| *line == of);
            match line.map(|(_, line)| line.clone()) {
                Some(line) => {
                    line.update(cx, |line, cx| line.set_value(words.text, window, cx));
                    opened.push(DossierTab::Research);
                }
                None => self.aside.put(Some((of, words))),
            }
        }
        // One entry and one question are open at a time: the others wait.
        let here = self.tab;
        for tab in [DossierTab::Entries, DossierTab::Research] {
            let first = (self.aside.texts())
                .find(|of| tab_of(*of) == tab && self.stands(*of, cx) == Some(Stands::Away));
            if let Some(of) = first {
                self.show_words(of, None, window, cx);
                opened.push(tab);
            }
        }
        if (self.media).update(cx, |panel, cx| panel.take_kept(media, window, cx)) {
            opened.push(DossierTab::Media);
        }
        // The page opens on words, when there are any.
        let order = [
            here,
            DossierTab::Entries,
            DossierTab::Research,
            DossierTab::Media,
        ];
        self.tab = (order.into_iter().find(|tab| opened.contains(tab))).unwrap_or(here);
        cx.notify();
    }

    /// Opens the editor of `of` on what was typed for it, in view on `page`
    /// and with the keyboard.
    pub fn show_words(
        &mut self,
        of: DossierText,
        page: Option<&ScrollHandle>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.tab = tab_of(of);
        self.asking_confirm_all = false;
        self.close_review();
        self.name_shown = page.map(reveal);
        let field = match of {
            DossierText::NewEntry | DossierText::Entry(_) => {
                let form = match of {
                    DossierText::Entry(entry) => Form::Edit(entry),
                    _ => Form::Add,
                };
                if self.form != Some(form) {
                    self.open_form(form, window, cx);
                }
                if let Some(page) = page.filter(|_| form == Form::Add) {
                    page.set_offset(Point::default());
                }
                match self.form_kind.has_name() {
                    true => &self.name,
                    false => &self.address,
                }
            }
            DossierText::Question(_) => {
                let at = (self.dossier())
                    .and_then(|d| d.questions().iter().position(|q| question(&q.text) == of));
                if let Some(at) = at.filter(|at| self.question_open() != Some(*at)) {
                    self.edit_question(at, window, cx);
                }
                &self.question_edit
            }
            DossierText::NewQuestion => &self.new_question,
            DossierText::Instruction => &self.instruction,
            DossierText::Wish => &self.wish,
            of => {
                (self.media).update(cx, |media, cx| media.show_words(of, page, window, cx));
                return;
            }
        };
        if page.is_some() {
            let field = field.clone();
            field.update(cx, |field, cx| field.focus(window, cx));
        }
        cx.notify();
    }

    /// *Cancel* or *Discard*, or `of` was saved or removed: what was typed
    /// for it goes.
    pub fn discard(&mut self, of: DossierText, window: &mut Window, cx: &mut Context<Self>) {
        self.aside.forget(of);
        if self.form.is_some_and(|form| form.text() == of) {
            self.close_form(window, cx);
        }
        (self.editing_question).take_if(|was| question(was) == of);
        let line = (self.lines().into_iter()).find(|(line, _)| *line == of);
        if let Some(line) = line.map(|(_, line)| line.clone()) {
            line.update(cx, |line, cx| line.set_value("", window, cx));
        }
        if tab_of(of) == DossierTab::Media {
            (self.media).update(cx, |media, cx| media.discard(of, window, cx));
        }
        cx.notify();
    }

    /// The field of `of`; `None` while its editor is shut or on another.
    #[cfg(test)]
    pub(crate) fn field_for_tests(&self, of: DossierText, cx: &App) -> Option<Entity<InputState>> {
        let line = (self.lines().into_iter()).find(|(line, _)| *line == of);
        match of {
            DossierText::NewEntry | DossierText::Entry(_) => {
                (self.form?.text() == of).then(|| self.name.clone())
            }
            DossierText::Question(_) => (question(self.editing_question.as_ref()?) == of)
                .then(|| self.question_edit.clone()),
            _ if line.is_some() => line.map(|(_, line)| line.clone()),
            _ => self.media.read(cx).field_for_tests(of, cx),
        }
    }

    #[cfg(test)]
    pub(crate) fn dossier_for_tests(&self) -> &bardo_app::bardo_domain::Dossier {
        self.dossier().expect("a dossier")
    }

    /// The name of what `words` were typed in.
    pub fn name_of(&self, words: &Words, cx: &App) -> String {
        let bardo = self.bardo.read(cx);
        let (of, kept) = words;
        let said = |text, said: &str| bardo.text_with(text, &[("said", &named(said))]);
        let label = match of {
            DossierText::Entry(_) => {
                let was = EntryDraft::read(&kept.over);
                let said_as = was.map(|was| match was.name.trim().is_empty() {
                    true => was.text,
                    false => was.name,
                });
                match said_as {
                    Some(name) => return said(Text::UnsavedEntry, &name),
                    None => Text::DossierEditTitle,
                }
            }
            DossierText::Question(_) => return said(Text::UnsavedQuestion, &kept.over),
            DossierText::NewEntry => Text::DossierAddTitle,
            DossierText::NewQuestion => Text::UnsavedNewQuestion,
            DossierText::Instruction => Text::DossierInstruction,
            DossierText::Wish => Text::DossierBibleTitle,
            _ => return self.media.read(cx).name_of(words, cx),
        };
        bardo.text(label).into_owned()
    }
}
