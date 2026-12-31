//! Excerpts for commentary in the editor (#479): the line above the
//! timeline that says how much of other works the cut shows, the list of
//! them in the inspector while nothing is selected, and the form that says
//! which sentences comment on one and what it is for. Warnings say what is
//! so; none of them blocks.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use bardo_app::bardo_domain::{
    CommentaryExcerpt, CommentaryExcerptId, Decibels, ExcerptMix, ExcerptSound, ExcerptWarning,
    GAIN_RANGE, ItemRef, MediaAssetId, PURPOSE_WORDS_MAX, Purpose, PurposeKind, SpokenSentence,
    TiedSentence,
};
use bardo_app::{
    Bardo, Control, EditAction, EditorError, EditorExcerpts, ExcerptRow, ExcerptsNotice,
    OffExcerpt, Side, Text, TourAnchor,
};
use gpui_kit::component::input::{InputEvent, Textarea, TextareaState};
use gpui_kit::component::{IconName, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, Entity, Focusable as _, MouseButton, ObjectFit,
    SharedString, Subscription, Task, Window, div, img, px,
};

use super::{
    ACCENT, APP, ERROR, Editor, EditorScreen, GAIN_STEP, HAIRLINE, OUTLINE, RAISED, RAISED_HOVER,
    TEXT, TEXT_2, TEXT_3, WARNING, color, icon, label, tool_button,
};
use crate::guide;
use crate::kit::{self, Press, Ways, grouped, press_on};
use crate::shell::tr;
use crate::tour::Anchored as _;

/// An excerpt's picture in the list.
const PICTURE: (f32, f32) = (64., 36.);

/// How the excerpts are shown, and what is being said of one.
pub(super) struct ExcerptsForm {
    /// The list goes over the pacing check's: it was asked for last.
    pub(super) first: bool,
    /// The one off the cut whose form is open in the list.
    describing: Option<CommentaryExcerptId>,
    /// Every sentence shows in the form, not only those near the excerpt.
    all_sentences: bool,
    /// *Remove* asks about this one.
    asking_remove: Option<CommentaryExcerptId>,
    /// What the last one that went on the cut did to the others, until the
    /// cut is edited again.
    covered: Option<(Vec<CommentaryExcerptId>, String)>,
    /// The works of those *Put all back* left off the cut.
    stayed: Vec<String>,
    /// The purpose in the user's words, and what it was loaded from.
    words: Entity<TextareaState>,
    loaded: Option<(CommentaryExcerptId, String)>,
    /// The words typed are too long to keep.
    too_long: bool,
    /// Each excerpt's first picture: `None` for one that cannot be made.
    pictures: HashMap<(MediaAssetId, Duration), Option<PathBuf>>,
    making: Option<Task<()>>,
    /// Whether each file has a sound is being looked at, once.
    looking: Option<Task<()>>,
    /// That look is over: a file still unknown could not be read.
    looked: bool,
}

impl ExcerptsForm {
    pub(super) fn new(window: &mut Window, cx: &mut Context<EditorScreen>) -> Self {
        Self {
            first: false,
            describing: None,
            all_sentences: false,
            asking_remove: None,
            covered: None,
            stayed: Vec::new(),
            words: cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, 5)),
            loaded: None,
            too_long: false,
            pictures: HashMap::new(),
            making: None,
            looking: None,
            looked: false,
        }
    }

    pub(super) fn subscribe(
        &self,
        window: &mut Window,
        cx: &mut Context<EditorScreen>,
    ) -> Subscription {
        cx.subscribe_in(
            &self.words,
            window,
            |this, _, event: &InputEvent, _, cx| match event {
                InputEvent::Blur => this.keep_words(cx),
                InputEvent::Change => cx.notify(),
                _ => {}
            },
        )
    }

    pub(super) fn is_typing(&self, window: &Window, cx: &App) -> bool {
        self.words.focus_handle(cx).is_focused(window)
    }
}

fn small(text: impl Into<SharedString>, ink: super::EditorColor) -> gpui_kit::Div {
    div()
        .text_size(px(11.))
        .text_color(color(ink))
        .child(text.into())
}

/// A bordered button of the editor.
pub(super) fn bordered(id: impl Into<gpui_kit::ElementId>, text: SharedString) -> Press {
    tool_button(id, text.clone(), true, false)
        .flex_none()
        .border_1()
        .border_color(color(OUTLINE))
        .child(text)
}

/// `gain` one step up or down, unless it is as far as it goes.
fn nudged(gain: Decibels, by: i16) -> Option<Decibels> {
    let moved = gain.nudged(Decibels::from_tenths(by * GAIN_STEP.tenths()), GAIN_RANGE);
    (moved != gain).then_some(moved)
}

/// An excerpt's elements are named by it.
fn key(id: CommentaryExcerptId) -> usize {
    id.as_uuid().as_u128() as usize
}

impl EditorScreen {
    pub(super) fn excerpts(&self) -> Option<&EditorExcerpts> {
        self.editor.as_ref()?.view().excerpts.as_ref()
    }

    /// The excerpt the clip in hand plays.
    fn excerpt_in_hand(&self) -> Option<CommentaryExcerptId> {
        let editor = self.editor.as_ref()?;
        editor
            .view()
            .timeline
            .as_ref()?
            .excerpt_at(editor.selected_clip()?)
    }

    /// The excerpt whose form shows: the one just placed from the map, the
    /// one in hand, or one of the list.
    fn described(&self) -> Option<CommentaryExcerptId> {
        let shown = match (self.map_describes(), self.map.is_some()) {
            (Some(placed), _) => Some(placed),
            (None, true) => None,
            (None, false) => (self.excerpt_in_hand()).or(self.excerpts_form.describing),
        };
        shown.filter(|id| (self.excerpts()).is_some_and(|excerpts| excerpts.get(*id).is_some()))
    }

    /// Does `act` with the excerpts, and shows why when it is refused.
    pub(super) fn with_excerpts<T>(
        &mut self,
        cx: &mut Context<Self>,
        act: impl FnOnce(&Bardo, &mut Editor) -> Result<T, EditorError>,
    ) -> Option<T> {
        let Self { bardo, editor, .. } = self;
        let done = act(bardo.read(cx), editor.as_mut()?);
        cx.notify();
        match done {
            Ok(done) => {
                self.error = None;
                Some(done)
            }
            Err(error) => {
                tracing::info!("the excerpts stay as they are: {error}");
                self.error = Some(error.message());
                None
            }
        }
    }

    /// Loads the words of the excerpt whose form shows, after keeping what
    /// was typed for the one before.
    pub(super) fn sync_excerpts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shown = self.described().and_then(|id| {
            let words = self.excerpts()?.get(id)?.purpose.words().to_owned();
            Some((id, words))
        });
        if shown != self.excerpts_form.loaded {
            let same = shown.as_ref().map(|(id, _)| id)
                == self.excerpts_form.loaded.as_ref().map(|(id, _)| id);
            let typing = self.excerpts_form.is_typing(window, cx);
            if !(same && typing) {
                if !same {
                    self.keep_words(cx);
                    self.excerpts_form.all_sentences = false;
                    self.excerpts_form.too_long = false;
                    // The keys go back to the editor with the one before.
                    if typing {
                        window.focus(&self.focus, cx);
                    }
                }
                let words = shown.as_ref().map_or("", |(_, words)| words).to_owned();
                (self.excerpts_form.words)
                    .update(cx, |input, cx| input.set_value(words, window, cx));
                self.excerpts_form.loaded = shown;
            }
        }
        self.want_excerpt_pictures(cx);
        self.want_excerpt_sounds(cx);
    }

    /// Looks at the footage nobody looked at yet, to know whether it has a
    /// sound: a localized version's copy, or a package's.
    fn want_excerpt_sounds(&mut self, cx: &mut Context<Self>) {
        if self.excerpts_form.looking.is_some()
            || !(self.excerpts()).is_some_and(EditorExcerpts::is_unheard_of)
        {
            return;
        }
        let look = self.bardo.read(cx).look_at_footage();
        self.excerpts_form.looking = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().spawn(async move { look() }).await;
            let _ = this.update(cx, |this, cx| {
                this.excerpts_form.looked = true;
                this.reload(cx);
            });
        }));
    }

    /// Keeps the words typed for the excerpt they were loaded from.
    fn keep_words(&mut self, cx: &mut Context<Self>) {
        let Some((id, loaded)) = self.excerpts_form.loaded.clone() else {
            return;
        };
        let typed = self.excerpts_form.words.read(cx).value().to_string();
        let Some(excerpt) = self.excerpts().and_then(|excerpts| excerpts.get(id)) else {
            return;
        };
        let purpose = Purpose::new(excerpt.purpose.kind, &typed);
        let ties = excerpt.ties.clone();
        self.excerpts_form.too_long = purpose.is_none();
        cx.notify();
        let Some(purpose) = purpose.filter(|purpose| purpose.words() != loaded) else {
            return;
        };
        self.excerpts_form.loaded = Some((id, purpose.words().to_owned()));
        self.with_excerpts(cx, |bardo, editor| {
            bardo.describe_excerpt(editor, id, purpose, ties)
        });
    }

    /// Says of excerpt `id` what `change` makes of what is said now.
    fn describe(
        &mut self,
        id: CommentaryExcerptId,
        change: impl FnOnce(&mut Purpose, &mut Vec<TiedSentence>),
        cx: &mut Context<Self>,
    ) {
        // What was typed goes first: a click elsewhere may come before the
        // field knows it was left.
        self.keep_words(cx);
        let Some(excerpt) = self.excerpts().and_then(|excerpts| excerpts.get(id)) else {
            return;
        };
        let (mut purpose, mut ties) = (excerpt.purpose.clone(), excerpt.ties.clone());
        change(&mut purpose, &mut ties);
        self.with_excerpts(cx, |bardo, editor| {
            bardo.describe_excerpt(editor, id, purpose, ties)
        });
    }

    /// Puts `placed` on the cut as `act` does, and says which others that
    /// covered: nothing stops it, and one *Undo* brings them back.
    pub(super) fn placing<T>(
        &mut self,
        cx: &mut Context<Self>,
        act: impl FnOnce(&Bardo, &mut Editor) -> Result<T, EditorError>,
        placed: impl FnOnce(&T) -> Vec<CommentaryExcerptId>,
    ) -> Option<T> {
        self.excerpts_form.covered = None;
        self.excerpts_form.stayed.clear();
        let before = self.excerpts().cloned();
        let done = self.with_excerpts(cx, act)?;
        let placed = placed(&done);
        let covered = (before.as_ref().zip(self.excerpts()))
            .map(|(before, after)| after.covered_since(before, &placed));
        self.excerpts_form.covered = covered
            .and_then(|covered| self.bardo.read(cx).covered_text(covered))
            .map(|says| (placed, says));
        Some(done)
    }

    /// What the last one that went on the cut covered.
    pub(super) fn covered_line(&self) -> Option<gpui_kit::Div> {
        (self.excerpts_form.covered.as_ref()).map(|(_, says)| small(says.clone(), WARNING))
    }

    /// The cut was edited: what was said of the last one that went on it is
    /// over.
    pub(super) fn excerpts_edited(&mut self) {
        self.excerpts_form.covered = None;
        self.excerpts_form.stayed.clear();
    }

    fn take_off(&mut self, id: CommentaryExcerptId, cx: &mut Context<Self>) {
        self.keep_words(cx);
        self.excerpts_edited();
        if (self.with_excerpts(cx, |bardo, editor| bardo.take_excerpt_off(editor, id))).is_some() {
            self.show_excerpts(cx);
        }
    }

    fn put_back(&mut self, ids: &[CommentaryExcerptId], cx: &mut Context<Self>) {
        self.keep_words(cx);
        let Some(staying) = self.placing(
            cx,
            |bardo, editor| bardo.put_excerpts_back(editor, ids),
            |staying| {
                (ids.iter().copied())
                    .filter(|id| !staying.contains(id))
                    .collect()
            },
        ) else {
            return;
        };
        let works = (self.excerpts().into_iter())
            .flat_map(|excerpts| &excerpts.off_cut)
            .filter(|off| staying.contains(&off.excerpt.id))
            .map(|off| off.work.clone())
            .collect();
        self.excerpts_form.stayed = works;
        self.excerpts_form.describing = None;
        // One put back is shown where it went; of several, the list says
        // which did and which did not.
        match ids {
            [id] if staying.is_empty() => self.go_to_excerpt(*id, cx),
            _ => self.show_excerpts(cx),
        }
    }

    fn remove_excerpt(&mut self, id: CommentaryExcerptId, cx: &mut Context<Self>) {
        self.excerpts_form.asking_remove = None;
        if self.excerpts_form.describing == Some(id) {
            self.excerpts_form.describing = None;
        }
        if (self.excerpts_form.loaded.as_ref()).is_some_and(|(loaded, _)| *loaded == id) {
            self.excerpts_form.loaded = None;
        }
        self.with_excerpts(cx, |bardo, editor| bardo.remove_excerpt(editor, id));
    }

    /// Takes the first clip of excerpt `id` in hand, with the playhead on
    /// it.
    fn go_to_excerpt(&mut self, id: CommentaryExcerptId, cx: &mut Context<Self>) {
        let Some((index, at)) = self.editor.as_ref().and_then(|editor| {
            let timeline = editor.view().timeline.as_ref()?;
            let index = (0..timeline.video().len())
                .find(|index| timeline.excerpt_at(*index) == Some(id))?;
            let (at, _) = editor.view().span(ItemRef::video(index))?;
            Some((index, at))
        }) else {
            return;
        };
        self.seek_into_view(at, cx);
        self.select(Some(ItemRef::video(index)), cx);
        self.inspector_scroll.set_offset(Default::default());
    }

    /// Shows the list, in place of the selection or another panel.
    pub fn show_excerpts(&mut self, cx: &mut Context<Self>) {
        self.close_map(cx);
        if self.retention.on {
            self.toggle_retention(cx);
        }
        if self.cuts.on {
            self.toggle_cuts(cx);
        }
        self.select(None, cx);
        self.excerpts_form.first = true;
        self.inspector_scroll.set_offset(Default::default());
    }

    /// Shows the list, with `excerpt` in hand when the cut plays it.
    pub fn show_excerpts_at(
        &mut self,
        excerpt: Option<CommentaryExcerptId>,
        cx: &mut Context<Self>,
    ) {
        self.show_excerpts(cx);
        if let Some(excerpt) = excerpt {
            self.go_to_excerpt(excerpt, cx);
        }
    }

    // The excerpts' pictures.

    /// Makes the picture of each excerpt the list shows, one at a time.
    fn want_excerpt_pictures(&mut self, cx: &mut Context<Self>) {
        if self.excerpts_form.making.is_some() || !self.lists_checks() {
            return;
        }
        let Some((shows, path)) = self.next_picture(cx) else {
            return;
        };
        let worker = self.bardo.read(cx).miniature_worker();
        self.excerpts_form.making = Some(cx.spawn(async move |this, cx| {
            let at = shows.1;
            let made = cx
                .background_executor()
                .spawn(async move { worker.video_miniature(&path, at) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.excerpts_form.making = None;
                this.excerpts_form.pictures.insert(shows, made);
                cx.notify();
            });
        }));
    }

    fn next_picture(&self, cx: &App) -> Option<((MediaAssetId, Duration), PathBuf)> {
        let excerpts = self.excerpts()?;
        let on_cut = (excerpts.on_cut.iter())
            .flat_map(|notice| &notice.rows)
            .filter_map(|row| Some((row.asset, row.clips.first()?.from)));
        let off_cut = excerpts
            .off_cut
            .iter()
            .filter_map(|off| shown_first(&off.excerpt));
        let shows = on_cut
            .chain(off_cut)
            .find(|shows| !self.excerpts_form.pictures.contains_key(shows))?;
        let asset = (self.editor.as_ref()?.view().media.iter())
            .map(|media| &media.asset)
            .find(|asset| asset.id == shows.0)?;
        Some((shows, self.bardo.read(cx).media_path(asset)))
    }

    fn excerpt_picture(&self, shows: Option<(MediaAssetId, Duration)>) -> gpui_kit::Div {
        let made = shows.and_then(|shows| self.excerpts_form.pictures.get(&shows).cloned());
        div()
            .flex_none()
            .w(px(PICTURE.0))
            .h(px(PICTURE.1))
            .rounded(px(2.))
            .overflow_hidden()
            .bg(gpui_kit::black())
            .children(
                made.flatten()
                    .map(|path| img(path).size_full().object_fit(ObjectFit::Contain)),
            )
    }

    // Drawing.

    /// The line above the timeline: how much of other works the cut shows
    /// and how many warnings that has, with the way to the list.
    pub(super) fn render_excerpts_banner(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let excerpts = self.excerpts()?;
        let line = match (&excerpts.on_cut, excerpts.off_cut.len()) {
            (Some(notice), _) => bardo.excerpts_line(notice),
            (None, 0) => bardo.text(Text::ExcerptsLineNone).into_owned(),
            (None, n) => bardo.text_with(Text::ExcerptsLineOff, &[("n", &n.to_string())]),
        };
        let warnings =
            (excerpts.on_cut.as_ref()).and_then(|notice| bardo.excerpt_warnings_count(notice));
        let listed = self.lists_checks() && (self.excerpts_form.first || !self.has_pacing());
        Some(
            h_flex()
                // As tall with the button as without it.
                .min_h(px(41.))
                .px_3()
                .py_1p5()
                .gap_2()
                .bg(color(RAISED))
                .border_b_1()
                .border_color(color(HAIRLINE))
                .child(match warnings {
                    Some(_) => icon(IconName::TriangleAlert, WARNING),
                    None => icon(IconName::Info, TEXT_2),
                })
                .child(
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .flex_wrap()
                        .gap_x_2()
                        .text_size(px(12.))
                        .text_color(color(TEXT_2))
                        .child(div().min_w_0().child(SharedString::from(line)))
                        .children(warnings.map(|warnings| {
                            div()
                                .flex_none()
                                .text_color(color(WARNING))
                                .child(SharedString::from(warnings))
                        })),
                )
                .when(!listed && !excerpts.all.is_empty(), |banner| {
                    banner.child(
                        bordered("excerpts-show", tr(bardo, Text::ExcerptsShow)).on_click(
                            cx.listener(|this, _: &ClickEvent, _, cx| this.show_excerpts(cx)),
                        ),
                    )
                })
                .tour_anchor(
                    TourAnchor::Control(Control::EditorExcerpts),
                    Side::Above,
                    None,
                )
                .into_any_element(),
        )
    }

    /// Every excerpt of the video: those on the cut, then those off it.
    pub(super) fn render_excerpts_list(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let excerpts = self
            .excerpts()
            .filter(|excerpts| !excerpts.all.is_empty())?;
        let on_cut = excerpts.on_cut.iter().flat_map(|notice| {
            (notice.rows.iter().enumerate())
                .map(move |(index, row)| self.excerpt_row(index, row, notice, cx))
        });
        let of_the_video = excerpts.on_cut.iter().flat_map(|notice| {
            (notice.of_the_video())
                .map(|warning| small(bardo.excerpt_warning_text(warning), WARNING))
        });
        let off = (!excerpts.off_cut.is_empty()).then(|| {
            let ids: Vec<CommentaryExcerptId> = (excerpts.off_cut.iter())
                .map(|off| off.excerpt.id)
                .collect();
            let all = (ids.len() > 1).then(|| {
                h_flex().child(
                    bordered("excerpts-put-all", tr(bardo, Text::ExcerptPutBackAll)).on_click(
                        cx.listener(move |this, _: &ClickEvent, _, cx| this.put_back(&ids, cx)),
                    ),
                )
            });
            v_flex()
                .gap_2()
                .child(label(tr(bardo, Text::ExcerptsOffTitle), TEXT_2))
                .children(all)
                .children((excerpts.off_cut.iter()).map(|off| self.off_excerpt(off, cx)))
        });
        Some(
            v_flex()
                .gap_2()
                .child(
                    h_flex()
                        .gap_1()
                        .items_center()
                        .child(label(tr(bardo, Text::ExcerptsTitle), TEXT))
                        .child(guide::info_inked(
                            bardo,
                            "excerpts-info",
                            (color(TEXT_2), color(RAISED_HOVER)),
                            tr(bardo, Text::ExcerptsHint),
                            guide::refs::EDITOR_EXCERPTS,
                            cx,
                        )),
                )
                .children((!self.excerpts_form.stayed.is_empty()).then(|| {
                    small(
                        bardo.text_with(
                            Text::ExcerptStayed,
                            &[("works", &self.excerpts_form.stayed.join("; "))],
                        ),
                        WARNING,
                    )
                }))
                .children(self.covered_line())
                .children(self.excerpts_mix(cx))
                .children(of_the_video)
                .children(on_cut)
                .children(off)
                .into_any_element(),
        )
    }

    /// One on the cut: a click takes it in hand, where its form is.
    fn excerpt_row(
        &self,
        index: usize,
        row: &ExcerptRow,
        notice: &ExcerptsNotice,
        cx: &Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let id = row.id;
        let shows = row.clips.first().map(|clip| (row.asset, clip.from));
        let says = bardo.text_with(
            Text::ExcerptAt,
            &[
                ("times", &bardo.excerpt_times(&row.clips)),
                ("length", &bardo.excerpt_length(row.length)),
                ("share", &bardo.shown_percent(row.file_share)),
            ],
        );
        let purpose = (row.purpose.as_ref()).and_then(|purpose| bardo.purpose_text(purpose));
        let held = (!row.held.is_empty()).then(|| {
            let sentences: Vec<String> = (row.held.iter())
                .map(|tie| bardo.text_with(Text::ExcerptQuoted, &[("words", &tie.text)]))
                .collect();
            small(
                bardo.text_with(
                    Text::ExcerptCommentedBy,
                    &[("sentences", &sentences.join(" "))],
                ),
                TEXT_2,
            )
        });
        let name = SharedString::from(format!("{}. {}", index + 1, row.work));
        press_on(h_flex(), ("excerpt", index), name.clone())
            .ringed(color(TEXT), px(4.))
            .w_full()
            .p_1p5()
            .gap_2()
            .items_start()
            .rounded(px(4.))
            .border_1()
            .border_color(color(HAIRLINE))
            .cursor_pointer()
            .hover(|style| style.bg(color(RAISED_HOVER)))
            .tooltip(kit::tip(tr(bardo, Text::ExcerptGoTo)))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.go_to_excerpt(id, cx)))
            .child(self.excerpt_picture(shows))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_0p5()
                    .child(div().text_size(px(12.)).text_color(color(TEXT)).child(name))
                    .child(small(says, TEXT_2))
                    .children(
                        (row.clips.iter().any(|clip| clip.heard))
                            .then(|| small(tr(bardo, Text::ExcerptSoundHeard), TEXT_2)),
                    )
                    .children(purpose.map(|purpose| small(purpose, TEXT_2)))
                    .children(held)
                    .children(
                        (notice.warnings_of(id))
                            .map(|warning| small(bardo.excerpt_warning_text(warning), WARNING)),
                    ),
            )
            .into_any_element()
    }

    /// One off the cut, with where it goes back and its own form.
    fn off_excerpt(&self, off: &OffExcerpt, cx: &Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let id = off.excerpt.id;
        let from = (off.excerpt.stretches.first()).map_or(Duration::ZERO, |stretch| stretch.start);
        let open = self.excerpts_form.describing == Some(id);
        let asking = self.excerpts_form.asking_remove == Some(id);
        let place = match &off.back_at {
            Some(sentence) => bardo.text_with(
                Text::ExcerptBackAt,
                &[
                    ("at", &bardo.clock(sentence.at.as_secs())),
                    ("sentence", &sentence.text),
                ],
            ),
            None => bardo.text(Text::ExcerptNoPlace).into_owned(),
        };
        let actions = if asking {
            h_flex()
                .flex_wrap()
                .gap_1()
                .child(
                    div()
                        .w_full()
                        .child(small(tr(bardo, Text::ExcerptRemoveAsk), TEXT)),
                )
                .child(
                    bordered(
                        ("excerpt-remove-yes", key(id)),
                        tr(bardo, Text::ExcerptRemove),
                    )
                    .text_color(color(ERROR))
                    .on_click(
                        cx.listener(move |this, _: &ClickEvent, _, cx| this.remove_excerpt(id, cx)),
                    ),
                )
                .child(
                    bordered(
                        ("excerpt-remove-no", key(id)),
                        tr(bardo, Text::DeclaredRemoveNo),
                    )
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.excerpts_form.asking_remove = None;
                        cx.notify();
                    })),
                )
        } else {
            h_flex()
                .flex_wrap()
                .gap_1()
                .children(off.back_at.is_some().then(|| {
                    bordered(
                        ("excerpt-put-back", key(id)),
                        tr(bardo, Text::ExcerptPutBack),
                    )
                    .on_click(
                        cx.listener(move |this, _: &ClickEvent, _, cx| this.put_back(&[id], cx)),
                    )
                }))
                .child(
                    tool_button(
                        ("excerpt-describe", key(id)),
                        tr(bardo, Text::ExcerptDescribe),
                        true,
                        open,
                    )
                    .border_1()
                    .border_color(color(OUTLINE))
                    .child(tr(bardo, Text::ExcerptDescribe))
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, _, cx| {
                            this.excerpts_form.describing = (!open).then_some(id);
                            cx.notify();
                        },
                    )),
                )
                .child(
                    tool_button(
                        ("excerpt-remove", key(id)),
                        tr(bardo, Text::ExcerptRemove),
                        true,
                        false,
                    )
                    .child(tr(bardo, Text::ExcerptRemove))
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, _, cx| {
                            this.excerpts_form.asking_remove = Some(id);
                            cx.notify();
                        },
                    )),
                )
        };
        v_flex()
            .w_full()
            .p_1p5()
            .gap_1p5()
            .rounded(px(4.))
            .border_1()
            .border_color(color(HAIRLINE))
            .child(
                h_flex()
                    .gap_2()
                    .items_start()
                    .child(self.excerpt_picture(shown_first(&off.excerpt)))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(color(TEXT))
                                    .child(SharedString::from(off.work.clone())),
                            )
                            .child(small(
                                bardo.text_with(
                                    Text::ExcerptOffLength,
                                    &[
                                        ("length", &bardo.excerpt_length(off.length())),
                                        ("from", &bardo.clock(from.as_secs())),
                                    ],
                                ),
                                TEXT_2,
                            ))
                            .children(
                                (bardo.purpose_text(&off.excerpt.purpose))
                                    .map(|purpose| small(purpose, TEXT_2)),
                            )
                            .child(small(place, TEXT_2)),
                    ),
            )
            .child(actions)
            .children(open.then(|| self.excerpt_form(id, cx)).flatten())
            .into_any_element()
    }

    /// What the inspector says of the excerpt the clip in hand plays: its
    /// work, its warnings, its form and *Take off the cut*.
    pub(super) fn render_excerpt_controls(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let id = self.excerpt_in_hand()?;
        let excerpts = self.excerpts()?;
        let notice = excerpts.on_cut.as_ref()?;
        let number = notice.rows.iter().position(|row| row.id == id)? + 1;
        let row = notice.row(id)?;
        let says = bardo.text_with(
            Text::ExcerptAt,
            &[
                ("times", &bardo.excerpt_times(&row.clips)),
                ("length", &bardo.excerpt_length(row.length)),
                ("share", &bardo.shown_percent(row.file_share)),
            ],
        );
        Some(
            v_flex()
                .gap_2()
                .child(
                    v_flex()
                        .gap_0p5()
                        .child(
                            h_flex()
                                .gap_1()
                                .items_center()
                                .child(label(
                                    bardo.text_with(
                                        Text::ExcerptNumber,
                                        &[("n", &number.to_string())],
                                    ),
                                    TEXT,
                                ))
                                .child(guide::info_inked(
                                    bardo,
                                    "excerpt-info",
                                    (color(TEXT_2), color(RAISED_HOVER)),
                                    tr(bardo, Text::ExcerptsHint),
                                    guide::refs::EDITOR_EXCERPTS,
                                    cx,
                                )),
                        )
                        .child(small(row.work.clone(), TEXT_2))
                        .child(small(says, TEXT_2))
                        .children(
                            (self.excerpts_form.covered.as_ref())
                                .filter(|(placed, _)| placed.contains(&id))
                                .and_then(|_| self.covered_line()),
                        )
                        .children(
                            // The form says which sentence changed.
                            (notice.warnings_of(id))
                                .filter(|warning| {
                                    !matches!(warning, ExcerptWarning::SentenceChanged { .. })
                                })
                                .map(|warning| small(bardo.excerpt_warning_text(warning), WARNING)),
                        ),
                )
                .children(self.excerpt_sound(id, cx))
                .children(self.excerpt_form(id, cx))
                .child(
                    h_flex().child(
                        bordered("excerpt-take-off", tr(bardo, Text::ExcerptTakeOff))
                            .tooltip(kit::tip(tr(bardo, Text::ExcerptTakeOffHint)))
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.take_off(id, cx)
                            })),
                    ),
                )
                .into_any_element(),
        )
    }

    /// Whether excerpt `id`, which the cut plays, plays its own sound (#752)
    /// and how loud; that its file has none, for one that has none.
    pub(super) fn excerpt_sound(
        &self,
        id: CommentaryExcerptId,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let excerpts = self.excerpts()?;
        let timeline = self.editor.as_ref()?.view().timeline.as_ref()?;
        let sound = timeline.excerpt_sound(id)?;
        let says = |text: Text, ink| small(tr(bardo, text), ink);
        let heard = match excerpts.has_sound(excerpts.get(id)?.asset) {
            None => {
                let unknown = match self.excerpts_form.looked {
                    true => Text::ExcerptSoundUnread,
                    false => Text::ExcerptSoundUnknown,
                };
                return Some(says(unknown, TEXT_2).into_any_element());
            }
            Some(false) => return Some(says(Text::ExcerptSoundNone, TEXT_2).into_any_element()),
            Some(true) => timeline.mix().hears_excerpts(),
        };
        let ducks = timeline.mix().ducking.on;
        let set = |sound| EditAction::SetExcerptSound { excerpt: id, sound };
        let gain = |by: i16| {
            let gain = nudged(sound.gain, by)?;
            sound.on.then(|| set(ExcerptSound { gain, ..sound }))
        };
        Some(
            v_flex()
                .gap_1p5()
                .child(self.switch_row(
                    "excerpt-sound",
                    tr(bardo, Text::ExcerptSoundPlay),
                    sound.on,
                    set(ExcerptSound {
                        on: !sound.on,
                        ..sound
                    }),
                    cx,
                ))
                .children(sound.on.then(|| {
                    self.stepper(
                        "excerpt-gain",
                        tr(bardo, Text::EditorLevel),
                        bardo.decibels(sound.gain),
                        gain(-1),
                        gain(1),
                        cx,
                    )
                }))
                .children((sound.on && !heard).then(|| says(Text::ExcerptSoundNotHeard, WARNING)))
                .children(
                    (sound.on && heard && ducks).then(|| says(Text::ExcerptSoundHint, TEXT_3)),
                )
                .into_any_element(),
        )
    }

    /// The level of every excerpt's sound in the mix, and its mute, while
    /// one plays its own.
    fn excerpts_mix(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let mix = self.excerpts_playing()?;
        let heard = (self.editor.as_ref()?.view().timeline.as_ref()?.mix()).hears_excerpts();
        let gain = |by: i16| {
            let gain = nudged(mix.gain, by)?;
            Some(EditAction::SetExcerptMix(ExcerptMix { gain, ..mix }))
        };
        Some(
            v_flex()
                .gap_1p5()
                .py_2()
                .border_y_1()
                .border_color(color(HAIRLINE))
                .child(label(tr(bardo, Text::ExcerptsSoundTitle), TEXT_2))
                .child(self.stepper(
                    "excerpts-gain",
                    tr(bardo, Text::EditorLevel),
                    bardo.decibels(mix.gain),
                    gain(-1),
                    gain(1),
                    cx,
                ))
                .child(self.switch_row(
                    "excerpts-mute",
                    tr(bardo, Text::EditorMute),
                    mix.muted,
                    EditAction::SetExcerptMix(ExcerptMix {
                        muted: !mix.muted,
                        ..mix
                    }),
                    cx,
                ))
                .children((!heard).then(|| small(tr(bardo, Text::ExcerptSoundNotHeard), WARNING)))
                .into_any_element(),
        )
    }

    /// The excerpts' place in the mix, while the cut has one that plays its
    /// sound.
    pub(super) fn excerpts_playing(&self) -> Option<ExcerptMix> {
        let timeline = self.editor.as_ref()?.view().timeline.as_ref()?;
        (!timeline.excerpt_sounds().is_empty()).then(|| timeline.mix().excerpts)
    }

    /// The form of excerpt `id`: the sentences that comment on it, none
    /// ticked by Bardo, and what it is for. Each change is kept at once.
    pub(super) fn excerpt_form(
        &self,
        id: CommentaryExcerptId,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let excerpts = self.excerpts()?;
        let excerpt = excerpts.get(id)?;
        let (held, lost) = excerpt.ties_among(&excerpts.sentences);
        let (sentences, near) = excerpts.sentences_for(id);
        let all = self.excerpts_form.all_sentences || near == 0;
        let ticked =
            |sentence: &SpokenSentence| held.iter().any(|held| held.place == sentence.place);
        let line = |sentence: &SpokenSentence| {
            let on = ticked(sentence);
            let place = sentence.place;
            let tie = sentence.tie();
            let sentences = excerpts.sentences.clone();
            tool_button(("excerpt-sentence", place), sentence.text.clone(), true, on)
                .switched(on)
                .h_auto()
                .w_full()
                .py_1()
                .items_start()
                .justify_start()
                .child(
                    div()
                        .flex_none()
                        .mt(px(2.))
                        .size(px(14.))
                        .rounded(px(3.))
                        .border_1()
                        .border_color(color(if on { ACCENT } else { TEXT_3 }))
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(on, |tick| {
                            tick.bg(color(ACCENT))
                                .child(icon(IconName::Check, APP).size_3())
                        }),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(SharedString::from(sentence.text.clone())),
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    let (tie, sentences) = (tie.clone(), &sentences);
                    this.describe(
                        id,
                        |_, ties| {
                            if on {
                                ties.retain(|known| {
                                    (bardo_app::bardo_domain::held(known, sentences))
                                        .is_none_or(|sentence| sentence.place != place)
                                });
                            } else {
                                ties.push(tie);
                            }
                        },
                        cx,
                    );
                }))
        };
        let near_lines = sentences.iter().take(near).map(|sentence| line(sentence));
        // Those ticked show wherever they are.
        let rest: Vec<_> = (sentences.iter().skip(near))
            .filter(|sentence| all || ticked(sentence))
            .map(|sentence| line(sentence))
            .collect();
        let more = (near > 0 && sentences.len() > near).then(|| {
            let says = if all {
                bardo.text(Text::ExcerptSentencesShowFewer).into_owned()
            } else {
                bardo.text_with(
                    Text::ExcerptSentencesShowAll,
                    &[("n", &sentences.len().to_string())],
                )
            };
            tool_button("excerpt-sentences-all", says.clone(), true, false)
                .w_full()
                .border_1()
                .border_color(color(OUTLINE))
                .child(SharedString::from(says))
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.excerpts_form.all_sentences = !this.excerpts_form.all_sentences;
                    cx.notify();
                }))
        });
        let lost_lines = lost.into_iter().enumerate().map(|(index, tie)| {
            let words = bardo.text_with(Text::ExcerptQuoted, &[("words", &tie)]);
            v_flex()
                .gap_1()
                .child(small(
                    bardo.text_with(Text::ExcerptLostTies, &[("words", &words)]),
                    WARNING,
                ))
                .child(
                    h_flex().child(
                        bordered(("excerpt-drop-tie", index), tr(bardo, Text::ExcerptDropTie))
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.describe(
                                    id,
                                    |_, ties| ties.retain(|known| known.text != tie),
                                    cx,
                                )
                            })),
                    ),
                )
        });
        let kinds = PurposeKind::ALL
            .into_iter()
            .enumerate()
            .map(|(index, kind)| {
                let on = excerpt.purpose.kind == Some(kind);
                tool_button(
                    ("excerpt-purpose", index),
                    tr(bardo, Text::ExcerptPurposeName(kind)),
                    true,
                    on,
                )
                .chosen(on)
                .when(!on, |button| {
                    button.border_1().border_color(color(HAIRLINE))
                })
                .child(tr(bardo, Text::ExcerptPurposeName(kind)))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.describe(id, |purpose, _| purpose.kind = (!on).then_some(kind), cx)
                }))
            });
        let typed = self.excerpts_form.words.read(cx).value();
        let too_long = self.excerpts_form.too_long || typed.chars().count() > PURPOSE_WORDS_MAX;
        let words_label = tr(bardo, Text::ExcerptPurposeWords);
        let words = div()
            .relative()
            // The field keeps the focus a click gives it.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(kit::reached(
                Textarea::new(&self.excerpts_form.words)
                    .aria_label(words_label.clone())
                    .small()
                    .bg(color(APP))
                    .text_color(color(TEXT))
                    .border_color(color(OUTLINE)),
                &self.excerpts_form.words,
            ))
            // The field would write its own in the app's ink.
            .children(typed.is_empty().then(|| {
                div()
                    .absolute()
                    .inset_0()
                    .px_2()
                    .flex()
                    .items_center()
                    .overflow_hidden()
                    .child(label(tr(bardo, Text::ExcerptPurposePlaceholder), TEXT_3))
            }));
        Some(
            v_flex()
                .gap_3()
                .child(
                    v_flex()
                        .gap_1()
                        .child(label(tr(bardo, Text::ExcerptSentences), TEXT_3))
                        .children(lost_lines)
                        .children(
                            sentences
                                .is_empty()
                                .then(|| small(tr(bardo, Text::ExcerptSentencesNone), TEXT_2)),
                        )
                        .children(
                            (near > 0)
                                .then(|| small(tr(bardo, Text::ExcerptSentencesNear), TEXT_3)),
                        )
                        .child(grouped(
                            Ways::Column,
                            v_flex()
                                .gap_1()
                                .children(near_lines)
                                .children(
                                    (near > 0 && !rest.is_empty()).then(|| {
                                        small(tr(bardo, Text::ExcerptSentencesRest), TEXT_3)
                                    }),
                                )
                                .children(rest)
                                .children(more),
                        )),
                )
                .child(
                    v_flex()
                        .gap_1()
                        .child(label(tr(bardo, Text::ExcerptPurpose), TEXT_3))
                        .child(grouped(
                            Ways::Both,
                            h_flex().flex_wrap().gap_1().children(kinds),
                        ))
                        .child(small(words_label, TEXT_3))
                        .child(words)
                        .children(
                            too_long.then(|| small(tr(bardo, Text::ExcerptPurposeTooLong), ERROR)),
                        ),
                )
                .into_any_element(),
        )
    }
}

/// The file and the moment an excerpt off the cut starts with.
fn shown_first(excerpt: &CommentaryExcerpt) -> Option<(MediaAssetId, Duration)> {
    Some((excerpt.asset, excerpt.stretches.first()?.start))
}
