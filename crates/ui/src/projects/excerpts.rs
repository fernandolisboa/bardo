//! Excerpts for commentary at Render and Publish (#479): what a review
//! says of them, beside the reuse share, and *Save the record…*. A warning
//! leads to its excerpt in the editor; none of them blocks.

use bardo_app::bardo_domain::{CommentaryExcerptId, VideoProjectId};
use bardo_app::{Bardo, ExcerptsNotice, ExportView, KeptRecord, Text};
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, ClickEvent, SharedString, Task, div};

use super::{EditorAt, OpenEditor, ProjectsScreen};
use crate::appearance::look;
use crate::guide;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::shell::tr;

/// The excerpt record of a video being saved.
#[derive(Default)]
pub(super) struct RecordSaving {
    /// The save dialog, while open.
    dialog: Option<Task<()>>,
    /// *Save the record…* asks which file's, for this video.
    asking: Option<VideoProjectId>,
    /// What the last one said.
    said: Option<(VideoProjectId, Tone, Text)>,
}

impl ProjectsScreen {
    /// What a cut or a rendered file shows of other works, under `heading`:
    /// the measures on one line, then the warnings of each excerpt, as a link
    /// to it.
    pub(super) fn excerpts_notice(
        &self,
        id: &'static str,
        project: VideoProjectId,
        heading: Option<String>,
        notice: Option<&ExcerptsNotice>,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let notice = notice?;
        let bardo = self.bardo.read(cx);
        let open = |key: String, name: String, excerpt: Option<CommentaryExcerptId>| {
            kit::link(SharedString::from(key), name)
                .flex_none()
                .tooltip(tr(bardo, Text::ExcerptsOpen))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.pause_control();
                    cx.emit(OpenEditor {
                        project,
                        at: EditorAt::Excerpts(excerpt),
                    });
                }))
        };
        let review = bardo.excerpt_review(notice);
        let more = (review.more).map(|says| h_flex().child(open(format!("{id}-more"), says, None)));
        let warnings = (review.lines.into_iter().enumerate())
            .map(|(index, (of, says))| {
                let name = match of {
                    Some((number, _)) => {
                        bardo.text_with(Text::ExcerptNumber, &[("n", &number.to_string())])
                    }
                    None => bardo.text(Text::ExcerptsTitle).into_owned(),
                };
                let key = format!("{id}-warning-{index}");
                h_flex()
                    .gap_2()
                    .items_start()
                    .child(open(key, name, of.map(|(_, excerpt)| excerpt)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_caption()
                            .child(SharedString::from(says)),
                    )
            })
            .collect::<Vec<_>>();
        Some(
            v_flex()
                .gap_1()
                .children(heading.map(|heading| {
                    div()
                        .text_caption()
                        .font_semibold()
                        .child(SharedString::from(heading))
                }))
                .child(
                    h_flex()
                        .gap_1()
                        .items_center()
                        .child(
                            div()
                                .min_w_0()
                                .text_caption()
                                .child(SharedString::from(bardo.excerpts_line(notice))),
                        )
                        .child(guide::info(
                            bardo,
                            SharedString::from(format!("{id}-info")),
                            tr(bardo, Text::ExcerptsReviewHint),
                            guide::refs::EDITOR_EXCERPTS,
                        )),
                )
                .children(
                    (bardo.excerpt_warnings_count(notice))
                        .map(|count| h_flex().child(kit::chip(Tone::Warning, count, cx))),
                )
                .children(warnings)
                .children(more)
                .into_any_element(),
        )
    }

    /// The same for the files of an export, once for the networks whose
    /// files show the same.
    pub(super) fn export_excerpts(&self, view: &ExportView, cx: &Context<Self>) -> Vec<AnyElement> {
        let bardo = self.bardo.read(cx);
        const IDS: [&str; 5] = [
            "export-excerpts-1",
            "export-excerpts-2",
            "export-excerpts-3",
            "export-excerpts-4",
            "export-excerpts-5",
        ];
        let notices = view.excerpts();
        let several = notices.len() > 1;
        (notices.into_iter().zip(IDS))
            .filter_map(|((networks, notice), id)| {
                let heading = several.then(|| {
                    let names: Vec<String> = (networks.iter())
                        .map(|network| bardo.text(Text::NetworkName(*network)).into_owned())
                        .collect();
                    bardo.text_with(Text::ExcerptsOnNetworks, &[("networks", &names.join(", "))])
                });
                self.excerpts_notice(id, view.project, heading, Some(notice), cx)
            })
            .collect()
    }

    /// *Save the record…*, in a network's *Credits*: of the file posted or
    /// the last one rendered, asking which when they differ.
    pub(super) fn record_section(
        &self,
        video: VideoProjectId,
        records: &[&KeptRecord],
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let first = (*records.first()?).clone();
        let bardo = self.bardo.read(cx);
        let asking = self.record_saving.asking == Some(video) && records.len() > 1;
        let several = records.len() > 1;
        let save = kit::button(
            "excerpts-record",
            tr(bardo, Text::ExcerptsRecordSave),
            kit::Rank::Secondary,
        )
        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
            this.record_saving.said = None;
            if several {
                this.record_saving.asking = (!asking).then_some(video);
                cx.notify();
            } else {
                this.save_record(video, first.clone(), cx);
            }
        }));
        let choices = asking.then(|| {
            h_flex()
                .flex_wrap()
                .gap_x_3()
                .gap_y_1()
                .child(
                    div()
                        .min_w_0()
                        .text_caption()
                        .child(tr(bardo, Text::ExcerptsRecordWhich)),
                )
                .children(records.iter().enumerate().map(|(index, record)| {
                    let chosen = (*record).clone();
                    kit::link(
                        ("excerpts-record-of", index),
                        record_name(bardo, records, record),
                    )
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, _, cx| {
                            this.save_record(video, chosen.clone(), cx)
                        },
                    ))
                }))
        });
        let said = (self.record_saving.said)
            .filter(|(of, ..)| *of == video)
            .map(|(_, tone, text)| kit::notice(tone, tr(bardo, text), cx));
        Some(
            v_flex()
                .gap_1()
                .child(h_flex().child(save))
                .children(choices)
                .child(
                    div()
                        .text_caption()
                        .text_color(look(cx).tokens.text2)
                        .child(tr(bardo, Text::ExcerptsRecordSaveHint)),
                )
                .children(said)
                .into_any_element(),
        )
    }

    fn save_record(&mut self, video: VideoProjectId, record: KeptRecord, cx: &mut Context<Self>) {
        if self.record_saving.dialog.is_some() {
            return;
        }
        let name = self.bardo.read(cx).record_file_name(video, &record);
        let folder = bardo_app::persona_package_folder();
        let chosen = cx.prompt_for_new_path(&folder, Some(&name));
        self.record_saving.dialog = Some(cx.spawn(async move |this, cx| {
            let chosen = chosen.await;
            let _ = this.update(cx, |this, cx| {
                this.record_saving.dialog = None;
                let said = match chosen {
                    Ok(Ok(Some(path))) => {
                        match this.bardo.read(cx).save_record(video, &record, &path) {
                            Ok(()) => (Tone::Success, Text::ExcerptsRecordSaved),
                            Err(error) => {
                                tracing::warn!("an excerpt record was not saved: {error}");
                                (Tone::Danger, error.message())
                            }
                        }
                    }
                    // Cancelled.
                    Ok(Ok(None)) | Err(_) => return,
                    Ok(Err(_)) => (Tone::Danger, Text::FileDialogFailed),
                };
                this.record_saving.asking = None;
                this.record_saving.said = Some((video, said.0, said.1));
                cx.notify();
            });
        }));
        cx.notify();
    }
}

/// A file as *Save the record…* asks for it: its network and length, and
/// which one it is.
fn record_name(bardo: &Bardo, records: &[&KeptRecord], record: &KeptRecord) -> String {
    let text = match (records.len() > 1, record.posted) {
        (false, _) => Text::ExcerptsRecordOf,
        (true, true) => Text::ExcerptsRecordOfPosted,
        (true, false) => Text::ExcerptsRecordOfLast,
    };
    bardo.text_with(
        text,
        &[
            ("network", &bardo.text(Text::NetworkName(record.network))),
            ("length", &bardo.clock(record.length.as_secs())),
        ],
    )
}
