//! The Publish stage of the projects screen (#28): each network's post,
//! ready to upload by hand. Claude writes every network's title,
//! description and tags at once; the picked network opens in the
//! inspector, where the user edits them against the network's limits
//! (live counters, problems as sentences) and copies each field. Export
//! queues one job that writes a folder per network with the rendered file
//! and its metadata file; the stage follows it (progress, cancel, resume).
//! Writing the metadata again replaces edits, so it asks first when there
//! are any. Once the file is up, the user pastes the post's link (#29);
//! a YouTube post then shows its public numbers as syncs read them.

use crate::kit::Leading as _;
use std::rc::Rc;

use crate::kit::Checkbox;
use bardo_app::bardo_domain::{
    Cost, Job, JobState, Network, Placement, PostField, PostText, PublicationId, TagPlacement,
    TemplateKind, TypedText, UnseenKind, VideoFormat, VideoMetadataDraft, VideoProjectId,
    compose_with, fitting_chapters, text_length,
};
use bardo_app::{
    Bardo, BudgetConsent, Control, DraftNote, ExportBlock, ExportError, ExportSummary,
    ExportTarget, ExportView, GuidePlace, PostLack, PublicationError, SpendEstimate, Stage, Text,
    TourAnchor, UploadState, export_job_networks,
};
use bardo_app::{GuideRef, MetricsHelp};
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{Disableable as _, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, ClickEvent, ClipboardItem, SharedString, Window, div, point, px};

use super::{PostSaid, ProjectsScreen, PromptShown, clock, muted};
use crate::appearance::look;
use crate::empties;
use crate::icons::Lucide;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::parts::{
    Action, Collection, CollectionKind, EmptyState, Fact, Inspector, Notice, ScreenParts, Tile,
};
use crate::shell::tr;
use crate::spend::budget_question;
use crate::{guide, metrics};
use gpui_kit::component::IconName;

/// Whose post texts *Write again* writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Rewrite {
    /// Every network's, as the first writing does.
    All,
    One(Network),
}

/// The height of the thumbnail a network's post starts with, in px at 100%
/// interface size; an upright video's is taller.
const POST_PICTURE: f32 = 54.;
const POST_UPRIGHT: f32 = 80.;

fn is_running(job: Option<&Job>) -> bool {
    job.is_some_and(|job| job.state().is_active())
}

/// Tags as typed: separated by commas, new lines or a space before `#`
/// (`#space #nasa`); a `#` inside a word stays (`C#`).
/// The account a target posts as, `@handle`; a file target (no account,
/// #341, #360) says *File*.
fn target_handle(bardo: &Bardo, target: &ExportTarget) -> String {
    if target.file_only {
        bardo.text(Text::LooseFileTarget).into_owned()
    } else {
        format!("@{}", target.handle)
    }
}

pub(super) fn split_tags(text: &str) -> Vec<String> {
    text.replace(" #", ",")
        .split([',', '\n'])
        .map(str::trim)
        .filter(|tag| !tag.is_empty())
        .map(str::to_owned)
        .collect()
}

/// What writing every network's texts again is called: *all* only where
/// there is more than one.
fn rewrite_all(view: &ExportView) -> Text {
    match view.targets.len() {
        0 | 1 => Text::MetadataRegenerate,
        _ => Text::MetadataRegenerateAll,
    }
}

/// That Claude is writing the texts, the words beside their spinner on as
/// many lines as the room asks for.
fn writing_line(bardo: &Bardo, id: &'static str) -> gpui_kit::Div {
    h_flex()
        .max_w_full()
        .min_w_0()
        .gap_2()
        .items_center()
        .child(div().flex_none().child(Spinner::new().small()))
        .child(
            div()
                .min_w_0()
                .text_body()
                .child(tr(bardo, Text::MetadataRunning))
                .debug_selector(move || id.into()),
        )
}

fn one_estimate(view: &ExportView, network: Network) -> Option<&SpendEstimate> {
    (view.one_estimates.iter())
        .find(|(of, _)| *of == network)
        .map(|(_, estimate)| estimate)
}

/// A network's state at the Publish stage, as a chip.
fn state_chip(bardo: &Bardo, target: &ExportTarget, cx: &App) -> AnyElement {
    match target.block() {
        Some(ExportBlock::NoRender) => {
            kit::chip(Tone::Neutral, tr(bardo, Text::ExportStateNoRender), cx)
        }
        Some(ExportBlock::FileGone) => {
            kit::chip(Tone::Danger, tr(bardo, Text::ExportStateFileGone), cx)
        }
        Some(ExportBlock::NoMetadata) => {
            kit::chip(Tone::Neutral, tr(bardo, Text::ExportStateNoMetadata), cx)
        }
        Some(ExportBlock::Credits) => {
            kit::chip(Tone::Danger, tr(bardo, Text::ExportStateCredits), cx)
        }
        Some(ExportBlock::Problems) => kit::chip(
            Tone::Danger,
            bardo.text_with(
                Text::ExportStateProblems,
                &[("n", &target.problems.len().to_string())],
            ),
            cx,
        ),
        Some(ExportBlock::Rendering) => {
            kit::chip(Tone::Neutral, tr(bardo, Text::ExportStateRendering), cx)
        }
        None if target.render_outdated() => {
            kit::chip(Tone::Warning, tr(bardo, Text::ExportStateOutdated), cx)
        }
        None => kit::chip(Tone::Success, tr(bardo, Text::ExportStateReady), cx),
    }
    .into_any_element()
}

/// Where a network's last export stands.
fn last_state(target: &ExportTarget) -> Text {
    match (&target.last, target.last_current) {
        (None, _) => Text::ExportLastNone,
        (Some(_), true) => Text::ExportLastCurrent,
        (Some(_), false) => Text::ExportLastOutdated,
    }
}

/// A field's length against its limit, and whether it is over.
fn counter(bardo: &Bardo, n: usize, limit: usize) -> (String, bool) {
    let text = bardo.text_with(
        Text::MetadataCounter,
        &[("n", &n.to_string()), ("limit", &limit.to_string())],
    );
    (text, n > limit)
}

fn field_label(text: SharedString) -> gpui_kit::Div {
    div().text_caption().font_semibold().child(text)
}

/// How much of a post a network's row shows (characters): one over its
/// limit would push the other networks out of sight.
const ROW_TEXT: usize = 160;

/// The start of a post's `text`, for its network's row.
fn row_text(text: &str) -> String {
    let line = text.lines().next().unwrap_or_default();
    match line.char_indices().nth(ROW_TEXT) {
        Some((at, _)) => format!("{}…", line[..at].trim_end()),
        None => line.to_owned(),
    }
}

impl ProjectsScreen {
    /// Reads the project's Publish stage and fills the inspector's fields
    /// when the network shown or its stored metadata changed.
    pub(super) fn load_export(
        &mut self,
        id: VideoProjectId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let bardo = self.bardo.read(cx);
        let key = (
            id,
            bardo.latest_sync_job().map(|job| (job.id(), job.state())),
        );
        if self
            .post_retention
            .as_ref()
            .is_none_or(|(read, _)| *read != key)
        {
            let over = bardo.project_retention(id).ok().flatten();
            self.post_retention = Some((key, over));
        }
        match self.bardo.read(cx).export_view(id) {
            Ok(view) => {
                self.export_summary = Some(view.summary());
                self.export_view = Some(view);
                self.export_load_error = None;
            }
            Err(error) => {
                // The other stages still show; this one stays open (with
                // what was rendered) to say what failed.
                let rendered = self
                    .render_summary
                    .as_ref()
                    .map_or(0, |render| render.current + render.outdated + render.gone);
                self.export_summary = Some(ExportSummary {
                    rendered,
                    ..ExportSummary::default()
                });
                self.export_view = None;
                self.export_load_error = Some(error.message());
            }
        }
        // Nothing left to ask: a later change asks anew (#962).
        self.confirm_export &= self.chosen_outdated() > 0;
        let placeholder = tr(self.bardo.read(cx), Text::MetadataTagsPlaceholder);
        self.metadata_tags.update(cx, |input, cx| {
            input.set_placeholder(placeholder, window, cx)
        });
        let placeholder = tr(self.bardo.read(cx), Text::PublicationLinkPlaceholder);
        self.post_link.update(cx, |input, cx| {
            input.set_placeholder(placeholder, window, cx)
        });
        let placeholder = tr(self.bardo.read(cx), Text::ScheduleDatePlaceholder);
        self.schedule_date.update(cx, |input, cx| {
            input.set_placeholder(placeholder, window, cx)
        });
        let placeholder = tr(self.bardo.read(cx), Text::ScheduleTimePlaceholder);
        self.schedule_time.update(cx, |input, cx| {
            input.set_placeholder(placeholder, window, cx)
        });
        self.fill_metadata(window, cx);
        self.load_upload(cx);
        self.load_placements(id, window, cx);
        // What the posts show until a thumbnail is saved.
        let bardo = self.bardo.clone();
        self.post_picture = bardo.read(cx).video_picture(id);
        self.post_pictures.want(
            self.post_picture.clone(),
            &bardo,
            |this: &mut Self| &mut this.post_pictures,
            cx,
        );
    }

    /// The network in the inspector: the picked one, else the first.
    pub(super) fn shown_network<'a>(&self, view: &'a ExportView) -> Option<&'a ExportTarget> {
        view.targets
            .iter()
            .find(|target| Some(target.network) == self.selected_network)
            .or(view.targets.first())
    }

    /// Puts the shown network's stored metadata in the fields, unless they
    /// already hold it (typing stays across polls).
    fn fill_metadata(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.export_view.as_ref() else {
            return;
        };
        let Some(target) = self.shown_network(view) else {
            return;
        };
        let Some(metadata) = target.metadata.as_ref() else {
            if self.metadata_loaded.is_some() {
                self.put_away(|field| matches!(field, TypedText::Post(..)), cx);
                self.metadata_loaded = None;
            }
            return;
        };
        let stored = (target.network, metadata.draft());
        if self.metadata_loaded.as_ref() == Some(&stored) {
            return;
        }
        let (network, draft) = &stored;
        // Another network's took the place of the one in the fields, whose
        // account went: what is typed waits with it.
        if (self.metadata_loaded.as_ref()).is_some_and(|(of, _)| of != network) {
            self.put_away(|field| matches!(field, TypedText::Post(..)), cx);
        }
        let was = self.metadata_loaded.take();
        let was = was.filter(|(of, _)| of == network).map(|(_, was)| was);
        let was = was.as_ref();
        let field = |text| TypedText::Post(*network, text);
        // Each text by itself: one written again under the edits of another
        // is shown (#953).
        let typed = self.metadata_title.read(cx).value().to_string();
        let title = was.map(|was| was.title.as_str());
        if let Some(text) = (self.unsaved).fill(field(PostText::Title), &typed, title, &draft.title)
        {
            self.metadata_title
                .update(cx, |input, cx| input.set_value(text, window, cx));
        }
        let typed = self.metadata_description.read(cx).value().to_string();
        let description = was.map(|was| was.description.as_str());
        if let Some(text) = self.unsaved.fill(
            field(PostText::Description),
            &typed,
            description,
            &draft.description,
        ) {
            self.metadata_description
                .update(cx, |input, cx| input.set_value(text, window, cx));
        }
        let typed = self.metadata_tags.read(cx).value().to_string();
        let tags = was.map(|was| was.tags.join(", "));
        if let Some(text) = self.unsaved.fill(
            field(PostText::Tags),
            &typed,
            tags.as_deref(),
            &draft.tags.join(", "),
        ) {
            self.metadata_tags
                .update(cx, |input, cx| input.set_value(text, window, cx));
        }
        self.metadata_loaded = Some(stored);
    }

    /// The fields as the user typed them.
    pub(super) fn metadata_draft(&self, cx: &App) -> VideoMetadataDraft {
        VideoMetadataDraft {
            title: self.metadata_title.read(cx).value().to_string(),
            description: self.metadata_description.read(cx).value().to_string(),
            tags: split_tags(&self.metadata_tags.read(cx).value()),
        }
    }

    /// Whether the fields differ from the stored metadata.
    pub(super) fn metadata_dirty(&self, cx: &App) -> bool {
        self.metadata_loaded
            .as_ref()
            .is_some_and(|(_, stored)| *stored != self.metadata_draft(cx))
    }

    /// Picks `network` from the unseen list: its post from the top.
    pub(super) fn pick_post(
        &mut self,
        network: Network,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.publish_scroll.set_offset(point(px(0.), px(0.)));
        self.pick_network(network, window, cx);
    }

    /// Shows the card of what YouTube's post lacks (#856): over the networks
    /// where a narrow window lays the post there.
    pub(super) fn show_lacking(
        &mut self,
        lack: PostLack,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.pick_network(Network::YouTube, window, cx);
        self.led_to.forget();
        self.led_to.of(lack).set(true);
        crate::layout::show_in_inspector(bardo_app::Destination::Videos, cx);
        crate::layout::fold_attention(cx);
        cx.notify();
    }

    /// What a long video's YouTube post goes without, each with the way to
    /// its card. `at` tells the screen's own from the upload review's.
    pub(super) fn lacks_notices(
        &self,
        at: &'static str,
        lacks: &[PostLack],
        cx: &Context<Self>,
    ) -> Vec<Notice> {
        let bardo = self.bardo.read(cx);
        (lacks.iter().copied())
            .map(|lack| {
                let id = SharedString::from(format!("{at}-lacks-{lack:?}").to_lowercase());
                Notice::new(
                    id.clone(),
                    Tone::Warning,
                    tr(bardo, lack.short()),
                    tr(bardo, lack.text()),
                )
                .action(Action::on(
                    id,
                    tr(bardo, lack.go()),
                    kit::Rank::Quiet,
                    cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.show_lacking(lack, window, cx);
                    }),
                ))
            })
            .collect()
    }

    pub(super) fn pick_network(
        &mut self,
        network: Network,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.selected_network != Some(network) {
            // What is typed for the one left waits with it (#953).
            self.put_away(|field| matches!(field, TypedText::Post(..)), cx);
            self.selected_network = Some(network);
            self.metadata_loaded = None;
            // What was asked of the network left goes with it.
            self.confirm_metadata.take_if(|of| *of != Rewrite::All);
            self.metadata_ask.take_if(|(of, _)| *of != Rewrite::All);
            self.rewrite_error = None;
            self.export_notice = None;
            self.upload_draft = None;
            self.upload_error = None;
            self.reset_post(window, cx);
            self.fill_metadata(window, cx);
            self.load_upload(cx);
        }
        cx.notify();
    }

    /// Leaves the link field empty and drops what the last post action
    /// left open.
    pub(super) fn reset_post(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.post_editing = false;
        self.post_confirm_remove = false;
        self.post_confirm_replace = false;
        self.post_error = None;
        self.post_link
            .update(cx, |input, cx| input.set_value("", window, cx));
    }

    /// Links the pasted post to the shown network's export. Over an
    /// upload, it asks first (`replace` once the user confirmed).
    fn mark_posted(
        &mut self,
        network: Network,
        replace: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self.project else {
            return;
        };
        let link = self.post_link.read(cx).value().to_string();
        let bardo = self.bardo.read(cx);
        match bardo.mark_posted(id, network, &link, replace) {
            Ok(_) => {
                self.reset_post(window, cx);
                self.export_error = None;
                self.export_notice = Some(Text::PublicationSaved);
            }
            Err(PublicationError::ReplacesUpload) => {
                self.post_confirm_replace = true;
                self.post_error = None;
            }
            Err(PublicationError::Link(error)) => {
                self.post_error = Some(PostSaid::Link(
                    bardo.post_link_problem(error, network).into(),
                ));
            }
            Err(error) => self.post_error = Some(PostSaid::Refused(error.message())),
        }
        self.load(window, cx);
        cx.notify();
    }

    /// Opens the link field over a linked post, filled with its link.
    fn change_post(&mut self, url: String, window: &mut Window, cx: &mut Context<Self>) {
        self.post_editing = true;
        self.post_confirm_remove = false;
        self.post_error = None;
        self.post_link
            .update(cx, |input, cx| input.set_value(url, window, cx));
        cx.notify();
    }

    fn remove_post(
        &mut self,
        publication: PublicationId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match self.bardo.read(cx).remove_publication(publication) {
            Ok(()) => {
                self.reset_post(window, cx);
                self.export_notice = Some(Text::PublicationRemoved);
            }
            Err(error) => {
                self.post_confirm_remove = false;
                self.post_error = Some(PostSaid::Refused(error.message()));
            }
        }
        self.load(window, cx);
        cx.notify();
    }

    fn sync_metrics(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        self.post_error = bardo
            .sync_metrics()
            .err()
            .map(|error| PostSaid::Refused(error.message()));
        self.load(window, cx);
        cx.notify();
    }

    /// How many networks' texts hold the user's words, saved or being
    /// typed, that writing `of` again would replace.
    pub(super) fn edits_replaced(&self, view: &ExportView, of: Rewrite, cx: &App) -> usize {
        view.targets
            .iter()
            .filter(|target| of == Rewrite::All || of == Rewrite::One(target.network))
            .filter(|target| {
                self.post_texts_unsaved(target.network, cx)
                    || target.metadata.as_ref().is_some_and(|m| m.is_edited())
            })
            .count()
    }

    /// Writes the metadata, asking first when it would replace edits.
    pub(super) fn ask_generate_metadata(
        &mut self,
        of: Rewrite,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let edited =
            (self.export_view.as_ref()).is_some_and(|view| self.edits_replaced(view, of, cx) > 0);
        if edited || (of == Rewrite::All && self.ad_texts_edited()) {
            self.metadata_ask = None;
            self.confirm_metadata = Some(of);
            cx.notify();
        } else {
            self.generate_metadata(of, BudgetConsent::Ask, window, cx);
        }
    }

    fn generate_metadata(
        &mut self,
        of: Rewrite,
        consent: BudgetConsent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.confirm_metadata = None;
        self.metadata_ask = None;
        self.rewrite_error = None;
        self.export_notice = None;
        let Some(id) = self.project else {
            return;
        };
        let bardo = self.bardo.read(cx);
        let started = match of {
            Rewrite::All => bardo.generate_metadata(id, consent),
            Rewrite::One(network) => bardo.rewrite_metadata(id, network, consent),
        };
        let error = match started {
            Ok(_) => None,
            Err(ExportError::OverBudget(estimate)) => {
                self.metadata_ask = Some((of, estimate));
                None
            }
            Err(error) => Some(error.message()),
        };
        // Said where the button is: one network's is far from the top.
        (self.export_error, self.rewrite_error) = match of {
            Rewrite::All => (error, None),
            Rewrite::One(_) => (None, error),
        };
        self.load(window, cx);
        cx.notify();
    }

    fn save_metadata(&mut self, network: Network, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.project else {
            return;
        };
        let draft = self.metadata_draft(cx);
        match self.bardo.read(cx).edit_metadata(id, network, draft) {
            Ok(_) => {
                self.export_error = None;
                self.export_notice = Some(Text::MetadataSaved);
                // The fields are refilled with what was stored.
                self.metadata_loaded = None;
                self.review_what_was_saved(window, cx);
                cx.notify();
                return;
            }
            Err(error) => {
                self.export_error = Some(match error {
                    ExportError::Repository(_) => Text::MetadataNotSaved,
                    error => error.message(),
                });
                self.export_notice = None;
            }
        }
        self.load(window, cx);
        cx.notify();
    }

    fn revert_metadata(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.metadata_loaded = None;
        self.export_error = None;
        self.export_notice = None;
        self.fill_metadata(window, cx);
        cx.notify();
    }

    fn copy_text(&mut self, text: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.export_notice = Some(Text::MetadataCopied);
        cx.notify();
    }

    /// Copies a TikTok draft's caption, to paste in the app.
    fn copy_caption(&mut self, caption: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(caption));
        self.export_notice = Some(Text::UploadDraftCopied);
        cx.notify();
    }

    /// Whether `target` is in the export: as the user ticked it, else
    /// when its last export is missing or out of date.
    fn is_exported(&self, target: &ExportTarget) -> bool {
        self.export_choices
            .iter()
            .find(|(network, _)| *network == target.network)
            .map_or(!target.last_current, |(_, chosen)| *chosen)
    }

    /// The networks the export would write: the exportable ones chosen.
    pub(super) fn chosen_networks(&self) -> Vec<Network> {
        let Some(view) = self.export_view.as_ref() else {
            return Vec::new();
        };
        view.targets
            .iter()
            .filter(|target| target.can_export() && self.is_exported(target))
            .map(|target| target.network)
            .collect()
    }

    pub(super) fn toggle_network(
        &mut self,
        network: Network,
        include: bool,
        cx: &mut Context<Self>,
    ) {
        self.export_choices.retain(|(n, _)| *n != network);
        self.export_choices.push((network, include));
        self.confirm_export = false;
        cx.notify();
    }

    /// How many of the networks chosen would export a file that shows an
    /// earlier cut or preset (#962).
    fn chosen_outdated(&self) -> usize {
        let Some(view) = self.export_view.as_ref() else {
            return 0;
        };
        let chosen = self.chosen_networks();
        (view.targets.iter())
            .filter(|target| chosen.contains(&target.network) && target.render_outdated())
            .count()
    }

    /// Exports the networks chosen, or asks first when some of their files
    /// show an earlier cut.
    fn ask_export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.chosen_outdated() > 0 {
            self.confirm_export = true;
            cx.notify();
        } else {
            self.start_export(window, cx);
        }
    }

    fn start_export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.confirm_export = false;
        let Some(view) = self.export_view.as_ref() else {
            return;
        };
        let chosen = self.chosen_networks();
        let started = match &view.ad {
            // An ad goes with the items acknowledged on the stage.
            Some(_) => self
                .bardo
                .read(cx)
                .start_ad_export(view, &chosen, &self.ad_acknowledged),
            None => self.bardo.read(cx).start_export(view, &chosen),
        };
        match started {
            Ok(_) => {
                self.export_choices.clear();
                self.export_error = None;
                self.export_notice = None;
            }
            Err(error) => self.export_error = Some(error.message()),
        }
        self.load(window, cx);
        cx.notify();
    }

    fn export_job_action(&mut self, resume: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(job) = self
            .export_view
            .as_ref()
            .and_then(|v| v.export_job.as_ref())
        else {
            return;
        };
        let bardo = self.bardo.read(cx);
        let result = if resume {
            bardo.retry_job(job.id())
        } else {
            bardo.cancel_job(job.id())
        };
        if result.is_err() {
            self.export_error = Some(Text::ExportNotLoaded);
        }
        self.load(window, cx);
        cx.notify();
    }

    /// The Publish stage: figures, the toolbar, what happened, the
    /// networks, and the picked one's post.
    pub(super) fn export_parts(&self, parts: &mut ScreenParts, cx: &mut Context<Self>) {
        let Some(view) = self.export_view.as_ref() else {
            let bardo = self.bardo.read(cx);
            parts.notices.extend(
                self.export_load_error
                    .or(self.export_error)
                    .map(|error| kit::said(Tone::Danger, error, bardo, cx).into_any_element()),
            );
            return;
        };
        self.drawn.publish(|_| {});
        parts.toolbar = Some(self.export_toolbar(view, cx));
        parts.notices.extend(self.export_notices(view, cx));
        (parts.attention.notices).extend(self.export_warnings(view, cx));
        parts.collection = Some(self.export_targets(view, cx));
        if let Some(ad) = &view.ad {
            let writing = is_running(view.metadata_job.as_ref());
            parts.content.push(self.ad_review_card(ad, writing, cx));
            parts.content.extend(self.placement_card(cx));
            let bardo = self.bardo.read(cx);
            parts.notices.extend(
                self.placements_load_error()
                    .map(|error| kit::said(Tone::Danger, error, bardo, cx).into_any_element()),
            );
        }
        parts.inspector = self
            .shown_network(view)
            .map(|target| self.network_inspector(view, target, cx));
        parts.scroll = Some(self.publish_scroll.clone());
    }

    /// The help menu's sentences about the numbers of the post beside
    /// the networks (#555): what Performance says of the same figures,
    /// while the linked post shows them here.
    pub(super) fn post_help(&self, cx: &App) -> Vec<(SharedString, GuideRef)> {
        let shown = self
            .export_view
            .as_ref()
            .and_then(|view| self.shown_network(view))
            .filter(|target| !target.file_only);
        // While the link is being changed the post shows its state only.
        let Some(post) = shown
            .and_then(|target| target.posted.as_ref())
            .filter(|_| !self.post_editing)
        else {
            return Vec::new();
        };
        let drops = self
            .post_retention
            .as_ref()
            .and_then(|(_, over)| over.as_ref())
            .is_some_and(|over| over.publication == post.publication.id);
        metrics::explained(self.bardo.read(cx), &MetricsHelp::of(post, drops))
    }

    /// Where the networks stand, as one line of facts.
    fn export_facts(&self, view: &ExportView, cx: &App) -> Vec<Fact> {
        let bardo = self.bardo.read(cx);
        let summary = view.summary();
        let total = view.targets.len().to_string();
        let of =
            |text, n: usize| bardo.text_with(text, &[("n", &n.to_string()), ("total", &total)]);
        // Those that are there: a file that is gone says so in its row.
        let rendered = (view.targets.iter())
            .filter(|target| target.render.is_some() && !target.file_gone)
            .count();
        let edited = view
            .targets
            .iter()
            .any(|t| t.metadata.as_ref().is_some_and(|m| m.is_edited()));
        let texts = match view.generation() {
            None => Text::MetadataStateNone,
            Some(_) if edited => Text::MetadataStateEdited,
            Some(_) => Text::MetadataStateGenerated,
        };
        let mut facts = vec![
            Fact::new(of(Text::ExportFigureRendered, rendered)),
            Fact::new(tr(bardo, texts)),
            Fact::new(of(Text::ExportFigureExported, summary.exported)),
        ];
        if summary.outdated > 0 {
            let says = match summary.outdated {
                1 => Text::ExportFigureOutdatedOne,
                _ => Text::ExportFigureOutdated,
            };
            let mut outdated = Fact::new(of(says, summary.outdated));
            outdated.warns = true;
            facts.push(outdated);
        }
        let posted = view
            .targets
            .iter()
            .filter(|t| t.posted.as_ref().is_some_and(|p| p.publication.is_posted()))
            .count();
        if posted > 0 {
            facts.push(Fact::new(of(Text::PublicationFigure, posted)));
        }
        facts.extend(view.metadata_cost.map(|cost| {
            Fact::new(match cost {
                Cost::Unpriced => bardo.text(Text::MetadataCostUnpriced).into_owned(),
                cost => bardo.text_with(
                    Text::ExportFigureCost,
                    &[("amount", &bardo.money(cost.amount()))],
                ),
            })
        }));
        facts
    }

    /// What the stage does: write the metadata (or its spinner), how many
    /// networks are chosen, then export (or the running export's progress
    /// and cancel, or resume).
    fn export_toolbar(&self, view: &ExportView, cx: &mut Context<Self>) -> AnyElement {
        let chosen = self.chosen_networks().len();
        let exporting = is_running(view.export_job.as_ref());
        let writing = is_running(view.metadata_job.as_ref());
        let stopped = view.export_job.as_ref().is_some_and(|job| {
            matches!(job.state(), JobState::Failed | JobState::Cancelled) && job.can_retry()
        });
        let bardo = self.bardo.read(cx);
        let mut row = h_flex().gap_2().flex_wrap().items_center();
        if writing {
            row = row.child(writing_line(bardo, "metadata-running"));
        } else if !view.targets.is_empty() && self.confirm_metadata != Some(Rewrite::All) {
            let generated = view.generation().is_some();
            let template = view.template.number.to_string();
            let hint = bardo.text_with(Text::MetadataGenerateHint, &[("n", &template)]);
            let hint = if generated {
                format!("{} {hint}", bardo.text(Text::MetadataRegenerateHint))
            } else {
                hint
            };
            let button = kit::paid(
                "metadata-generate",
                tr(
                    bardo,
                    if generated {
                        rewrite_all(view)
                    } else {
                        Text::MetadataGenerate
                    },
                ),
                kit::Rank::Secondary,
                self.metadata_price(&view.estimate, cx),
            )
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                this.ask_generate_metadata(Rewrite::All, window, cx);
            }));
            row = row
                // The stage's next step is the export, in the toolbar.
                .child(button.mark(guide::info(
                    bardo,
                    "metadata-info",
                    hint.into(),
                    guide::refs::UPLOADING_METADATA,
                )));
        }
        // Exporting waits for a render, which rewrites the files it copies,
        // and for unsaved edits: it writes the stored metadata.
        let rendering = is_running(
            self.render_summary
                .as_ref()
                .and_then(|summary| summary.job.as_ref()),
        );
        let waits = if rendering {
            Some(Text::ExportWaitsRender)
        } else if self.posts_unsaved(cx) {
            Some(Text::ExportWaitsSave)
        } else {
            None
        };
        // While they are all being rendered none can go, and it says so.
        let writing =
            (view.targets.iter()).any(|target| target.block() == Some(ExportBlock::Rendering));
        if (writing || !view.exportable().is_empty()) && !exporting {
            let mut says = bardo.text_with(
                Text::ExportChosen,
                &[
                    ("n", &chosen.to_string()),
                    ("total", &view.targets.len().to_string()),
                ],
            );
            if let Some(waits) = waits {
                says = format!("{says} · {}", bardo.text(waits));
            }
            row = row.child(
                div()
                    .min_w_0()
                    .text_body()
                    .text_color(look(cx).tokens.text2)
                    .child(kit::dotted(says)),
            );
        }
        row = row.child(div().flex_1());
        if let Some(job) = view.export_job.as_ref().filter(|_| exporting) {
            let (done, total) = export_job_networks(job);
            return row
                .child(div().text_body().child(SharedString::from(bardo.text_with(
                    Text::ExportRunning,
                    &[
                        ("done", &(done + 1).min(total.max(1)).to_string()),
                        ("total", &total.to_string()),
                    ],
                ))))
                .child(div().w(kit::scaled(160.)).child(kit::progress(
                    "export-progress",
                    job.progress().permille() as f32 / 10.0,
                    None,
                    cx,
                )))
                .child(
                    kit::button(
                        "export-cancel",
                        tr(bardo, Text::CancelJob),
                        kit::Rank::Secondary,
                    )
                    .on_click(cx.listener(
                        |this, _: &ClickEvent, window, cx| {
                            this.export_job_action(false, window, cx);
                        },
                    )),
                )
                .into_any_element();
        }
        if stopped && !rendering {
            row = row.child(
                kit::button(
                    "export-resume",
                    tr(bardo, Text::RenderResume),
                    kit::Rank::Secondary,
                )
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.export_job_action(true, window, cx);
                })),
            );
        }
        // The question is asked: its own buttons answer it.
        let asked = self.confirm_export && self.chosen_outdated() > 0;
        if chosen > 0 && waits.is_none() && !asked {
            // An ad's items are acknowledged first, in its card below.
            let ad_left = view.ad.as_ref().map_or(0, |ad| self.ad_left(ad));
            if ad_left > 0 {
                row = row.child(
                    div()
                        .text_body()
                        .text_color(look(cx).tokens.text2)
                        .child(tr(bardo, Text::AdNotAcknowledged)),
                );
            }
            row = row.child(
                kit::button(
                    "export-start",
                    SharedString::from(
                        bardo.text_with(Text::ExportStart, &[("n", &chosen.to_string())]),
                    ),
                    kit::lead_if(!(ad_left > 0), kit::Lead::NextStep),
                )
                .disabled(ad_left > 0)
                .debug_selector(|| "export-start".into())
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.ask_export(window, cx);
                })),
            );
        }
        row.into_any_element()
    }

    /// What happened (an error, a saved edit, a stopped job), the
    /// questions before writing again, and the disclosure reminder.
    fn export_notices(&self, view: &ExportView, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut notices = Vec::new();
        // One network's are asked beside its texts.
        notices.extend(self.rewrite_questions(view, Rewrite::All, cx));
        notices.extend(self.export_question(view, cx));
        let bardo = self.bardo.read(cx);
        if let Some(notice) = self.export_notice {
            notices.push(kit::said(Tone::Success, notice, bardo, cx).into_any_element());
        }
        if let Some(error) = self.export_error {
            notices.push(kit::said(Tone::Danger, error, bardo, cx).into_any_element());
        }
        if view.generation().is_none()
            && !view.targets.is_empty()
            && !is_running(view.metadata_job.as_ref())
        {
            notices.push(muted(cx, tr(bardo, Text::MetadataEmpty)));
        }
        notices
    }

    /// Asks before files that show an earlier cut are exported (#962): how
    /// many of those chosen do. Not while the export waits for something:
    /// its button is not there either.
    fn export_question(&self, view: &ExportView, cx: &mut Context<Self>) -> Option<AnyElement> {
        let outdated = self.chosen_outdated();
        let rendering = is_running(self.render_summary.as_ref().and_then(|s| s.job.as_ref()));
        if !self.confirm_export
            || outdated == 0
            || rendering
            || is_running(view.export_job.as_ref())
            || self.posts_unsaved(cx)
        {
            return None;
        }
        let bardo = self.bardo.read(cx);
        let t = look(cx).tokens;
        let chosen = self.chosen_networks().len();
        let of = |one, many| Text::counted(chosen, one, many);
        let title = of(Text::ExportConfirmTitleOne, Text::ExportConfirmTitle);
        let body = of(Text::ExportConfirmBodyOne, Text::ExportConfirmBody);
        let (n, outdated) = (chosen.to_string(), outdated.to_string());
        let said =
            |text| SharedString::from(bardo.text_with(text, &[("n", &n), ("outdated", &outdated)]));
        let ad_left = view.ad.as_ref().is_some_and(|ad| self.ad_left(ad) > 0);
        Some(
            kit::card(cx)
                .p_4()
                .gap_2()
                .border_color(t.accent_edge)
                .debug_selector(|| "export-question".into())
                .child(
                    div()
                        .text_heading()
                        .font_semibold()
                        .child(kit::dotted(said(title))),
                )
                .child(div().text_body().text_color(t.text2).child(said(body)))
                .child(
                    kit::buttons()
                        .justify_end()
                        .child(
                            kit::button(
                                "export-confirm-back",
                                tr(bardo, Text::RenderConfirmBack),
                                kit::Rank::Quiet,
                            )
                            .on_click(cx.listener(
                                |this, _: &ClickEvent, _, cx| {
                                    this.confirm_export = false;
                                    cx.notify();
                                },
                            )),
                        )
                        .child(
                            kit::button(
                                "export-confirm",
                                tr(bardo, Text::ExportConfirm),
                                kit::lead_if(!ad_left, kit::Lead::Decision),
                            )
                            .disabled(ad_left)
                            .debug_selector(|| "export-confirm".into())
                            .on_click(cx.listener(
                                |this, _: &ClickEvent, window, cx| {
                                    this.start_export(window, cx);
                                },
                            )),
                        ),
                )
                .into_any_element(),
        )
    }

    /// The networks whose rendered file is gone, with the way to render
    /// them again (#962).
    fn gone_notice(&self, view: &ExportView, cx: &Context<Self>) -> Option<Notice> {
        let gone: Vec<&ExportTarget> = (view.targets.iter())
            .filter(|target| target.misses_file())
            .collect();
        let first = gone.first()?.account;
        let bardo = self.bardo.read(cx);
        let networks = (gone.iter())
            .map(|target| bardo.text(Text::NetworkName(target.network)).into_owned())
            .collect::<Vec<_>>()
            .join(", ");
        let says = Text::counted(
            gone.len(),
            Text::ExportGoneNoticeOne,
            Text::ExportGoneNotice,
        );
        Some(
            Notice::new(
                "export-file-gone",
                Tone::Danger,
                bardo.text_with(Text::AttentionFileGone, &[("n", &gone.len().to_string())]),
                bardo.text_with(says, &[("networks", &networks)]),
            )
            .action(Action::on(
                "export-file-gone",
                tr(bardo, Text::EmptyOpenRender),
                kit::Rank::Quiet,
                cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.show_render_target(first, window, cx);
                }),
            )),
        )
    }

    /// What the exports and the posts warn of, for the attention line
    /// (#899): what a run ahead left unseen, a job that stopped, and what
    /// the files and the texts say of themselves. None holds an export.
    fn export_warnings(&self, view: &ExportView, cx: &mut Context<Self>) -> Vec<Notice> {
        let unseen = self
            .run_ahead
            .update(cx, |panel, cx| panel.unseen_notice("export-unseen", cx));
        let bardo = self.bardo.read(cx);
        let mut notices: Vec<Notice> = unseen.into_iter().collect();
        if let Some(job) =
            (view.metadata_job.as_ref()).filter(|job| job.state() == JobState::Failed)
        {
            notices.push(Notice::failed(
                "metadata-failure",
                tr(bardo, Text::MetadataStopped),
                job.failure(),
                bardo,
            ));
        }
        match view.export_job.as_ref().map(|job| (job.state(), job)) {
            Some((JobState::Failed, job)) => notices.push(Notice::failed(
                "export-failure",
                tr(bardo, Text::ExportStopped),
                job.failure(),
                bardo,
            )),
            Some((JobState::Cancelled, _)) => notices.push(Notice::new(
                "export-cancelled",
                Tone::Warning,
                tr(bardo, Text::AttentionExportCancelled),
                tr(bardo, Text::ExportCancelled),
            )),
            _ => {}
        }
        notices.extend(self.gone_notice(view, cx));
        notices.extend(self.lacks_notices("export", view.lacks_to_say(), cx));
        if view.voice_disclosure {
            notices.push(Notice::new(
                "voice-disclosure",
                Tone::Warning,
                tr(bardo, Text::AttentionVoice),
                tr(bardo, Text::DisclosureNotice),
            ));
        }
        notices.extend(super::found_scenes::synthetic_reasons(
            bardo,
            &view.synthetic_reasons,
        ));
        notices.extend(super::found_scenes::reuse_notice(
            bardo,
            view.reuse.as_ref(),
        ));
        notices.extend(self.export_excerpts(view, cx));
        notices.extend(self.variety_notice("export-variety", view.variety.as_ref(), cx));
        notices.extend(self.open_post_notes(cx));
        notices
    }

    /// What writing `of` again asks before it starts: about the edits it
    /// replaces, then about a budget it passes.
    fn rewrite_questions(
        &self,
        view: &ExportView,
        of: Rewrite,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut asked = Vec::new();
        if self.confirm_metadata == Some(of) {
            asked.push(self.metadata_confirm(view, of, cx));
        }
        if let Some((_, estimate)) = self.metadata_ask.as_ref().filter(|(asks, _)| *asks == of) {
            asked.push(budget_question(
                "metadata-budget",
                self.bardo.read(cx),
                estimate,
                cx,
                cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.generate_metadata(of, BudgetConsent::Confirmed, window, cx)
                }),
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.metadata_ask = None;
                    cx.notify();
                }),
            ));
        }
        asked
    }

    /// Asks before writing again replaces the user's edits.
    fn metadata_confirm(
        &self,
        view: &ExportView,
        of: Rewrite,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let edited = self.edits_replaced(view, of, cx).to_string();
        let bardo = self.bardo.read(cx);
        let (title, body, label, estimate) = match of {
            Rewrite::All => (
                Text::MetadataConfirmTitle,
                Text::MetadataConfirmBody,
                rewrite_all(view),
                Some(&view.estimate),
            ),
            Rewrite::One(network) => (
                Text::MetadataConfirmOneTitle,
                Text::MetadataConfirmOneBody,
                Text::MetadataRegenerateOne,
                one_estimate(view, network),
            ),
        };
        let t = look(cx).tokens;
        kit::card(cx)
            .p_4()
            .gap_2()
            .border_color(t.accent_edge)
            .child(div().text_heading().font_semibold().child(tr(bardo, title)))
            .child(
                div()
                    .text_body()
                    .text_color(t.text2)
                    .child(SharedString::from(bardo.text_with(body, &[("n", &edited)]))),
            )
            .children((of == Rewrite::All && self.ad_texts_edited()).then(|| {
                div()
                    .text_body()
                    .text_color(t.text2)
                    .child(tr(bardo, Text::PlacementTextsReplaced))
            }))
            .child(
                kit::buttons()
                    .justify_end()
                    .child(
                        kit::button(
                            "metadata-confirm-back",
                            tr(bardo, Text::RenderConfirmBack),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| {
                                this.confirm_metadata = None;
                                cx.notify();
                            },
                        )),
                    )
                    .child(
                        kit::paid(
                            "metadata-confirm",
                            tr(bardo, label),
                            kit::Lead::Decision,
                            estimate.and_then(|estimate| self.metadata_price(estimate, cx)),
                        )
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| {
                                this.generate_metadata(of, BudgetConsent::Ask, window, cx);
                            },
                        )),
                    ),
            )
            .into_any_element()
    }

    fn can_pick(view: &ExportView, target: &ExportTarget) -> bool {
        target.can_export() && !is_running(view.export_job.as_ref())
    }

    fn export_box(
        &self,
        id: impl Into<gpui_kit::ElementId>,
        target: &ExportTarget,
        cx: &mut Context<Self>,
    ) -> Checkbox {
        let screen = cx.entity().downgrade();
        let network = target.network;
        kit::checkbox_alone(id, self.is_exported(target)).on_click(move |checked: &bool, _, cx| {
            let include = *checked;
            let _ = screen.update(cx, |this, cx| this.toggle_network(network, include, cx));
        })
    }

    /// Every network as a row: its name and handle, the post's title or
    /// caption, its state and its last export.
    fn export_targets(&self, view: &ExportView, cx: &mut Context<Self>) -> Collection {
        let shown = self.shown_network(view).map(|target| target.network);
        let mut collection = Collection::new(CollectionKind::List, "export-targets");
        let mut tiles = Vec::new();
        for target in &view.targets {
            let network = target.network;
            let include = Self::can_pick(view, target)
                .then(|| self.export_box(("export-include", tiles.len()), target, cx));
            let bardo = self.bardo.read(cx);
            let mut tile = Tile::new(
                ("export-target", tiles.len()),
                Rc::new(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.pick_network(network, window, cx);
                })),
            );
            let line = target.metadata.as_ref().map(|metadata| {
                let text = if network.metadata_rules().title.is_some() {
                    metadata.title()
                } else {
                    metadata.description()
                };
                row_text(text)
            });
            tile.selected = shown == Some(network);
            tile.title = Some(tr(bardo, Text::NetworkName(network)));
            let handle = target_handle(bardo, target);
            tile.text = Some(SharedString::from(match line {
                Some(line) if !line.is_empty() => format!("{handle} · {line}"),
                _ => handle,
            }));
            // Once posted, the post says more than the export.
            let upload = target
                .posted
                .as_ref()
                .and_then(|post| bardo.upload_state(&post.publication))
                .filter(|state| !matches!(state, UploadState::Published));
            tile.time = Some(match target.posted.as_ref() {
                Some(_) if upload.is_some() => {
                    metrics::upload_label(bardo, upload.as_ref().expect("checked"))
                }
                Some(post) => match (post.engaged_views(), post.latest()) {
                    (Some(engaged), _) => SharedString::from(bardo.text_with(
                        Text::counted(
                            engaged,
                            Text::PublicationTileEngagedOne,
                            Text::PublicationTileEngaged,
                        ),
                        &[("views", &bardo.compact_count(engaged))],
                    )),
                    (None, Some(latest)) => SharedString::from(bardo.text_with(
                        Text::counted(
                            latest.views,
                            Text::PublicationTileViewsOne,
                            Text::PublicationTileViews,
                        ),
                        &[("views", &bardo.compact_count(latest.views))],
                    )),
                    (None, None) => tr(bardo, Text::PublicationPosted),
                },
                None => tr(bardo, last_state(target)),
            });
            tile.status = Some(state_chip(bardo, target, cx));
            tile.unseen = self
                .run_ahead
                .read(cx)
                .unseen()
                .items
                .iter()
                .any(|item| item.thing.kind == UnseenKind::PostText(network))
                .then(|| tr(bardo, Text::UnseenLabel));
            // Edits not saved come first: the row's text is the saved one.
            if self.network_unsaved(network, cx) {
                tile.time = Some(tr(bardo, Text::ScriptUnsaved));
                tile.time_warns = true;
                tile.attention = true;
            }
            // The text is what is unseen, not the export the last line says.
            tile.unseen_by_title = true;
            tile.marks = include
                .map(IntoElement::into_any_element)
                .into_iter()
                .collect();
            tile.attention |= target.last.is_some() && !target.last_current;
            tile.failed = target.misses_file()
                || matches!(
                    target.block(),
                    Some(ExportBlock::Problems | ExportBlock::Credits)
                );
            tiles.push(tile);
        }
        let bardo = self.bardo.read(cx);
        collection.controls = vec![
            v_flex()
                .w_full()
                .min_w_0()
                .gap_1()
                .child(
                    div()
                        .text_caption()
                        .font_semibold()
                        .text_color(look(cx).tokens.text2)
                        .child(tr(bardo, Text::ExportTargets)),
                )
                .when(!view.targets.is_empty(), |column| {
                    column.child(
                        div()
                            .min_w_0()
                            .child(kit::facts(&self.export_facts(view, cx), cx))
                            .debug_selector(|| "export-facts".into()),
                    )
                })
                .into_any_element(),
        ];
        if tiles.is_empty() {
            collection.empty = Some(empties::page(
                EmptyState::new(Lucide::Share2, tr(bardo, Text::EmptyExport))
                    .why(tr(bardo, Text::EmptyExportWhy))
                    .action(empties::open(
                        bardo,
                        Text::EmptyOpenRender,
                        GuidePlace::Stage(Stage::Render),
                    )),
                cx,
            ));
        }
        collection.tiles = tiles;
        collection.open_by_key(&self.target_keys, self.bardo.read(cx));
        collection
    }

    /// A field's label with its counter and a copy button beside it.
    fn post_field(
        &self,
        id: &'static str,
        label: Text,
        counter: Option<(String, bool)>,
        copy: Option<String>,
        control: AnyElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let t = look(cx).tokens;
        let counter = counter.map(|(text, over)| {
            div()
                .text_caption()
                .text_color(if over { Tone::Danger.ink(cx) } else { t.text2 })
                .child(SharedString::from(text))
        });
        let copy = copy.filter(|text| !text.is_empty()).map(|text| {
            kit::button(id, tr(bardo, Text::MetadataCopy), kit::Rank::Quiet).on_click(cx.listener(
                move |this, _: &ClickEvent, _, cx| {
                    this.copy_text(text.clone(), cx);
                },
            ))
        });
        v_flex()
            .gap_1()
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(field_label(tr(bardo, label)))
                    .child(div().flex_1())
                    .children(counter)
                    .children(copy),
            )
            .child(control)
            .into_any_element()
    }

    /// The titles written beside the one in the field (#861), each a click
    /// away from it: `current` is what the field says. A long video's can
    /// be copied too, for a title test in YouTube Studio.
    fn other_titles(
        &self,
        view: &ExportView,
        target: &ExportTarget,
        current: &str,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let titles = target.metadata.as_ref()?.titles();
        if titles.is_empty() {
            return None;
        }
        let bardo = self.bardo.read(cx);
        let rows: Vec<AnyElement> = titles
            .iter()
            .enumerate()
            .filter(|(_, title)| *title != current)
            .map(|(at, title)| {
                let (used, copied) = (title.clone(), title.clone());
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_body()
                            .child(SharedString::from(title.clone())),
                    )
                    .child(
                        kit::button(
                            ("use-title", at),
                            tr(bardo, Text::MetadataUseTitle),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| {
                                this.use_title(used.clone(), window, cx);
                            },
                        )),
                    )
                    .children(view.long.then(|| {
                        kit::icon_button(
                            ("copy-title", at),
                            IconName::Copy,
                            tr(bardo, Text::MetadataCopy),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, _, cx| {
                                this.copy_text(copied.clone(), cx);
                            },
                        ))
                    }))
                    .into_any_element()
            })
            .collect();
        Some(
            v_flex()
                .gap_2()
                .child(field_label(tr(bardo, Text::MetadataOtherTitles)))
                .children(rows)
                .children(view.long.then(|| {
                    guide::note(
                        bardo,
                        "titles-test-more",
                        tr(bardo, Text::MetadataTitlesTest),
                        guide::refs::UPLOADING_TITLES,
                        cx,
                    )
                }))
                .into_any_element(),
        )
    }

    /// Puts `title` in the field, for the user to save as an edit of
    /// theirs.
    pub(super) fn use_title(&mut self, title: String, window: &mut Window, cx: &mut Context<Self>) {
        self.export_notice = None;
        self.metadata_title
            .update(cx, |input, cx| input.set_value(title, window, cx));
        self.unsaved.touched();
        cx.notify();
    }

    /// The post as the network's own list first shows it: its picture, its
    /// title (its caption, where there is no title) cut where a phone cuts
    /// it, as typed so far, and the account.
    fn post_head(
        &self,
        view: &ExportView,
        target: &ExportTarget,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let network = target.network;
        let short = !view.long;
        let shown = target.metadata.is_some().then(|| {
            let draft = self.metadata_draft(cx);
            let text = if network.metadata_rules().title.is_some() {
                draft.title
            } else {
                draft.description
            };
            network.as_first_shown(short, &text).0
        });
        let format = if view.long {
            VideoFormat::Long
        } else {
            VideoFormat::Short
        };
        let mut picture = self
            .post_pictures
            .miniature(self.post_picture.as_ref(), format);
        // A thumbnail goes with a long video's YouTube post alone.
        if target.thumbnail.is_some()
            && let Some(saved) = self
                .thumbnail
                .as_ref()
                .and_then(|view| view.picture.clone())
        {
            picture.picture = Some(saved);
        }
        let bardo = self.bardo.read(cx);
        let cut = network.shown_before_cut(short).map(|shown| {
            guide::info(
                bardo,
                "post-head-info",
                bardo
                    .text_with(
                        Text::PostHeadCut,
                        &[
                            ("n", &shown.to_string()),
                            ("network", &bardo.text(Text::NetworkName(network))),
                        ],
                    )
                    .into(),
                guide::refs::UPLOADING_NETWORKS,
            )
        });
        h_flex()
            .id("post-head")
            .role(gpui_kit::Role::Group)
            .aria_label(tr(bardo, Text::PostHead))
            .w_full()
            .min_w_0()
            .gap_3()
            .items_start()
            .child(kit::miniature_in_shape(
                &picture,
                POST_PICTURE,
                POST_UPRIGHT,
                cx,
            ))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .children(shown.filter(|text| !text.is_empty()).map(|text| {
                        div()
                            .min_w_0()
                            .text_body()
                            .font_semibold()
                            .child(SharedString::from(text))
                            .debug_selector(|| "post-head-title".into())
                    }))
                    .child(
                        h_flex()
                            .min_w_0()
                            .gap_1()
                            .items_center()
                            .child(
                                div()
                                    .min_w_0()
                                    .text_caption()
                                    .text_color(look(cx).tokens.text2)
                                    .child(SharedString::from(target_handle(bardo, target))),
                            )
                            .children(cut.filter(|_| target.metadata.is_some())),
                    ),
            )
            .into_any_element()
    }

    /// *Write this one again*, where several networks have texts: what it
    /// asks first stands in its place, and so does the word that Claude is
    /// writing them. While another network's are written it is held.
    fn write_one_again(
        &self,
        view: &ExportView,
        network: Network,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let Some(estimate) = one_estimate(view, network) else {
            return Vec::new();
        };
        let of = Rewrite::One(network);
        let running = is_running(view.metadata_job.as_ref());
        if !running {
            let asked = self.rewrite_questions(view, of, cx);
            if !asked.is_empty() {
                return asked;
            }
        }
        let bardo = self.bardo.read(cx);
        if view.writing.contains(&network) {
            return vec![
                // One box over the whole column, so the line knows where to
                // break.
                div()
                    .w_full()
                    .min_w_0()
                    .child(writing_line(bardo, "rewrite-running"))
                    .debug_selector(|| "rewrite-column".into())
                    .into_any_element(),
            ];
        }
        let error = self.rewrite_error.map(|error| {
            kit::said(Tone::Danger, error, bardo, cx)
                .debug_selector(|| "rewrite-error".into())
                .into_any_element()
        });
        let button = kit::paid(
            "metadata-rewrite-one",
            tr(bardo, Text::MetadataRegenerateOne),
            kit::Rank::Secondary,
            self.metadata_price(estimate, cx),
        )
        .held(running.then(|| tr(bardo, Text::MetadataRunning)))
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            this.ask_generate_metadata(of, window, cx);
        }))
        .mark(guide::info(
            bardo,
            "metadata-one-info",
            tr(bardo, Text::MetadataRegenerateOneHint),
            guide::refs::UPLOADING_METADATA,
        ))
        .into_any_element();
        std::iter::once(button).chain(error).collect()
    }

    /// The picked network: whether it exports, its post to edit with live
    /// counters, its render and last export, and where the metadata came
    /// from.
    fn network_inspector(
        &self,
        view: &ExportView,
        target: &ExportTarget,
        cx: &mut Context<Self>,
    ) -> Inspector {
        let network = target.network;
        // The box is the list's: the heading says how it stands.
        let included = Self::can_pick(view, target) && self.is_exported(target);
        let mut body: Vec<AnyElement> = vec![self.post_head(view, target, cx)];
        let rules = network.metadata_rules();
        let scroll = Some(&self.publish_scroll);
        // The tour lights the post's text as one block.
        let metadata_from = body.len();

        if target.metadata.is_some() {
            let draft = self.metadata_draft(cx);
            // The account's footer, then the credits or the line pointing
            // at the card, as the text being typed leaves room for (#442).
            // Credits that fit nowhere are still counted, so the counter
            // shows by how much the text is over.
            let footer = match target.placement_for(&draft) {
                Placement::Missing => {
                    bardo_app::bardo_domain::footer_with(&target.footer, &target.credits.required)
                }
                _ => target.footer_for(&draft),
            };
            let chapters = fitting_chapters(network, &draft, target.chapters.as_deref(), &footer);
            let post = compose_with(network, &draft, chapters, &footer, target.visibility);
            let problems = self
                .bardo
                .read(cx)
                .metadata_draft_problems(network, &draft, chapters, &footer);
            let count = |text: &str| text.chars().count();
            let text_count = |text: &str| text_length(network, text);
            if let (Some(limit), Some(title)) = (rules.title, post.title.as_ref()) {
                let counter = counter(self.bardo.read(cx), count(title), limit);
                let field = self.post_field(
                    "copy-metadata-title",
                    Text::MetadataFieldTitle,
                    Some(counter),
                    Some(title.clone()),
                    kit::input(&self.metadata_title).into_any_element(),
                    cx,
                );
                body.push(self.edited_in_view(PostField::Title, field));
                body.extend(self.other_titles(view, target, title, cx));
            }
            if let (Some(limit), Some(text)) = (rules.text, post.text.as_ref()) {
                let label = if rules.title.is_some() {
                    Text::MetadataFieldDescription
                } else {
                    Text::MetadataFieldCaption
                };
                let counter = counter(self.bardo.read(cx), text_count(text), limit);
                let field = self.post_field(
                    "copy-metadata-text",
                    label,
                    Some(counter),
                    Some(text.clone()),
                    kit::text_area(&self.metadata_description).into_any_element(),
                    cx,
                );
                body.push(self.edited_in_view(PostField::Description, field));
            }
            let tags = bardo_app::bardo_domain::normalize_tags(network, &draft.tags);
            let tag_counter = {
                let bardo = self.bardo.read(cx);
                match (rules.tags, rules.max_tags, rules.max_tag_chars) {
                    (_, _, Some(limit)) => Some(counter(bardo, count(&post.tag_field()), limit)),
                    (_, Some(limit), None) => Some((
                        bardo.text_with(
                            Text::MetadataTagsCountOf,
                            &[
                                ("n", &tags.len().to_string()),
                                ("limit", &limit.to_string()),
                            ],
                        ),
                        tags.len() > limit,
                    )),
                    _ => Some((
                        bardo.text_with(
                            Text::counted(
                                tags.len(),
                                Text::MetadataTagsCountOne,
                                Text::MetadataTagsCount,
                            ),
                            &[("n", &tags.len().to_string())],
                        ),
                        false,
                    )),
                }
            };
            let tag_copy = (rules.tags == TagPlacement::Field).then(|| post.tag_field());
            let field = self.post_field(
                "copy-metadata-tags",
                Text::MetadataFieldTags,
                tag_counter,
                tag_copy,
                kit::input(&self.metadata_tags).into_any_element(),
                cx,
            );
            body.push(self.edited_in_view(PostField::Tags, field));

            let dirty = self.metadata_dirty(cx);
            let bardo = self.bardo.read(cx);
            // What the footer and the hashtags add, as the network gets it.
            let mut notes = Vec::new();
            if chapters.is_some() {
                notes.push(tr(bardo, Text::MetadataChaptersNote));
            }
            if !target.footer.trim().is_empty() && rules.text.is_some() {
                notes.push(tr(bardo, Text::MetadataFooterNote));
            }
            if rules.tags == TagPlacement::Hashtags && rules.text.is_some() {
                notes.push(tr(bardo, Text::MetadataHashtagsNote));
            }
            if !notes.is_empty() {
                let preview = post.text.clone().unwrap_or_default();
                let notes = notes
                    .iter()
                    .map(SharedString::as_ref)
                    .collect::<Vec<_>>()
                    .join(" ");
                body.push(
                    v_flex()
                        .gap_1()
                        .child(field_label(tr(bardo, Text::MetadataPreview)))
                        // What Bardo adds to the text, under the name of
                        // what shows it (#558).
                        .child(guide::note(
                            bardo,
                            "metadata-preview-more",
                            notes.into(),
                            guide::refs::UPLOADING_METADATA,
                            cx,
                        ))
                        .child(
                            kit::well(cx)
                                .text_caption()
                                .child(SharedString::from(preview)),
                        )
                        .into_any_element(),
                );
            }
            body.extend(problems.iter().map(|problem| {
                kit::notice(
                    Tone::Danger,
                    bardo.metadata_problem_text(*problem, network),
                    cx,
                )
                .into_any_element()
            }));
            if dirty {
                body.push(
                    kit::buttons()
                        .child(
                            kit::button(
                                "save-metadata",
                                tr(bardo, Text::MetadataSave),
                                kit::Lead::Decision,
                            )
                            .on_click(cx.listener(
                                move |this, _: &ClickEvent, window, cx| {
                                    this.save_metadata(network, window, cx);
                                },
                            )),
                        )
                        .child(
                            kit::button(
                                "revert-metadata",
                                tr(bardo, Text::MetadataRevert),
                                kit::Rank::Quiet,
                            )
                            .on_click(cx.listener(
                                |this, _: &ClickEvent, window, cx| {
                                    this.revert_metadata(window, cx);
                                },
                            )),
                        )
                        .child(self.unsaved_chip("post-unsaved", cx))
                        .into_any_element(),
                );
            }
            body.extend(self.write_one_again(view, network, cx));
        } else {
            let bardo = self.bardo.read(cx);
            body.push(muted(cx, tr(bardo, Text::MetadataNone)));
        }
        let metadata: Vec<AnyElement> = body.drain(metadata_from..).collect();
        body.push(
            kit::anchor_in(
                TourAnchor::Control(Control::PublishMetadata),
                v_flex().w_full().gap_4().children(metadata),
                scroll,
            )
            .into_any_element(),
        );
        // The post's texts beside the file they go with.
        let video = target.render.as_ref().and_then(|render| {
            let outdated = target.render_outdated().then(|| {
                let says = tr(self.bardo.read(cx), Text::RenderLastOutdated);
                kit::chip(Tone::Warning, says, cx).into_any_element()
            });
            self.stage_video(render.preset.aspect, outdated, cx)
        });
        let mut body = vec![super::stage_video::beside(
            video,
            super::stage_video::TYPED,
            body,
        )];
        body.extend(self.render_post_review(network, cx));

        // A long video's YouTube post: its chapters and thumbnail.
        if network == Network::YouTube {
            body.extend(self.render_chapters(cx));
            body.extend(self.render_thumbnail(cx));
            body.extend(self.render_short_note(cx));
        }
        let bardo = self.bardo.read(cx);
        if view.disclosure {
            body.push(
                kit::anchor_in(
                    TourAnchor::Control(Control::PublishDisclosure),
                    kit::notice(Tone::Warning, bardo.disclosure_text(network), cx),
                    scroll,
                )
                .into_any_element(),
            );
        }

        // The file it exports.
        let render = match &target.render {
            None => vec![muted(cx, tr(bardo, Text::ExportNoRenderHint))],
            Some(render) => {
                let (width, height) = render.preset.dimensions();
                let line = format!(
                    "{width}×{height} · {} · {}",
                    render.preset.aspect.code(),
                    clock(render.duration)
                );
                vec![
                    h_flex()
                        .gap_2()
                        .items_center()
                        .flex_wrap()
                        .child(div().min_w_0().text_body().child(kit::dotted(line)))
                        .when(target.file_gone, |row| {
                            row.child(kit::chip(Tone::Danger, tr(bardo, Text::RenderLastGone), cx))
                        })
                        .when(target.rendering, |row| {
                            row.child(kit::chip(
                                Tone::Neutral,
                                tr(bardo, Text::ExportStateRendering),
                                cx,
                            ))
                        })
                        .when(target.render_outdated(), |row| {
                            row.child(kit::chip(
                                Tone::Warning,
                                tr(bardo, Text::RenderLastOutdated),
                                cx,
                            ))
                        })
                        .into_any_element(),
                ]
                .into_iter()
                // What the state means and what to do, under it (#558).
                .chain(target.file_gone.then(|| {
                    let account = target.account;
                    v_flex()
                        .gap_1()
                        .items_start()
                        .child(muted(cx, tr(bardo, Text::ExportFileGoneHint)))
                        .child(
                            kit::button(
                                "export-render-again",
                                tr(bardo, Text::EmptyOpenRender),
                                kit::Rank::Secondary,
                            )
                            .debug_selector(|| "export-render-again".into())
                            .on_click(cx.listener(
                                move |this, _: &ClickEvent, window, cx| {
                                    this.show_render_target(account, window, cx);
                                },
                            )),
                        )
                        .into_any_element()
                }))
                .chain(target.render_outdated().then(|| {
                    guide::note(
                        bardo,
                        "export-render-outdated-more",
                        tr(bardo, Text::ExportRenderOutdatedHint),
                        guide::refs::EXPORTING_OUTDATED,
                        cx,
                    )
                    .into_any_element()
                }))
                .collect()
            }
        };
        body.push(
            v_flex()
                .gap_1()
                .child(field_label(tr(bardo, Text::ExportColumnRender)))
                .children(render)
                .into_any_element(),
        );
        body.extend(self.credits_section(view.project, target, &view.records, cx));
        let bardo = self.bardo.read(cx);

        // Its last export.
        let mut last = vec![
            h_flex()
                .child(match (&target.last, target.last_current) {
                    (None, _) => kit::chip(Tone::Neutral, tr(bardo, Text::ExportLastNone), cx),
                    (Some(_), true) => {
                        kit::chip(Tone::Success, tr(bardo, Text::ExportLastCurrent), cx)
                    }
                    (Some(_), false) => {
                        kit::chip(Tone::Warning, tr(bardo, Text::ExportLastOutdated), cx)
                    }
                })
                .into_any_element(),
        ];
        // What the state means and what to do, under it (#558).
        if target.last.is_some() && !target.last_current {
            last.push(
                guide::note(
                    bardo,
                    "export-outdated-more",
                    tr(bardo, Text::ExportLastOutdatedHint),
                    guide::refs::EXPORTING_OUTDATED,
                    cx,
                )
                .into_any_element(),
            );
        }
        if let Some(export) = &target.last {
            let folder = bardo.export_folder(export);
            let video = folder.join(&export.video_file);
            last.push(
                div()
                    .text_body()
                    .text_color(look(cx).tokens.text2)
                    .child(SharedString::from(format!(
                        "{} · {}",
                        export.video_file,
                        bardo.time_ago(export.exported_at)
                    )))
                    .into_any_element(),
            );
            let reveal = if video.exists() {
                Some(video)
            } else {
                folder.exists().then(|| folder.clone())
            };
            last.push(
                h_flex()
                    .gap_1()
                    .items_center()
                    .children(reveal.map(|path| {
                        kit::button(
                            "export-show-folder",
                            tr(bardo, Text::ExportShowFolder),
                            kit::Rank::Secondary,
                        )
                        .on_click(move |_, _, cx| cx.reveal_path(&path))
                    }))
                    .child(kit::details(
                        "export-folder-details",
                        tr(bardo, Text::Details),
                        vec![SharedString::from(folder.display().to_string())],
                    ))
                    .into_any_element(),
            );
        }
        body.push(
            v_flex()
                .gap_1()
                .child(field_label(tr(bardo, Text::ExportColumnLast)))
                .children(last)
                .into_any_element(),
        );
        body.extend(self.upload_section(cx).map(|upload| {
            kit::anchor_in(
                TourAnchor::Control(Control::PublishUpload),
                upload,
                Some(&self.publish_scroll),
            )
            .into_any_element()
        }));
        // A file has no account to post it (#341, #360).
        let post = if target.file_only {
            let text = if view.loose {
                Text::LooseExportOnly
            } else {
                Text::ExportFileOnly
            };
            kit::said(Tone::Info, text, self.bardo.read(cx), cx).into_any_element()
        } else {
            self.post_section(view, target, cx)
        };
        body.push(
            kit::anchor_in(
                TourAnchor::Control(Control::PublishPost),
                post,
                Some(&self.publish_scroll),
            )
            .into_any_element(),
        );

        let unseen = self.run_ahead.update(cx, |panel, cx| {
            panel.unseen_mark(UnseenKind::PostText(network), cx)
        });
        let bardo = self.bardo.read(cx);
        let title = h_flex()
            .gap_2()
            .items_center()
            .flex_wrap()
            .child(
                div()
                    .min_w_0()
                    .text_heading()
                    .font_semibold()
                    // The account stands with the post, under it.
                    .child(tr(bardo, Text::NetworkName(network))),
            )
            .child(state_chip(bardo, target, cx))
            .when(included, |row| row.child(super::included_chip(bardo, cx)))
            .when(
                target.metadata.as_ref().is_some_and(|m| m.is_edited()),
                |row| row.child(kit::chip(Tone::Info, tr(bardo, Text::MetadataEdited), cx)),
            )
            .children(unseen)
            .into_any_element();
        let footer = target.metadata.as_ref().map(|metadata| {
            self.render_provenance(
                metadata.generation(),
                TemplateKind::Metadata,
                PromptShown::Metadata,
                cx,
            )
        });
        let mut inspector = Inspector::new(body);
        inspector.title = Some(title);
        inspector.footer = footer;
        inspector
    }

    /// Linking the pasted post replaces the network's upload: the user
    /// confirms first.
    fn replace_upload_card(&self, network: Network, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        kit::card(cx)
            .p_3()
            .gap_2()
            .border_color(look(cx).tokens.accent_edge)
            .child(div().text_body().child(SharedString::from(bardo.text_with(
                Text::PublicationReplaceUploadConfirm,
                &[("network", &bardo.text(Text::NetworkName(network)))],
            ))))
            .child(
                kit::buttons()
                    .justify_end()
                    .child(
                        kit::button(
                            "post-replace-keep",
                            tr(bardo, Text::PublicationRemoveKeep),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| {
                                this.post_confirm_replace = false;
                                cx.notify();
                            },
                        )),
                    )
                    .child(
                        kit::button(
                            "post-replace-confirm",
                            tr(bardo, Text::PublicationReplaceUploadYes),
                            kit::Lead::Decision,
                        )
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| {
                                this.mark_posted(network, true, window, cx);
                            },
                        )),
                    ),
            )
            .into_any_element()
    }

    /// The caption to paste with a copy button, the reminder to turn on
    /// TikTok's AI label when the review asked for it, and how to link the
    /// post once it is up.
    fn draft_note(&self, note: DraftNote, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let caption = note.caption.clone();
        v_flex()
            .gap_2()
            .child(field_label(tr(bardo, Text::UploadFieldDraftCaption)))
            .child(
                kit::well(cx)
                    .text_caption()
                    .child(SharedString::from(note.caption)),
            )
            .child(
                h_flex().child(
                    kit::button(
                        "draft-copy",
                        tr(bardo, Text::UploadDraftCopy),
                        kit::Rank::Secondary,
                    )
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, _, cx| {
                            this.copy_caption(caption.clone(), cx);
                        },
                    )),
                ),
            )
            .when(note.synthetic, |column| {
                column.child(kit::notice(
                    Tone::Warning,
                    tr(bardo, Text::UploadDraftAiReminder),
                    cx,
                ))
            })
            .child(muted(cx, tr(bardo, Text::UploadDraftLinkHint)))
            .into_any_element()
    }

    /// The post made of the export: the field to paste its link, or the
    /// linked post with its state, link and (on YouTube) public numbers.
    fn post_section(
        &self,
        view: &ExportView,
        target: &ExportTarget,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let network = target.network;
        // A TikTok draft in the inbox: what the creator does in the app.
        let note = target
            .posted
            .as_ref()
            .and_then(|post| self.bardo.read(cx).draft_note(&post.publication))
            .map(|note| self.draft_note(note, cx));
        let drafted = note.is_some();
        self.drawn.publish(|shown| shown.post = true);
        let bardo = self.bardo.read(cx);
        let heading = h_flex()
            .gap_1()
            .items_center()
            .child(field_label(tr(bardo, Text::PublicationTitle)));
        let error = self
            .post_error
            .as_ref()
            .map(|error| match error {
                PostSaid::Refused(text) => kit::said(Tone::Danger, *text, bardo, cx),
                PostSaid::Link(why) => kit::notice(Tone::Danger, why.clone(), cx),
            })
            .map(IntoElement::into_any_element);
        let mut section = v_flex().gap_2().child(heading);

        let posted = target.posted.as_ref();
        if posted.is_none() && !target.can_mark_posted() {
            return section
                .child(muted(cx, tr(bardo, Text::PublicationNeedsExport)))
                .into_any_element();
        }
        if posted.is_none() || self.post_editing {
            let editing = self.post_editing;
            let field = kit::buttons()
                .items_center()
                .child(div().flex_1().min_w_0().child(kit::input(&self.post_link)))
                .child(
                    kit::button(
                        "post-mark",
                        tr(
                            bardo,
                            if editing {
                                Text::PublicationSave
                            } else {
                                Text::PublicationMark
                            },
                        ),
                        kit::Rank::Secondary,
                    )
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, window, cx| {
                            this.mark_posted(network, false, window, cx);
                        },
                    )),
                )
                .when(editing, |row| {
                    row.child(
                        kit::button(
                            "post-cancel",
                            tr(bardo, Text::PublicationCancel),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| {
                                this.reset_post(window, cx);
                                cx.notify();
                            },
                        )),
                    )
                });
            section = section.child(field).children(error);
            if let Some(post) = posted {
                section = section.child(metrics::post_state(bardo, post, "post", cx));
            }
            if self.post_confirm_replace {
                section = section.child(self.replace_upload_card(network, cx));
            }
            return section.into_any_element();
        }
        let Some(post) = posted else {
            return section.into_any_element();
        };
        let publication = &post.publication;
        let uploading = bardo
            .upload_state(publication)
            .is_some_and(|state| state.is_active());
        let url = publication.link.as_ref().map(|link| link.url().to_owned());
        let change = url.clone().unwrap_or_default();
        let id = publication.id;
        section = section
            .child(metrics::post_state(bardo, post, "post", cx))
            .children(super::youtube::thumbnail_outcome(bardo, publication, cx))
            .children(note)
            .children(url.map(|url| {
                let open = url.clone();
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        kit::well(cx)
                            .flex_1()
                            .min_w_0()
                            .text_caption()
                            .truncate()
                            .child(SharedString::from(url)),
                    )
                    .child(
                        kit::button(
                            "post-open",
                            tr(bardo, Text::PublicationOpen),
                            kit::Rank::Secondary,
                        )
                        .on_click(move |_, _, cx| cx.open_url(&open)),
                    )
            }));
        if self.post_confirm_remove {
            section = section.child(
                kit::card(cx)
                    .p_3()
                    .gap_2()
                    .border_color(look(cx).tokens.accent_edge)
                    .child(div().text_body().child(SharedString::from(bardo.text_with(
                        Text::PublicationRemoveConfirm,
                        &[("network", &bardo.text(Text::NetworkName(network)))],
                    ))))
                    .child(
                        kit::buttons()
                            .justify_end()
                            .child(
                                kit::button(
                                    "post-remove-keep",
                                    tr(bardo, Text::PublicationRemoveKeep),
                                    kit::Rank::Quiet,
                                )
                                .on_click(cx.listener(
                                    |this, _: &ClickEvent, _, cx| {
                                        this.post_confirm_remove = false;
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                kit::button(
                                    "post-remove-confirm",
                                    tr(bardo, Text::PublicationRemove),
                                    kit::Rank::Danger,
                                )
                                .on_click(cx.listener(
                                    move |this, _: &ClickEvent, window, cx| {
                                        this.remove_post(id, window, cx);
                                    },
                                )),
                            ),
                    ),
            );
        } else if !uploading {
            section = section.child(
                h_flex()
                    .flex_wrap()
                    .gap_1()
                    .child(
                        kit::button(
                            "post-change",
                            tr(
                                bardo,
                                if drafted {
                                    Text::PublicationMark
                                } else {
                                    Text::PublicationChange
                                },
                            ),
                            kit::Rank::Secondary,
                        )
                        .map(|button| {
                            if drafted {
                                button.leading("post-change", kit::Lead::Decision)
                            } else {
                                button.ghost()
                            }
                        })
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, window, cx| {
                                this.change_post(change.clone(), window, cx);
                            },
                        )),
                    )
                    .child(
                        kit::button(
                            "post-remove",
                            tr(bardo, Text::PublicationRemove),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| {
                                this.post_confirm_remove = true;
                                this.post_error = None;
                                cx.notify();
                            },
                        )),
                    ),
            );
        }
        section = section.children(error);
        let over = self
            .post_retention
            .as_ref()
            .and_then(|(_, over)| over.as_ref())
            .filter(|over| over.publication == publication.id);
        section = section.children(metrics::post_metrics(bardo, post, over, "post", cx));
        if let Some(over) = over {
            let screen = cx.entity().downgrade();
            let project = over.project;
            let show: metrics::ShowDrop = Rc::new(move |at, _, cx| {
                let _ = screen.update(cx, |_, cx| {
                    cx.emit(crate::performance::OpenRetention { project, at })
                });
            });
            section = section.child(metrics::drops(bardo, over, "post", Some(show), None, cx));
        }
        if post.is_synced() {
            self.drawn.publish(|shown| shown.sync = true);
            let status = &view.metrics;
            section = section
                .child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .flex_wrap()
                        .child(metrics::sync_state(bardo, status, "post-sync", cx))
                        .when(status.can_sync(), |row| {
                            row.child(
                                kit::button(
                                    "post-sync-now",
                                    tr(bardo, Text::MetricsSyncNow),
                                    kit::Rank::Secondary,
                                )
                                .on_click(cx.listener(
                                    |this, _: &ClickEvent, window, cx| {
                                        this.sync_metrics(window, cx);
                                    },
                                )),
                            )
                        }),
                )
                .children(
                    metrics::sync_notices(bardo, status, "post-sync")
                        .into_iter()
                        .map(|notice| kit::standing(notice, cx)),
                )
                .children(metrics::history(bardo, post, cx));
        }
        section.into_any_element()
    }
}
