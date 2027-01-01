//! The notes typed for AI bridges and not sent (#1013). Each is kept with
//! the video under its cut, and is there again when the bridge of that cut
//! opens: after another cut, another video, another project or a restart.
//! One whose cut is gone is said over the timeline, to copy or discard.

use std::time::{Duration, Instant};

use bardo_app::bardo_domain::{ScenePlanId, Timeline, TypedText, UnsavedText, VideoProjectId};
use bardo_app::{Bardo, EditorView, Text};
use gpui_kit::component::{IconName, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, ClickEvent, ClipboardItem, Entity, Global, SharedString, div, px};

use super::tokens::*;
use super::{EditorScreen, color, icon, label, tool_button};
use crate::kit;
use crate::shell::tr;

/// How long after the first letter a note goes to the disk.
const KEEP_AFTER: Duration = Duration::from_secs(1);

struct Kept {
    field: TypedText,
    /// None once it was sent or discarded, until the disk knows.
    note: Option<String>,
    on_disk: bool,
}

/// What the disk refused of an editor that closed: the next one tries again.
#[derive(Default)]
struct Refused(Vec<(VideoProjectId, TypedText, Option<String>)>);

impl Global for Refused {}

pub(super) struct BridgeNotes {
    video: VideoProjectId,
    kept: Vec<Kept>,
    /// When what is not on the disk goes there.
    due: Option<Instant>,
    /// The disk refused the last one, or could not be read.
    refused: Option<Text>,
    /// The note left over that was copied last.
    copied: Option<TypedText>,
}

impl BridgeNotes {
    pub(super) fn read(video: VideoProjectId, bardo: &Bardo) -> Self {
        let (texts, refused) = match bardo.unsaved_texts(video) {
            Ok(texts) => (texts, None),
            Err(error) => (Vec::new(), Some(error.message())),
        };
        let kept = (texts.into_iter())
            .filter(|(field, _)| matches!(field, TypedText::Bridge(..)))
            .map(|(field, note)| Kept {
                field,
                note: Some(note.text),
                on_disk: true,
            })
            .collect();
        Self {
            video,
            kept,
            due: None,
            refused,
            copied: None,
        }
    }

    /// Takes in what the disk refused of this video before.
    pub(super) fn take_refused(&mut self, cx: &mut App) {
        let all = std::mem::take(&mut cx.default_global::<Refused>().0);
        let (ours, others) = all.into_iter().partition(|(of, ..)| *of == self.video);
        cx.default_global::<Refused>().0 = others;
        let ours: Vec<(VideoProjectId, TypedText, Option<String>)> = ours;
        for (_, field, note) in ours {
            self.set(field, note.as_deref());
        }
    }

    pub(super) fn of(&self, field: TypedText) -> Option<&str> {
        let kept = self.kept.iter().find(|kept| kept.field == field)?;
        kept.note.as_deref()
    }

    /// `note` is what is typed for `field` now; none once it was sent or
    /// discarded.
    pub(super) fn set(&mut self, field: TypedText, note: Option<&str>) {
        let note = note.filter(|note| !note.trim().is_empty());
        if self.of(field) == note {
            return;
        }
        self.kept.retain(|kept| kept.field != field);
        self.kept.push(Kept {
            field,
            note: note.map(str::to_owned),
            on_disk: false,
        });
        self.due.get_or_insert_with(|| Instant::now() + KEEP_AFTER);
    }

    /// Puts what is due on the disk. Whether what it says of the disk
    /// changed.
    pub(super) fn keep_due(&mut self, bardo: &Bardo) -> bool {
        if self.due.is_none_or(|due| Instant::now() < due) {
            return false;
        }
        let before = self.refused;
        self.keep(bardo);
        before != self.refused
    }

    pub(super) fn keep(&mut self, bardo: &Bardo) {
        if self.due.take().is_none() {
            return;
        }
        self.refused = None;
        for kept in self.kept.iter_mut().filter(|kept| !kept.on_disk) {
            let note = kept.note.as_ref().map(|note| UnsavedText {
                text: note.clone(),
                over: String::new(),
            });
            match bardo.keep_unsaved_text(self.video, kept.field, note.as_ref()) {
                Ok(()) => kept.on_disk = true,
                Err(_) => self.refused = Some(Text::UnsavedNotKept),
            }
        }
        self.kept
            .retain(|kept| kept.note.is_some() || !kept.on_disk);
        if self.refused.is_some() {
            self.due = Some(Instant::now() + KEEP_AFTER);
        }
    }

    /// The editor closes: what the disk still refuses waits for the next.
    pub(super) fn close(&mut self, bardo: &Entity<Bardo>, cx: &mut App) {
        self.keep(bardo.read(cx));
        let video = self.video;
        let refused = (self.kept.iter_mut()).filter(|kept| !kept.on_disk);
        let refused: Vec<_> = refused
            .map(|kept| {
                kept.on_disk = true;
                (video, kept.field, kept.note.clone())
            })
            .collect();
        if !refused.is_empty() {
            cx.default_global::<Refused>().0.extend(refused);
        }
        self.due = None;
    }

    pub(super) fn refused(&self) -> Option<Text> {
        self.refused
    }

    /// The notes whose cut is not in `timeline`, of `plan`.
    fn left_over(&self, plan: ScenePlanId, timeline: &Timeline) -> Vec<(TypedText, &str)> {
        (self.kept.iter())
            .filter_map(|kept| Some((kept.field, kept.note.as_deref()?)))
            .filter(|(field, _)| timeline.noted_cut(plan, *field).is_none())
            .collect()
    }
}

/// The plan and the timeline a note's cut is looked for in; none while the
/// video has no cut.
pub(super) fn cut_of(view: &EditorView) -> Option<(ScenePlanId, &Timeline)> {
    let plan = view.basis?.scene_plan()?;
    Some((plan, view.timeline.as_ref()?))
}

impl EditorScreen {
    /// The note that waits for the bridge over cut `index`, which is closed.
    pub(super) fn waiting_note(&self, view: &EditorView, index: usize) -> Option<&str> {
        let (plan, timeline) = cut_of(view)?;
        self.bridge_notes.of(timeline.bridge_note(plan, index)?)
    }

    /// The first note whose cut is gone, over the timeline, and how many
    /// there are: one at a time, not to take the preview's room, and all in
    /// one line where the preview has little (`tight`).
    pub(super) fn render_note_left_over(
        &self,
        view: &EditorView,
        tight: bool,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let (plan, timeline) = cut_of(view)?;
        let left = self.bridge_notes.left_over(plan, timeline);
        let &(field, note) = left.first()?;
        let bardo = self.bardo.read(cx);
        let button = |id: &'static str, text: Text| {
            tool_button(id, tr(bardo, text), true, false)
                .debug_selector(move || id.into())
                .border_1()
                .border_color(color(OUTLINE))
                .child(tr(bardo, text))
        };
        let note = SharedString::from(note.to_owned());
        let copied = note.to_string();
        let copy = match self.bridge_notes.copied == Some(field) {
            true => Text::EditorBridgeNoteCopied,
            false => Text::MetadataCopy,
        };
        let copy = button("bridge-note-copy", copy).on_click(cx.listener(
            move |this, _: &ClickEvent, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
                this.bridge_notes.copied = Some(field);
                cx.notify();
            },
        ));
        let discard = button("bridge-note-discard", Text::EditorBridgeDiscard).on_click(
            cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.bridge_notes.set(field, None);
                this.bridge_notes.keep(this.bardo.read(cx));
                cx.notify();
            }),
        );
        let whole = tr(bardo, Text::EditorBridgeNoteLeftOver);
        let said = match tight {
            true => tr(bardo, Text::EditorBridgeNoteLeftOverShort),
            false => whole.clone(),
        };
        let said: SharedString = match left.len() {
            1 => said,
            all => format!("{said} (1/{all})").into(),
        };
        let words = match tight {
            true => h_flex()
                .gap_2()
                .child(label(said, TEXT_2).flex_none())
                .child(
                    div()
                        .id("bridge-note-gone")
                        .debug_selector(|| "bridge-note-gone".into())
                        .flex_1()
                        .min_w_0()
                        .text_size(px(12.))
                        .text_color(color(TEXT))
                        .truncate()
                        .child(note.split_whitespace().collect::<Vec<_>>().join(" "))
                        .tooltip(kit::tip(format!("{whole}\n\n{note}"))),
                ),
            false => v_flex()
                .gap_1()
                .child(label(said, TEXT_2).whitespace_normal())
                .child(two_lines("bridge-note-gone", note.clone(), note, TEXT)),
        };
        Some(
            h_flex()
                .debug_selector(|| "bridge-note-left-over".into())
                .px_3()
                .py_1()
                .gap_2()
                .when(!tight, |line| line.py_1p5().items_start())
                .bg(color(RAISED))
                .border_b_1()
                .border_color(color(HAIRLINE))
                .child(icon(IconName::Info, TEXT_2))
                .child(words.flex_1().min_w_0())
                .child(h_flex().flex_none().gap_1().child(copy).child(discard))
                .into_any_element(),
        )
    }
}

/// `said`, cut after two lines, with `whole` as its tooltip.
pub(super) fn two_lines(
    id: &'static str,
    said: SharedString,
    whole: SharedString,
    tone: EditorColor,
) -> impl IntoElement {
    div()
        .id(id)
        .debug_selector(move || id.into())
        .text_size(px(12.))
        .text_color(color(tone))
        .line_clamp(2)
        .text_ellipsis()
        .child(said)
        .tooltip(kit::tip(whole))
}

#[cfg(test)]
mod tests;
