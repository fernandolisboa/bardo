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
    /// What could not be kept of videos no longer in the fields.
    held: Vec<(VideoProjectId, TypedText, Option<UnsavedText>)>,
}

fn index(field: TypedText) -> usize {
    field as usize
}

/// Whether nothing is left to keep: it was kept, or its video is gone and
/// took what was typed on it along.
fn kept(result: Result<(), ScriptError>) -> bool {
    matches!(result, Ok(()) | Err(ScriptError::ProjectNotFound))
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

    /// Whether something typed is only in memory.
    pub(super) fn holds_some(&self) -> bool {
        !self.held.is_empty()
    }

    fn let_go(&mut self, id: VideoProjectId, field: TypedText) {
        self.held
            .retain(|(of, held, _)| (*of, *held) != (id, field));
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
                self.music_unsaved(cx).then(|| UnsavedText {
                    text: self.music_editor.read(cx).value().to_string(),
                    over: saved.clone(),
                })
            }
        };
        Some(unsaved)
    }

    /// Keeps what is typed and not saved with its video, and lets go of
    /// what was saved or discarded. What could not be kept is said, and
    /// tried again in a while.
    pub(super) fn keep_unsaved(&mut self, cx: &App) {
        self.unsaved.due = None;
        if self.loaded.is_some() && !self.script_unsaved(cx) {
            self.edits_start_here();
        }
        // The older ones first: what is in the fields comes after them.
        let bardo = self.bardo.read(cx);
        self.unsaved.held.retain(|held| {
            let (id, field, text) = held;
            !kept(bardo.keep_unsaved_text(*id, *field, text.as_ref()))
        });
        for field in TypedText::ALL {
            if let Some((id, now)) = self.not_kept(field, cx)
                && kept(
                    self.bardo
                        .read(cx)
                        .keep_unsaved_text(id, field, now.as_ref()),
                )
            {
                self.unsaved.kept[index(field)] = now;
                self.unsaved.let_go(id, field);
            }
        }
        let failed = !self.unsaved.held.is_empty()
            || TypedText::ALL
                .into_iter()
                .any(|field| self.not_kept(field, cx).is_some());
        if failed {
            self.unsaved.touched();
            self.error = Some(Text::UnsavedNotKept);
        } else if self.error == Some(Text::UnsavedNotKept) {
            self.error = None;
        }
    }

    /// What `field` holds now, when that is not what is kept of it.
    fn not_kept(
        &self,
        field: TypedText,
        cx: &App,
    ) -> Option<(VideoProjectId, Option<UnsavedText>)> {
        let id = self.unsaved.of?;
        let now = self.unsaved_in(field, cx)?;
        (self.unsaved.kept[index(field)] != now).then_some((id, now))
    }

    /// Edits from now on are made on the script as saved.
    pub(super) fn edits_start_here(&mut self) {
        self.unsaved.over = self.loaded.clone().unwrap_or_default();
        self.unsaved.comparing = false;
    }

    /// Edits that were discarded are on the page again, made on `over`.
    pub(super) fn edits_are_back(&mut self, over: String) {
        self.unsaved.over = over;
    }

    /// Discards the edits of the script: the page is to be filled with the
    /// one saved. Undo brings them back while the video is open.
    pub(super) fn drop_script_edits(&mut self, cx: &App) {
        let text = self.editor.read(cx).value();
        self.page.discards(&text, self.unsaved.over.clone());
        self.loaded = None;
        // What is kept of them goes once the page shows the saved one.
        self.unsaved.discarded = true;
    }

    /// Keeps the texts of the video in the fields, which is about to leave
    /// them. What cannot be kept now is held until it can.
    pub(super) fn leave_texts(&mut self, cx: &App) {
        self.keep_unsaved(cx);
        for field in TypedText::ALL {
            if let Some((id, now)) = self.not_kept(field, cx) {
                self.unsaved.let_go(id, field);
                self.unsaved.held.push((id, field, now));
            }
        }
        self.unsaved = Unsaved {
            held: std::mem::take(&mut self.unsaved.held),
            due: self.unsaved.due,
            ..Unsaved::default()
        };
        self.loaded = None;
        self.music_loaded = None;
    }

    /// The fields are about to be filled for video `id`: what was kept of
    /// it is read. Nothing for the video already in them.
    pub(super) fn enter_texts(&mut self, id: Option<VideoProjectId>, cx: &App) {
        if self.unsaved.of == id {
            return;
        }
        self.leave_texts(cx);
        self.unsaved.of = id;
        let Some(id) = id else {
            return;
        };
        for field in TypedText::ALL {
            let mut held = self.unsaved.held.iter();
            let held = held.rfind(|(of, held, _)| (*of, *held) == (id, field));
            if let Some((_, _, text)) = held {
                self.unsaved.kept[index(field)] = text.clone();
                continue;
            }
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
        // Another script of the same video: what undo brings back stays.
        let replaced = self.loaded.is_some() && stored.is_some();
        self.unsaved.over = stored.clone().unwrap_or_default();
        self.loaded = stored;
        self.show_script_text(discarded || replaced, window, cx);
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
            let name = |text| div().text_caption().child(tr(bardo, text));
            v_flex()
                .w_full()
                .gap_2()
                .child(name(Text::ScriptSavedName))
                .child(
                    kit::well(cx)
                        .id("script-as-saved")
                        .debug_selector(|| "script-as-saved".into())
                        .max_h(kit::scaled(260.))
                        .scrolls_y()
                        .text_reading()
                        .child(SharedString::from(lined_script(saved).text)),
                )
                .child(name(Text::ScriptEditsName))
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
