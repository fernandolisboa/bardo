//! The archive and delete dialog (issue #336), shared by the project
//! switcher (a project) and the Videos screen (a video): what must be
//! cleared first, *Compress media* when archiving a project, and, when
//! deleting, where the folder goes, the name to type and *Delete
//! permanently*. The rules live in `bardo_app` (`removal_blocks`,
//! `archive_project`, `archive_video`, `delete_preview`, `deletion`); the
//! deletion itself runs off the UI thread.

use std::time::Duration;

use bardo_app::bardo_domain::{Disposal, RemovalBlock};
use bardo_app::{Bardo, DeletePreview, Removable, RemovalError, Text};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{Disableable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Entity, EventEmitter, FocusHandle, KeyDownEvent, SharedString,
    Subscription, Task, Window, div,
};

use crate::appearance::look;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::shell::tr;

const POLL_EVERY: Duration = Duration::from_millis(250);

/// What the dialog does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemovalMode {
    Archive,
    Delete,
}

/// The dialog closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemovalEvent {
    /// It was archived (or deleted): the screens re-read what they show.
    Done(RemovalMode),
    Cancelled,
}

pub struct RemovalPanel {
    bardo: Entity<Bardo>,
    target: Removable,
    mode: RemovalMode,
    /// The name shown in the title, and typed to delete.
    name: String,
    blocks: Vec<RemovalBlock>,
    /// The jobs as the blocks last saw them.
    revision: u64,
    /// For a delete: the folder, its size and where it goes.
    preview: Option<DeletePreview>,
    compress: bool,
    permanent: bool,
    typed: Entity<InputState>,
    /// Holds the keyboard while the dialog is open.
    focus: FocusHandle,
    error: Option<Text>,
    /// The deletion running in the background.
    running: Option<Task<()>>,
    _poll: Task<()>,
    _subscriptions: [Subscription; 2],
}

impl EventEmitter<RemovalEvent> for RemovalPanel {}

impl RemovalPanel {
    /// The dialog for `target`, named `name`.
    pub fn new(
        bardo: Entity<Bardo>,
        target: Removable,
        mode: RemovalMode,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let typed = cx.new(|cx| InputState::new(window, cx).placeholder(name.clone()));
        let subscription = cx.subscribe_in(
            &typed,
            window,
            |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    this.error = None;
                    // A dialog taller than its place opens on its title, with
                    // the name under it: it shows as it is typed.
                    kit::stepped();
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => this.confirm(window, cx),
                _ => {}
            },
        );
        let focus = cx.focus_handle();
        if mode == RemovalMode::Delete {
            typed.update(cx, |typed, cx| typed.focus(window, cx));
        }
        // The menu it was opened from may take the keyboard as it closes:
        // the dialog gets it back, and a delete starts on the name.
        let start = cx.on_focus(&focus, window, |this, window, cx| {
            if this.mode == RemovalMode::Delete {
                this.typed.update(cx, |typed, cx| typed.focus(window, cx));
            }
        });
        let poll = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL_EVERY).await;
                if this.update(cx, |this, cx| this.follow_jobs(cx)).is_err() {
                    break;
                }
            }
        });
        let mut panel = Self {
            revision: bardo.read(cx).jobs_revision(),
            bardo,
            target,
            mode,
            name,
            blocks: Vec::new(),
            preview: None,
            compress: false,
            permanent: false,
            typed,
            focus,
            error: None,
            running: None,
            _poll: poll,
            _subscriptions: [subscription, start],
        };
        panel.refresh(cx);
        panel
    }

    #[cfg(test)]
    pub fn typed_for_tests(&self, cx: &App) -> String {
        self.typed.read(cx).value().to_string()
    }

    /// A job it waits for ended, or one started: what blocks it is read
    /// again, not kept from when it opened.
    fn follow_jobs(&mut self, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        let revision = bardo.jobs_revision();
        if self.revision == revision || self.running.is_some() {
            return;
        }
        self.revision = revision;
        let Ok(blocks) = bardo.removal_blocks(self.target) else {
            return;
        };
        if blocks == self.blocks {
            return;
        }
        // What the job wrote is in the folder now: its size is read again.
        self.refresh(cx);
        cx.notify();
    }

    /// Reads again what blocks it and, for a delete, where its folder goes.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        match self.mode {
            RemovalMode::Archive => match bardo.removal_blocks(self.target) {
                Ok(blocks) => self.blocks = blocks,
                Err(error) => self.error = Some(error.message()),
            },
            RemovalMode::Delete => match bardo.delete_preview(self.target) {
                Ok(preview) => {
                    self.blocks = preview.blocks.clone();
                    self.name = preview.name.clone();
                    self.preview = Some(preview);
                }
                Err(error) => self.error = Some(error.message()),
            },
        }
    }

    fn failed(&mut self, error: RemovalError, cx: &mut Context<Self>) {
        match error {
            RemovalError::Blocked(blocks) => {
                self.blocks = blocks;
                self.error = None;
            }
            error => self.error = Some(error.message()),
        }
        cx.notify();
    }

    fn confirm(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if self.running.is_some() {
            return;
        }
        match self.mode {
            RemovalMode::Archive => self.archive(cx),
            RemovalMode::Delete => self.delete(cx),
        }
    }

    fn archive(&mut self, cx: &mut Context<Self>) {
        let (target, compress) = (self.target, self.compress);
        let archived = self.bardo.update(cx, |bardo, cx| {
            let archived = match target {
                Removable::Project(id) => bardo.archive_project(id, compress).map(|_| ()),
                Removable::Video(id) => bardo.archive_video(id),
            };
            cx.notify();
            archived
        });
        match archived {
            Ok(()) => cx.emit(RemovalEvent::Done(RemovalMode::Archive)),
            Err(error) => self.failed(error, cx),
        }
    }

    fn delete(&mut self, cx: &mut Context<Self>) {
        let typed = self.typed.read(cx).value().to_string();
        let (target, permanent) = (self.target, self.permanent);
        let deletion = self
            .bardo
            .update(cx, |bardo, _| bardo.deletion(target, &typed, permanent));
        let deletion = match deletion {
            Ok(deletion) => deletion,
            Err(error) => return self.failed(error, cx),
        };
        let bardo = self.bardo.clone();
        self.running = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { deletion.run() })
                .await;
            bardo.update(cx, |bardo, cx| {
                bardo.after_deletion();
                cx.notify();
            });
            let _ = this.update(cx, |this, cx| {
                this.running = None;
                match result {
                    Ok(()) => cx.emit(RemovalEvent::Done(RemovalMode::Delete)),
                    Err(error) => {
                        this.refresh(cx);
                        this.failed(error, cx);
                    }
                }
            });
        }));
        cx.notify();
    }

    fn title(&self, bardo: &Bardo) -> String {
        let text = match (self.mode, self.target) {
            (RemovalMode::Archive, Removable::Project(_)) => Text::ArchiveProjectTitle,
            (RemovalMode::Archive, Removable::Video(_)) => Text::ArchiveVideoTitle,
            (RemovalMode::Delete, Removable::Project(_)) => Text::DeleteProjectTitle,
            (RemovalMode::Delete, Removable::Video(_)) => Text::DeleteVideoTitle,
        };
        bardo.text_with(text, &[("name", &self.name)])
    }

    fn hint(&self, bardo: &Bardo) -> String {
        match (self.mode, self.target) {
            (RemovalMode::Archive, Removable::Project(_)) => {
                bardo.text(Text::ArchiveProjectHint).into_owned()
            }
            (RemovalMode::Archive, Removable::Video(_)) => {
                bardo.text(Text::ArchiveVideoHint).into_owned()
            }
            (RemovalMode::Delete, Removable::Project(_)) => {
                let (videos, connected, keys) = self
                    .preview
                    .as_ref()
                    .map(|preview| (preview.videos, preview.connected, preview.keys))
                    .unwrap_or_default();
                let hint = bardo.text_with(
                    Text::DeleteProjectHint,
                    &[
                        ("videos", &videos.to_string()),
                        ("connected", &connected.to_string()),
                    ],
                );
                if keys == 0 {
                    hint
                } else {
                    let keys =
                        bardo.text_with(Text::DeleteRemovesKeys, &[("n", &keys.to_string())]);
                    format!("{hint} {keys}")
                }
            }
            (RemovalMode::Delete, Removable::Video(id)) => {
                bardo.text(bardo.delete_video_hint(id)).into_owned()
            }
        }
    }

    /// Where the folder goes, said before the user confirms.
    fn folder_line(&self, bardo: &Bardo, cx: &App) -> Option<AnyElement> {
        let preview = self.preview.as_ref()?;
        let Some(folder) = &preview.folder else {
            return Some(
                kit::notice(Tone::Info, tr(bardo, Text::DeleteNoFolder), cx).into_any_element(),
            );
        };
        let (size, folder) = (bardo.size_text(preview.size), folder.display().to_string());
        let line = match preview.disposal {
            Disposal::Recycle if !self.permanent => kit::notice(
                Tone::Info,
                bardo.text_with(
                    Text::DeleteFolderRecycle,
                    &[("size", &size), ("folder", &folder)],
                ),
                cx,
            ),
            Disposal::Recycle => {
                kit::notice(Tone::Warning, tr(bardo, Text::DeletePermanentlyHint), cx)
            }
            Disposal::Permanent(reason) => kit::notice(
                Tone::Warning,
                bardo.text_with(
                    Text::DeleteFolderPermanent,
                    &[
                        ("size", &size),
                        ("folder", &folder),
                        ("reason", &bardo.text(Text::PermanentReasonText(reason))),
                    ],
                ),
                cx,
            ),
        };
        Some(line.into_any_element())
    }

    fn render_blocks(&self, bardo: &Bardo, cx: &App) -> Option<AnyElement> {
        if self.blocks.is_empty() {
            return None;
        }
        let t = look(cx).tokens;
        Some(
            v_flex()
                .gap_1()
                .child(kit::notice(
                    Tone::Warning,
                    tr(bardo, Text::RemovalBlocked),
                    cx,
                ))
                .children(self.blocks.iter().map(|block| {
                    div()
                        .pl_5()
                        .text_caption()
                        .text_color(t.text2)
                        .child(SharedString::from(format!(
                            "• {}",
                            bardo.text(Text::RemovalBlock(*block))
                        )))
                }))
                .into_any_element(),
        )
    }
}

impl Render for RemovalPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = look(cx).tokens;
        let bardo = self.bardo.read(cx);
        let running = self.running.is_some();
        let delete = self.mode == RemovalMode::Delete;
        let typed = self.typed.read(cx).value().to_string();
        let name_matches = bardo_app::bardo_domain::confirms_name(&typed, &self.name);
        let ready = self.blocks.is_empty() && !running && (!delete || name_matches);
        let compress = (self.mode == RemovalMode::Archive
            && matches!(self.target, Removable::Project(_)))
        .then(|| {
            v_flex()
                .gap_1()
                .child(
                    kit::checkbox(
                        "archive-compress",
                        tr(bardo, Text::ArchiveCompress),
                        self.compress,
                    )
                    .on_click(cx.listener(|this, checked: &bool, _, cx| {
                        this.compress = *checked;
                        cx.notify();
                    })),
                )
                .child(
                    div()
                        .pl_6()
                        .text_caption()
                        .text_color(t.text2)
                        .child(tr(bardo, Text::ArchiveCompressHint)),
                )
        });
        // Offered only when the folder would go to the bin.
        let permanent = self
            .preview
            .as_ref()
            .filter(|preview| preview.folder.is_some() && preview.disposal == Disposal::Recycle)
            .map(|_| {
                kit::checkbox(
                    "delete-permanently",
                    tr(bardo, Text::DeletePermanently),
                    self.permanent,
                )
                .on_click(cx.listener(|this, checked: &bool, _, cx| {
                    this.permanent = *checked;
                    cx.notify();
                }))
            });
        let name_field = delete.then(|| {
            kit::field(
                SharedString::from(bardo.text_with(Text::DeleteTypeName, &[("name", &self.name)])),
                None,
                kit::input(&self.typed).into_any_element(),
                None,
            )
        });
        let error = self
            .error
            .map(|error| kit::said(Tone::Danger, error, bardo, cx));
        let confirm_label = match (self.mode, running) {
            (RemovalMode::Archive, _) => tr(bardo, Text::ArchiveConfirm),
            (RemovalMode::Delete, false) => tr(bardo, Text::DeleteConfirm),
            (RemovalMode::Delete, true) => tr(bardo, Text::DeleteRunning),
        };
        // Deleting is a danger; archiving is the panel's pending decision.
        let rank: kit::Asked = if delete {
            kit::Rank::Danger.into()
        } else {
            kit::lead_if(ready, kit::Lead::Decision)
        };
        let confirm = kit::button("removal-confirm", confirm_label, rank)
            .loading(running)
            .disabled(!ready)
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.confirm(window, cx)));
        let on_keys = cx.listener(|this, event: &KeyDownEvent, _, cx| {
            if event.keystroke.key == "escape" && this.running.is_none() {
                cx.stop_propagation();
                cx.emit(RemovalEvent::Cancelled);
            }
        });
        let dialog =
            v_flex()
                .id("removal")
                .debug_selector(|| "removal".into())
                .key_context(kit::DIALOG_IN_POPOVER)
                .on_key_down(on_keys)
                .gap_3()
                .child(kit::section_heading(SharedString::from(self.title(bardo))))
                .child(
                    div()
                        .text_caption()
                        .text_color(t.text2)
                        .child(SharedString::from(self.hint(bardo))),
                )
                .children(self.render_blocks(bardo, cx))
                .children(compress)
                .children(self.folder_line(bardo, cx))
                .children(permanent)
                .children(name_field)
                .children(error)
                .child(
                    h_flex()
                        .gap_2()
                        .justify_end()
                        .child(
                            kit::button(
                                "removal-cancel",
                                tr(bardo, Text::ProjectFormCancel),
                                kit::Rank::Quiet,
                            )
                            .disabled(running)
                            .on_click(cx.listener(
                                |_, _: &ClickEvent, _, cx| cx.emit(RemovalEvent::Cancelled),
                            )),
                        )
                        .child(confirm),
                );
        if delete {
            kit::dialog(dialog, &self.focus)
        } else {
            kit::question(dialog, &self.focus, false)
        }
    }
}
