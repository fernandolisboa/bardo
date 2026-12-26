//! Writing a video's script again (#854), on the Script stage: what should
//! change, in the user's own words, beside the button that asks for it.

use bardo_app::bardo_domain::{JobId, ScriptNote};
use bardo_app::{BudgetConsent, Text};
use gpui_kit::component::{Disableable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, ClickEvent, Window};

use super::ProjectsScreen;
use crate::guide;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::shell::tr;

impl ProjectsScreen {
    /// The note on what should change, as typed; blank before there is a
    /// script to change (#854).
    pub(super) fn typed_script_note(&self, cx: &App) -> String {
        let written = self.view.as_ref().is_some_and(|view| view.script.is_some());
        if written {
            self.script_note.read(cx).value().trim().to_owned()
        } else {
            String::new()
        }
    }

    /// Whether the editor holds edits that are not saved.
    pub(super) fn script_unsaved(&self, cx: &App) -> bool {
        self.loaded
            .as_deref()
            .is_some_and(|saved| self.editor.read(cx).value().trim() != saved.trim())
    }

    /// Lets go of a note whose script was written, and puts back one whose
    /// writing stopped, unless something else is typed by then (#854).
    pub(super) fn settle_script_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.view.as_ref() else {
            return;
        };
        let placeholder = tr(self.bardo.read(cx), Text::ScriptNotePlaceholder);
        let another = self.note_of.replace(view.project.id) != Some(view.project.id);
        self.script_note.update(cx, |input, cx| {
            input.set_placeholder(placeholder, window, cx);
            // A note says what to change in one video's script.
            if another {
                input.set_value("", window, cx);
            }
        });
        if another {
            self.note_sent = None;
        }
        let typed = self.script_note.read(cx).value().trim().to_owned();
        let wrote = |job: JobId| {
            view.script.as_ref().is_some_and(|script| {
                script.source().generation().job == Some(job)
                    || script
                        .pending()
                        .is_some_and(|new| new.generation().job == Some(job))
            })
        };
        let text = match (&self.note_sent, &view.unused_note) {
            (Some((job, sent)), _) if wrote(*job) => {
                let text = (typed == *sent).then(String::new);
                self.note_sent = None;
                text
            }
            (sent, Some((job, note))) if sent.as_ref().is_none_or(|(known, _)| known != job) => {
                let text = typed.is_empty().then(|| note.clone());
                self.note_sent = Some((*job, note.clone()));
                text
            }
            _ => None,
        };
        if let Some(text) = text {
            self.script_note
                .update(cx, |input, cx| input.set_value(text, window, cx));
        }
    }

    /// Why a script cannot be written again with `note` as things stand.
    fn note_held(&self, note: &str, cx: &App) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        if ScriptNote::new(note).is_err() {
            return Some(
                kit::field_error(tr(bardo, Text::ScriptNoteTooLong), cx).into_any_element(),
            );
        }
        // The writer gets the script as saved, so edits come first.
        (!note.is_empty() && self.script_unsaved(cx)).then(|| {
            kit::notice(Tone::Info, tr(bardo, Text::ScriptNoteSaveFirst), cx)
                .text_caption()
                .into_any_element()
        })
    }

    /// What should change, and the button that writes the script again.
    pub(super) fn render_rewrite(&self, note: &str, cx: &Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let held = self.note_held(note, cx);
        let field = kit::field(
            tr(bardo, Text::ScriptNoteLabel),
            None,
            kit::text_area(&self.script_note).into_any_element(),
            None,
        );
        let button = kit::button(
            "regenerate-script",
            tr(bardo, Text::RegenerateScript),
            kit::Rank::Secondary,
        )
        .disabled(held.is_some())
        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
            this.generate(BudgetConsent::Ask, window, cx)
        }));
        v_flex()
            .gap_1()
            .child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .items_end()
                    .child(field.flex_1().min_w(kit::scaled(260.)))
                    .child(
                        h_flex()
                            .gap_1()
                            .items_center()
                            .child(button)
                            .child(guide::info(
                                bardo,
                                "regenerate-script-info",
                                tr(bardo, Text::RegenerateScriptHint),
                                guide::refs::SCRIPT_REVIEW,
                            )),
                    ),
            )
            .children(held)
            .into_any_element()
    }
}
