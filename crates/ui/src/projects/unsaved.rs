//! What is typed on the Script stage and not saved (#951): the script, the
//! note of what should change in it and the music prompt. It is kept with
//! its video as it is typed, so no way out of it loses any: another video,
//! another place, closing Bardo. It is there when the video opens again,
//! still not saved, until the user saves or discards it.

use std::time::{Duration, Instant};

use bardo_app::bardo_domain::{TypedText, UnsavedText, VideoProjectId, lined_script};
use bardo_app::{ScriptError, Text};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, ClickEvent, Context, SharedString, Window, div};

use super::ProjectsScreen;
use crate::kit::{self, Scrolls as _, TextRoles as _, Tone};
use crate::shell::tr;

/// How long typed text waits to be kept: a write for every so much typing,
/// not one a letter. Leaving the video or closing Bardo does not wait.
pub(super) const KEEP_AFTER: Duration = Duration::from_secs(1);

/// The typed texts of the video in the fields.
#[derive(Default)]
pub(super) struct Unsaved {
    /// The video whose texts the fields hold.
    of: Option<VideoProjectId>,
    /// What is kept of each field, in the order of `TypedText::ALL`.
    kept: [Option<UnsavedText>; TypedText::ALL.len()],
    /// The saved script the edits started from.
    over: String,
    /// When what was typed since is kept.
    due: Option<Instant>,
    /// Whether the script as saved is shown over the edits made on an
    /// earlier one.
    comparing: bool,
    /// The edits kept were discarded: the page is not filled with them.
    discarded: bool,
}

fn index(field: TypedText) -> usize {
    field as usize
}

impl Unsaved {
    /// What was kept of `field` when the video opened, or since.
    pub(super) fn kept(&self, field: TypedText) -> Option<&UnsavedText> {
        self.kept[index(field)].as_ref()
    }

    /// Something was typed, or a field was filled.
    pub(super) fn touched(&mut self) {
        self.due.get_or_insert_with(|| Instant::now() + KEEP_AFTER);
    }

    pub(super) fn is_due(&self) -> bool {
        self.due.is_some_and(|due| due <= Instant::now())
    }
}

impl ProjectsScreen {
    /// What `field` holds that is not saved; `None` while the video has
    /// nothing there to type over, when what is kept stays as it is.
    fn unsaved_in(&self, field: TypedText, cx: &App) -> Option<Option<UnsavedText>> {
        let unsaved = match field {
            TypedText::Script => {
                self.loaded.as_ref()?;
                self.script_unsaved(cx).then(|| UnsavedText {
                    text: self.typed_script(cx),
                    over: self.unsaved.over.clone(),
                })
            }
            TypedText::ScriptNote => {
                self.view.as_ref()?.script.as_ref()?;
                let note = self.typed_script_note(cx);
                // One that was sent is with its job from there on (#854).
                let sent = self
                    .note_sent
                    .as_ref()
                    .is_some_and(|(_, sent)| *sent == note);
                (!note.is_empty() && !sent).then(|| UnsavedText {
                    text: note,
                    over: String::new(),
                })
            }
            TypedText::MusicPrompt => {
                let saved = self.music_loaded.as_ref()?;
                let text = self.music_editor.read(cx).value();
                (text.trim() != saved.trim()).then(|| UnsavedText {
                    text: text.to_string(),
                    over: saved.clone(),
                })
            }
        };
        Some(unsaved)
    }

    /// Keeps what is typed and not saved with its video, and lets go of
    /// what was saved or discarded. What could not be kept is said, and
    /// stays in its field.
    pub(super) fn keep_unsaved(&mut self, cx: &App) -> Option<Text> {
        self.unsaved.due = None;
        let id = self.unsaved.of?;
        if self.loaded.is_some() && !self.script_unsaved(cx) {
            self.unsaved.over = self.loaded.clone().unwrap_or_default();
            self.unsaved.comparing = false;
        }
        let mut failed = None;
        for field in TypedText::ALL {
            let Some(now) = self.unsaved_in(field, cx) else {
                continue;
            };
            let kept = &mut self.unsaved.kept[index(field)];
            if *kept == now {
                continue;
            }
            match self
                .bardo
                .read(cx)
                .keep_unsaved_text(id, field, now.as_ref())
            {
                // A video removed takes what was typed on it along.
                Ok(()) | Err(ScriptError::ProjectNotFound) => *kept = now,
                Err(error) => failed = Some(error.message()),
            }
        }
        if failed.is_some() {
            self.unsaved.touched();
        }
        failed
    }

    /// Discards the edits of the script: the page is to be filled with the
    /// one saved.
    pub(super) fn drop_script_edits(&mut self) {
        self.loaded = None;
        // What is kept of them goes once the page shows the saved one.
        self.unsaved.discarded = true;
    }

    /// Keeps the texts of the video in the fields, which is about to leave
    /// them.
    pub(super) fn leave_texts(&mut self, cx: &App) -> Option<Text> {
        let failed = self.keep_unsaved(cx);
        self.unsaved = Unsaved::default();
        self.loaded = None;
        self.music_loaded = None;
        failed
    }

    /// The fields are about to be filled for video `id`: what was kept of
    /// it is read. Nothing for the video already in them.
    pub(super) fn enter_texts(&mut self, id: Option<VideoProjectId>, cx: &App) {
        if self.unsaved.of == id {
            return;
        }
        if let Some(error) = self.leave_texts(cx) {
            self.error = Some(error);
        }
        self.unsaved.of = id;
        let Some(id) = id else {
            return;
        };
        for field in TypedText::ALL {
            match self.bardo.read(cx).unsaved_text(id, field) {
                Ok(kept) => self.unsaved.kept[index(field)] = kept,
                Err(error) => self.error = Some(error.message()),
            }
        }
    }

    /// The script saved is `stored`: the page shows it, unless there are
    /// edits not saved. Those stay, and `edits_on_earlier` says so when the
    /// script changed under them.
    pub(super) fn take_stored_script(
        &mut self,
        stored: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if stored == self.loaded {
            return;
        }
        let same = |text: &str| stored.as_ref().is_some_and(|new| new.trim() == text.trim());
        if stored.is_some() && self.script_unsaved(cx) && !same(&self.typed_script(cx)) {
            self.page.saved = stored.clone().unwrap_or_default();
            self.loaded = stored;
            self.unsaved.touched();
            return;
        }
        let discarded = std::mem::take(&mut self.unsaved.discarded);
        let kept = (self.loaded.is_none() && stored.is_some() && !discarded)
            .then(|| self.unsaved.kept(TypedText::Script).cloned())
            .flatten()
            .filter(|kept| !same(&kept.text));
        self.unsaved.over = stored.clone().unwrap_or_default();
        self.loaded = stored;
        self.show_script_text(window, cx);
        if let Some(kept) = kept {
            self.unsaved.over = kept.over;
            self.show_on_page(lined_script(&kept.text), window, cx);
        }
        self.unsaved.touched();
    }

    /// Whether the edits not saved were made on a script that another has
    /// replaced since.
    pub(super) fn edits_on_earlier(&self, cx: &App) -> bool {
        self.script_unsaved(cx)
            && self
                .loaded
                .as_ref()
                .is_some_and(|loaded| loaded.trim() != self.unsaved.over.trim())
    }

    /// Says that the page shows edits made on an earlier script, and shows
    /// the one saved to compare them with.
    pub(super) fn render_edits_on_earlier(&self, cx: &Context<Self>) -> Option<AnyElement> {
        if !self.edits_on_earlier(cx) {
            return None;
        }
        let bardo = self.bardo.read(cx);
        let comparing = self.unsaved.comparing;
        let label = match comparing {
            true => Text::ScriptSavedHide,
            false => Text::ScriptSavedShow,
        };
        let saved = comparing.then(|| {
            let saved = self.loaded.as_deref().unwrap_or_default();
            kit::well(cx)
                .id("script-as-saved")
                .debug_selector(|| "script-as-saved".into())
                .max_h(kit::scaled(260.))
                .scrolls_y()
                .text_reading()
                .child(SharedString::from(lined_script(saved).text))
        });
        Some(
            v_flex()
                .w_full()
                .gap_2()
                .debug_selector(|| "edits-on-earlier".into())
                .child(
                    h_flex()
                        .w_full()
                        .flex_wrap()
                        .gap_3()
                        .items_center()
                        .child(
                            kit::notice(Tone::Warning, tr(bardo, Text::ScriptEditsOnEarlier), cx)
                                .flex_1()
                                .min_w(kit::scaled(260.)),
                        )
                        .child(
                            div().debug_selector(|| "compare-script".into()).child(
                                kit::button(
                                    "compare-script",
                                    tr(bardo, label),
                                    kit::Rank::Secondary,
                                )
                                .on_click(cx.listener(
                                    |this, _: &ClickEvent, _, cx| {
                                        this.unsaved.comparing = !this.unsaved.comparing;
                                        cx.notify();
                                    },
                                )),
                            ),
                        ),
                )
                .children(saved)
                .into_any_element(),
        )
    }
}
