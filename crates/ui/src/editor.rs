//! The editor screen (#19's approved design, `docs/design/editor.md`): top
//! bar, bin, preview and inspector, and the timeline below. It renders
//! `bardo_app::Editor` state only: the cut, the proxies' progress, the
//! playhead and the selection; edits go through `Bardo::edit`. Preview pictures come from `Editor::tick`,
//! called every frame while the preview plays; each becomes a `RenderImage`
//! and the previous one is dropped (ADR-0007).
//!
//! In a 9:16 cut, the selected clip's crop window shows over its whole
//! picture, dimmed around it, and dragging the window moves the crop; the
//! edit is made when the drag ends.
//!
//! A selected caption's text is edited in the inspector and applied on
//! Enter or when the field loses focus; the editor's shortcuts stay out of
//! the way while it has focus.
//!
//! The editor keeps its own dark look whatever the rest of the app uses:
//! the design's tokens are below, and amber marks only the playhead, the
//! selection and the primary button.

mod bridge;
mod bridge_notes;
mod excerpts;
mod footage_map;
mod framing;
#[cfg(test)]
mod keyboard_tests;
mod pacing;
mod retention;
mod suggestions;

pub(crate) use retention::{drop_lost, drop_place, drop_when};
mod timeline;
mod touches;
mod two_windows;

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bardo_app::bardo_domain::{
    AspectRatio, AudioLane, CaptionHighlight, CaptionStyle, DUCK_RANGE, Decibels, DepthFit,
    Ducking, Edge, FPS, Finish, GAIN_RANGE, Generation, ItemRef, LaneMix, MediaKind, Motion,
    MotionKind, MotionStrength, PerformedSync, Track, Transition, TransitionKind, TranslationShown,
    VideoProjectId, frame_time, timecode,
};
use bardo_app::{
    Bardo, BinRecording, ClipDepth, ClipMedia, ClipProblem, ClipShows, ClipView, Control,
    EditAction, Editor, EditorView, MediaTrouble, Pictured, SceneWaits, Side, Stage, Text,
    TourAnchor, VideoFrame, caption_look, highlight_colour,
};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Bounds, ClickEvent, Entity, EventEmitter, FocusHandle, Focusable as _, Hsla,
    ImageSource, Img, KeyDownEvent, ObjectFit, PathPromptOptions, Pixels, RenderImage,
    ScrollHandle, SharedString, Subscription, Task, Window, div, img, px, rgb,
};

use crate::appearance::{self, EditorColor};
use crate::guide;
use crate::icons::Lucide;
use crate::kit::{self, Press, Scrolls as _, Ways, grouped, press, press_on};
use crate::miniatures::MiniatureLoader;
use crate::narrated::place_name;
use crate::projects::design_line;
use crate::shell::tr;
use crate::tour::Anchored as _;

/// How often the screen checks the job queue for changes.
const POLL_EVERY: Duration = Duration::from_millis(100);
/// The narrowest editor with its side columns at full width: below it they
/// narrow, so the preview keeps some room, and the top bar leaves out the
/// way here and the length (issue #153).
const COMPACT_BELOW: f32 = 960.;
/// The lowest window whose preview can give a second line to what is said
/// over the timeline.
const LOW_BELOW: f32 = 720.;
/// The bin, on the left.
const BIN_WIDTH: f32 = 260.;
const COMPACT_BIN_WIDTH: f32 = 200.;
/// The inspector or the cut suggestions, on the right.
const SIDE_WIDTH: f32 = 320.;
const COMPACT_SIDE_WIDTH: f32 = 260.;
/// What one click of a level's − or + changes.
const GAIN_STEP: Decibels = Decibels::from_tenths(5);
const DUCK_STEP: Decibels = Decibels::from_tenths(10);
const FADE_STEP: Duration = Duration::from_millis(100);
/// What a cover over a performed clip starts at, steps by and reaches.
const COVER_LENGTH: Duration = Duration::from_secs(2);
const COVER_STEP: Duration = Duration::from_millis(500);
const COVER_LONGEST: Duration = Duration::from_secs(10);
/// The design's palette (`docs/design/editor.md`) by role. The colors
/// follow the interface theme (`appearance::EditorTokens`): Graphite under
/// light and base dark themes, the theme's own under dark terminal and high
/// contrast themes.
pub(crate) mod tokens {
    pub use crate::appearance::EditorColor;
    pub const APP: EditorColor = EditorColor::App;
    pub const PANEL: EditorColor = EditorColor::Panel;
    pub const RAISED: EditorColor = EditorColor::Raised;
    pub const RAISED_HOVER: EditorColor = EditorColor::RaisedHover;
    pub const HAIRLINE: EditorColor = EditorColor::Hairline;
    pub const OUTLINE: EditorColor = EditorColor::Outline;
    pub const TEXT: EditorColor = EditorColor::Text;
    pub const TEXT_2: EditorColor = EditorColor::Text2;
    pub const TEXT_3: EditorColor = EditorColor::Text3;
    pub const ACCENT: EditorColor = EditorColor::Accent;
    pub const WARNING: EditorColor = EditorColor::Warning;
    pub const ERROR: EditorColor = EditorColor::Error;
    pub const ERROR_FILL: EditorColor = EditorColor::ErrorFill;
    pub const VIDEO_FILL: EditorColor = EditorColor::VideoFill;
    pub const VIDEO_EDGE: EditorColor = EditorColor::VideoEdge;
    pub const NARRATION: EditorColor = EditorColor::Narration;
    pub const NARRATION_FILL: EditorColor = EditorColor::NarrationFill;
    pub const MUSIC: EditorColor = EditorColor::Music;
    pub const MUSIC_FILL: EditorColor = EditorColor::MusicFill;
    pub const SFX_FILL: EditorColor = EditorColor::SfxFill;
    pub const SFX_EDGE: EditorColor = EditorColor::SfxEdge;
    pub const CAPTIONS: EditorColor = EditorColor::Captions;
    pub const CAPTIONS_INK: EditorColor = EditorColor::CaptionsInk;
}

use tokens::*;

/// What the caption style swatches draw their sample on: a dark picture.
const CAPTION_SAMPLE_GROUND: u32 = 0x1C1C1E;

/// What a stepper or switch does when clicked.
type Click = Rc<dyn Fn(&mut EditorScreen, &mut Context<EditorScreen>)>;

/// The bin's tabs (caption styles live in the caption inspector).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BinTab {
    /// A highlight's text and rhythm (#713), in place of the scenes.
    Touches,
    Scenes,
    Media,
}

/// What the editor asks of the window around it.
pub enum EditorEvent {
    /// Back to the projects screen.
    Close,
    /// Show or hide the jobs panel.
    ToggleJobs,
    /// Back to the projects screen, at the project's render review.
    Render,
    /// Back to the projects screen, at scene `n` on Scenes (#473).
    OpenScene(usize),
    /// Back to the projects screen, at the video's music (#856).
    OpenMusic,
}

pub struct EditorScreen {
    bardo: Entity<Bardo>,
    editor: Option<Editor>,
    error: Option<Text>,
    /// What the last reading of the editor failed with: it goes once a
    /// reading works, and nothing else said in `error` does (#965).
    unread: Option<Text>,
    /// The picture shown in the preview.
    frame: Option<Arc<RenderImage>>,
    /// The whole picture under the playhead, for the shot in hand (#710).
    whole: Option<Arc<RenderImage>>,
    focus: FocusHandle,
    /// The timeline's tracks, a Tab stop whose keys are the editor's.
    tracks_focus: FocusHandle,
    timeline: timeline::TimelineState,
    revision: u64,
    /// The selected caption, as the user types it: what is said and its
    /// translation, by [`CaptionText`].
    caption_fields: [CaptionField; 2],
    crop_drag: Option<framing::CropDrag>,
    /// Where the picture behind a crop window is drawn.
    framing_box: Rc<Cell<Bounds<Pixels>>>,
    /// The room there is for a picture and the frame made of it (#717).
    framing_stage: Rc<Cell<Bounds<Pixels>>>,
    bin_tab: BinTab,
    /// The last edit put footage before other clips: they play later now,
    /// and what is on the other tracks does not.
    footage_pushed: bool,
    /// Files chosen for import and not done yet.
    importing: usize,
    /// The file dialog and the imports it started.
    import_task: Option<Task<()>>,
    /// Files the last import refused, by name, and why.
    import_errors: Vec<(String, Text)>,
    cuts: suggestions::CutsState,
    retention: retention::RetentionState,
    /// The inspector's body, so a tour can scroll a control into view.
    inspector_scroll: ScrollHandle,
    /// The item the inspector was last drawn for.
    inspected: Option<ItemRef>,
    pacing_list: pacing::PacingList,
    excerpts_form: excerpts::ExcerptsForm,
    /// The scene picked to cover a performed clip with, by the clip's
    /// index: else the scene the playhead is over.
    cover_scene: Option<(usize, usize)>,
    /// How long a cover over a performed clip runs.
    cover_length: Duration,
    /// The AI bridge panel, while open on a cut.
    bridge: bridge::BridgeForm,
    /// The note for the model the bridge panel sends.
    bridge_note: Entity<InputState>,
    /// The notes typed and not sent, by their cut (#1013).
    bridge_notes: bridge_notes::BridgeNotes,
    /// A highlight's text and rhythm.
    touches: touches::TouchesForm,
    /// The footage map, while it is open (#477).
    map: Option<footage_map::FootageMapView>,
    /// The frames that stand for the scenes that are only a clip.
    scene_frames: MiniatureLoader,
    /// Pictures no longer shown, to free with the next drawing.
    stale_frames: Vec<Arc<RenderImage>>,
    _poll: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<EditorEvent> for EditorScreen {}

impl EditorScreen {
    pub fn new(
        bardo: Entity<Bardo>,
        project: VideoProjectId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let opened = bardo.read(cx).open_editor(project);
        let (editor, error) = match opened {
            Ok(editor) => (Some(editor), None),
            Err(error) => (None, Some(error.message())),
        };
        let revision = bardo.read(cx).jobs_revision();
        let poll = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL_EVERY).await;
                let alive = this.update(cx, |this, cx| this.poll(cx)).is_ok();
                if !alive {
                    break;
                }
            }
        });
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let caption_fields = CaptionText::ALL.map(|_| CaptionField {
            input: cx.new(|cx| InputState::new(window, cx)),
            loaded: None,
        });
        let bridge_note = cx.new(|cx| InputState::new(window, cx));
        let mut bridge_notes = bridge_notes::BridgeNotes::read(project, bardo.read(cx));
        bridge_notes.take_refused(cx);
        let touches = touches::TouchesForm::new(window, cx);
        let mut subscriptions: Vec<Subscription> = CaptionText::ALL
            .into_iter()
            .map(|text| {
                cx.subscribe_in(
                    &caption_fields[text as usize].input,
                    window,
                    move |this, _, event: &InputEvent, window, cx| match event {
                        InputEvent::PressEnter { .. } | InputEvent::Blur => {
                            this.apply_caption_text(text, window, cx)
                        }
                        _ => {}
                    },
                )
            })
            .collect();
        subscriptions.extend(touches.subscribe(cx));
        let excerpts_form = excerpts::ExcerptsForm::new(window, cx);
        subscriptions.push(excerpts_form.subscribe(window, cx));
        subscriptions.push(cx.subscribe(&bridge_note, Self::bridge_note_typed));
        // Closed with the window, or by Bardo itself for an update.
        subscriptions.push(cx.on_release(|this, cx| this.keep_bridge_notes(cx)));
        subscriptions.push(cx.on_app_quit(|this, cx| {
            this.keep_bridge_notes(cx);
            async {}
        }));
        let mut screen = Self {
            bardo,
            editor,
            error,
            unread: None,
            frame: None,
            whole: None,
            focus,
            tracks_focus: cx.focus_handle(),
            timeline: timeline::TimelineState::default(),
            revision,
            caption_fields,
            crop_drag: None,
            framing_box: Rc::default(),
            framing_stage: Rc::default(),
            bin_tab: BinTab::Scenes,
            footage_pushed: false,
            importing: 0,
            import_task: None,
            import_errors: Vec::new(),
            cuts: suggestions::CutsState::default(),
            retention: retention::RetentionState::default(),
            inspector_scroll: ScrollHandle::new(),
            inspected: None,
            pacing_list: pacing::PacingList::default(),
            excerpts_form,
            cover_scene: None,
            cover_length: COVER_LENGTH,
            bridge: bridge::BridgeForm::default(),
            bridge_note,
            bridge_notes,
            touches,
            map: None,
            scene_frames: MiniatureLoader::default(),
            stale_frames: Vec::new(),
            _poll: poll,
            _subscriptions: subscriptions,
        };
        screen.want_scene_frames(cx);
        screen.load_retention(cx);
        screen
    }

    fn show_translation(&mut self, shown: TranslationShown, cx: &mut Context<Self>) {
        let Self { bardo, editor, .. } = self;
        let Some(editor) = editor.as_mut() else {
            return;
        };
        self.error = (bardo.read(cx).show_translation(editor, shown))
            .err()
            .map(|error| error.message());
        cx.notify();
    }

    /// What the selected caption says in `text`'s language, with its index;
    /// `None` for a translation the captions do not have.
    fn selected_caption(&self, text: CaptionText) -> Option<(usize, String)> {
        let editor = self.editor.as_ref()?;
        let item = editor
            .selection()
            .filter(|item| item.track == Track::Captions)?;
        self.caption_says(text, item.index)
            .map(|says| (item.index, says))
    }

    fn caption_says(&self, text: CaptionText, index: usize) -> Option<String> {
        let captions = self.editor.as_ref()?.view().timeline.as_ref()?.captions();
        let caption = captions.lines().get(index)?;
        match text {
            CaptionText::Said => Some(caption.text.clone()),
            CaptionText::Translated => {
                captions.target()?;
                Some(caption.translation.clone().unwrap_or_default())
            }
        }
    }

    /// Saves what the field holds into the caption it was loaded from, if
    /// that caption is still there unchanged; a text the caption cannot take
    /// is put back as it was, and the banner says why.
    fn apply_caption_text(
        &mut self,
        text: CaptionText,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((index, loaded)) = self.caption_fields[text as usize].loaded.clone() else {
            return;
        };
        let input = self.caption_fields[text as usize].input.clone();
        let typed = input.read(cx).value().to_string();
        if typed == loaded || self.caption_says(text, index).as_ref() != Some(&loaded) {
            return;
        }
        let Self { bardo, editor, .. } = self;
        let Some(editor) = editor.as_mut() else {
            return;
        };
        let bardo = bardo.read(cx);
        let saved = match text {
            CaptionText::Said => bardo.set_caption_text(editor, index, &typed),
            CaptionText::Translated => bardo.set_translated_text(editor, index, &typed),
        };
        match saved {
            Ok(()) => self.error = None,
            Err(error) => {
                self.error = Some(error.message());
                input.update(cx, |input, cx| input.set_value(loaded, window, cx));
            }
        }
        self.caption_fields[text as usize].loaded = None;
        cx.notify();
    }

    /// Loads the selected caption into the field when the selection or its
    /// text changes, after saving what was typed for the one before. What
    /// the user is typing stays while the field has focus.
    fn sync_caption_input(
        &mut self,
        text: CaptionText,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let selected = self.selected_caption(text);
        let field = &self.caption_fields[text as usize];
        if selected == field.loaded {
            return;
        }
        let same_caption = selected.as_ref().map(|(index, _)| index)
            == field.loaded.as_ref().map(|(index, _)| index);
        let input = field.input.clone();
        let typing = input.focus_handle(cx).is_focused(window);
        if same_caption && typing {
            return;
        }
        if !same_caption {
            self.apply_caption_text(text, window, cx);
            // Clicks on the timeline keep the focus where it was; once
            // another item is picked, the keys go back to the editor.
            if typing {
                window.focus(&self.focus, cx);
            }
        }
        let selected = self.selected_caption(text);
        let says = selected
            .as_ref()
            .map_or_else(String::new, |(_, says)| says.clone());
        input.update(cx, |input, cx| input.set_value(says, window, cx));
        self.caption_fields[text as usize].loaded = selected;
    }

    /// Reads the editor again when jobs moved (proxies, new scene media).
    fn poll(&mut self, cx: &mut Context<Self>) {
        let revision = self.bardo.read(cx).jobs_revision();
        let moved = revision != self.revision;
        if moved {
            self.revision = revision;
            self.reload(cx);
        }
        self.poll_map(moved, cx);
        if self.bridge_notes.keep_due(self.bardo.read(cx)) {
            cx.notify();
        }
    }

    /// A run ahead took a step: it may have put its music in this cut (#865),
    /// which is no job, and an edit of the cut as it was would lose it.
    pub fn runs_moved(&mut self, cx: &mut Context<Self>) {
        self.reload(cx);
    }

    /// Reads the editor again now, for media imported meanwhile, and the
    /// YouTube post's curve, for a metrics sync.
    fn reload(&mut self, cx: &mut Context<Self>) {
        let Self { bardo, editor, .. } = self;
        if let Some(editor) = editor.as_mut() {
            let unread = bardo
                .read(cx)
                .refresh_editor(editor)
                .err()
                .map(|error| error.message());
            if unread.is_some() || self.error == self.unread {
                self.error = unread;
            }
            self.unread = unread;
        }
        self.want_scene_frames(cx);
        self.load_retention(cx);
        cx.notify();
    }

    /// Has the frames made that stand for the scenes that are only a clip.
    fn want_scene_frames(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = self.editor.as_ref() else {
            return;
        };
        let frames: Vec<_> = (editor.view().scenes.iter())
            .filter_map(|scene| scene.thumbnail.clone())
            .filter_map(|(clip, at)| Some((clip, at?)))
            .collect();
        let bardo = self.bardo.clone();
        self.scene_frames
            .want_frames(frames, &bardo, |this: &mut Self| &mut this.scene_frames, cx);
    }

    /// The picture of a scene in the bin or on its track, and how it fills
    /// its slot: a clip's frame is shown whole, since it may be all text.
    /// `None` while there is none or it is still being made.
    fn thumbnail(&self, thumbnail: Option<&Pictured>) -> Option<Img> {
        let (file, at) = thumbnail?;
        Some(match at {
            None => img(file.clone()).object_fit(ObjectFit::Cover),
            Some(at) => {
                img(self.scene_frames.ready_at(Some(file), *at)?).object_fit(ObjectFit::Contain)
            }
        })
    }

    /// Asks for files and imports each one off the UI thread, showing it in
    /// the bin as soon as it is in.
    fn import_media(&mut self, cx: &mut Context<Self>) {
        let Some(project) = self.editor.as_ref().map(Editor::project) else {
            return;
        };
        let bardo = self.bardo.read(cx);
        let import = match bardo.media_import(project) {
            Ok(import) => import,
            Err(error) => {
                self.error = Some(error.message());
                cx.notify();
                return;
            }
        };
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(tr(bardo, Text::EditorMediaImport)),
        });
        self.import_errors.clear();
        self.error = None;
        self.import_task = Some(cx.spawn(async move |this, cx| {
            let paths = match chosen.await {
                Ok(Ok(Some(paths))) => paths,
                Ok(Err(_)) => {
                    let _ = this.update(cx, |this, cx| {
                        this.error = Some(Text::FileDialogFailed);
                        this.import_task = None;
                        cx.notify();
                    });
                    return;
                }
                Ok(Ok(None)) | Err(_) => {
                    let _ = this.update(cx, |this, cx| {
                        this.import_task = None;
                        cx.notify();
                    });
                    return;
                }
            };
            let _ = this.update(cx, |this, cx| {
                this.importing = paths.len();
                cx.notify();
            });
            for path in paths {
                let name = path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let import = import.clone();
                let result = cx
                    .background_executor()
                    .spawn(async move { import.run(&path) })
                    .await;
                let alive = this.update(cx, |this, cx| {
                    this.importing = this.importing.saturating_sub(1);
                    if let Err(error) = result {
                        this.import_errors.push((name, error.message()));
                    }
                    this.reload(cx);
                });
                if alive.is_err() {
                    return;
                }
            }
            let _ = this.update(cx, |this, cx| {
                this.import_task = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Brings the recording the narration came from into the media, as an
    /// import of the user's own (#477).
    fn bring_in_recording(&mut self, recording: BinRecording, cx: &mut Context<Self>) {
        let Some(project) = self.editor.as_ref().map(Editor::project) else {
            return;
        };
        let import = match self.bardo.read(cx).media_import(project) {
            Ok(import) => import,
            Err(error) => {
                self.error = Some(error.message());
                cx.notify();
                return;
            }
        };
        self.import_errors.clear();
        self.error = None;
        self.importing = 1;
        self.import_task = Some(cx.spawn(async move |this, cx| {
            let BinRecording { name, path, .. } = recording;
            let file = name.clone();
            let result = cx
                .background_executor()
                .spawn(async move { import.run_named(&path, name) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.importing = 0;
                this.import_task = None;
                if let Err(error) = result {
                    this.import_errors.push((file, error.message()));
                }
                this.reload(cx);
            });
        }));
        cx.notify();
    }

    fn with_editor(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Editor)) {
        if let Some(editor) = self.editor.as_mut() {
            change(editor);
            cx.notify();
        }
    }

    fn toggle_play(&mut self, cx: &mut Context<Self>) {
        if let Some(editor) = self.editor.as_mut() {
            self.error = editor.toggle_play().err().map(|error| error.message());
            cx.notify();
        }
    }

    pub(crate) fn seek(&mut self, time: Duration, cx: &mut Context<Self>) {
        self.with_editor(cx, |editor| editor.seek(time));
    }

    /// [`Self::seek`] from a list or a button outside the timeline, which
    /// scrolls to show the playhead there.
    pub(crate) fn seek_into_view(&mut self, time: Duration, cx: &mut Context<Self>) {
        self.timeline.reveal(time);
        self.seek(time, cx);
    }

    pub(crate) fn select(&mut self, item: Option<ItemRef>, cx: &mut Context<Self>) {
        self.cover_scene = None;
        self.with_editor(cx, |editor| editor.select(item));
    }

    /// Makes an edit and shows why when it is not made.
    pub(crate) fn edit(&mut self, action: EditAction, cx: &mut Context<Self>) {
        // A scene picked to cover a clip belongs to the cut it was picked on.
        self.cover_scene = None;
        // How an excerpt sounds moves none.
        if !matches!(
            action,
            EditAction::SetExcerptSound { .. } | EditAction::SetExcerptMix(_)
        ) {
            self.excerpts_edited();
        }
        let back = (self.map.as_mut().zip(self.editor.as_ref()))
            .and_then(|(map, editor)| map.cut_edited(&action, editor.playhead()));
        let adds_footage = matches!(
            action,
            EditAction::PlaceStretch { .. }
                | EditAction::Place {
                    track: Track::Video,
                    ..
                }
        );
        let Self { bardo, editor, .. } = self;
        if let Some(editor) = editor.as_mut() {
            self.error = bardo
                .read(cx)
                .edit(editor, action)
                .err()
                .map(|error| error.message());
            self.footage_pushed =
                adds_footage && self.error.is_none() && editor.selected_clip_pushes();
            cx.notify();
        }
        if let Some(back) = back.filter(|_| self.error.is_none()) {
            self.seek_into_view(back, cx);
        }
    }

    /// Makes a new rough cut put the performed clips on, or not.
    fn set_performed_in_rough_cut(&mut self, on: bool, cx: &mut Context<Self>) {
        let Self { bardo, editor, .. } = self;
        if let Some(editor) = editor.as_mut() {
            self.error = bardo
                .read(cx)
                .set_performed_in_rough_cut(editor, on)
                .err()
                .map(|error| error.message());
            cx.notify();
        }
    }

    fn retry_proxies(&mut self, cx: &mut Context<Self>) {
        let Self { bardo, editor, .. } = self;
        if let Some(editor) = editor.as_mut() {
            self.error = bardo
                .read(cx)
                .retry_proxies(editor)
                .err()
                .map(|error| error.message());
            cx.notify();
        }
    }

    fn retry_depths(&mut self, cx: &mut Context<Self>) {
        let Self { bardo, editor, .. } = self;
        if let Some(editor) = editor.as_mut() {
            self.error = bardo
                .read(cx)
                .retry_depths(editor)
                .err()
                .map(|error| error.message());
            cx.notify();
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // The ring is on a button or in a field, not on the tracks.
        let on_control = kit::on_a_control(window, cx) && !self.tracks_focus.is_focused(window);
        // Out of the map's search; again, it is the map's.
        if event.keystroke.key == "escape" && self.types_in_map(window, cx) {
            window.focus(&self.focus, cx);
            return;
        }
        // Keys typed into the caption's text are the text's.
        let in_a_caption = (self.caption_fields.iter())
            .any(|field| field.input.focus_handle(cx).is_focused(window));
        if in_a_caption
            || self.bridge_note.focus_handle(cx).is_focused(window)
            || self.touches.is_typing(window, cx)
            || self.types_in_map(window, cx)
            || self.excerpts_form.is_typing(window, cx)
        {
            return;
        }
        let modifiers = event.keystroke.modifiers;
        let key = event.keystroke.key.as_str();
        if modifiers.control || modifiers.platform {
            match key {
                "z" if modifiers.shift => self.edit(EditAction::Redo, cx),
                "z" => self.edit(EditAction::Undo, cx),
                "y" => self.edit(EditAction::Redo, cx),
                "left" => self.select_beside(false, cx),
                "right" => self.select_beside(true, cx),
                _ => {}
            }
            return;
        }
        if modifiers.alt {
            match key {
                "left" => self.nudge_selection(-1, cx),
                "right" => self.nudge_selection(1, cx),
                _ => {}
            }
            return;
        }
        // A button's own keys: one of the library's lets them through.
        if on_control && matches!(key, "space" | "enter") {
            return;
        }
        if self.map_key(key, cx) || self.cut_key(key, cx) {
            return;
        }
        let reach = self.timeline.snap_reach();
        match key {
            "space" => self.toggle_play(cx),
            "s" => self.edit(EditAction::SplitAtPlayhead { reach }, cx),
            "t" => self.edit(EditAction::TransitionAtPlayhead, cx),
            "delete" | "backspace" => self.edit(EditAction::DeleteSelection, cx),
            "[" => self.trim_to_playhead(Edge::Start, cx),
            "]" => self.trim_to_playhead(Edge::End, cx),
            // Out of the buttons first.
            "escape" if on_control => window.focus(&self.tracks_focus, cx),
            "escape" if self.leave_cut(cx) => {}
            "escape" => self.select(None, cx),
            "up" | "down" if !on_control => {
                self.cover_scene = None;
                self.with_editor(cx, |editor| {
                    editor.select_across(key == "down");
                });
            }
            "left" => self.with_editor(cx, |editor| editor.step(-1)),
            "right" => self.with_editor(cx, |editor| editor.step(1)),
            "home" => self.seek(Duration::ZERO, cx),
            "end" => {
                let end = self
                    .editor
                    .as_ref()
                    .map_or(Duration::ZERO, |editor| editor.view().duration());
                self.seek(end, cx);
            }
            _ => {}
        }
    }

    /// Ctrl+← and Ctrl+→: the item beside the selected one, in sight.
    fn select_beside(&mut self, forward: bool, cx: &mut Context<Self>) {
        self.cover_scene = None;
        let to = (self.editor.as_mut()).and_then(|editor| editor.select_beside(forward));
        if let Some(at) = to {
            self.seek_into_view(at, cx);
        }
    }

    /// Moves the selected edge to the playhead (`[` and `]`).
    fn trim_to_playhead(&mut self, edge: Edge, cx: &mut Context<Self>) {
        let Some(editor) = self.editor.as_ref() else {
            return;
        };
        let Some(item) = editor.selection() else {
            self.error = Some(Text::EditorNothingToCut);
            cx.notify();
            return;
        };
        let to = editor.playhead();
        let reach = self.timeline.snap_reach();
        self.edit(
            EditAction::Trim {
                item,
                edge,
                to,
                reach,
            },
            cx,
        );
    }

    /// Alt+← and Alt+→: a clip one place earlier or later, an audio item
    /// one frame.
    fn nudge_selection(&mut self, by: i64, cx: &mut Context<Self>) {
        let Some(editor) = self.editor.as_ref() else {
            return;
        };
        let Some(item) = editor.selection() else {
            return;
        };
        let action = match item.track {
            Track::Video => {
                let Some(to) = item.index.checked_add_signed(by as isize) else {
                    return;
                };
                if to >= editor.view().clips.len() {
                    return;
                }
                EditAction::Reorder {
                    from: item.index,
                    to,
                }
            }
            // A highlight's voice goes where its picture goes.
            Track::Narration if editor.view().voice_is_tied() => return,
            Track::Narration | Track::Music | Track::Sfx => {
                let Some((at, _)) = editor.view().span(item) else {
                    return;
                };
                let to = if by < 0 {
                    at.saturating_sub(frame_time(1))
                } else {
                    at + frame_time(1)
                };
                EditAction::Move { item, to }
            }
            // A caption keeps to its words.
            Track::Captions => return,
        };
        self.edit(action, cx);
    }

    /// The video it works on; `None` when it could not be opened.
    pub fn project(&self) -> Option<VideoProjectId> {
        self.editor.as_ref().map(Editor::project)
    }

    /// Whether there is a cut to show: its tour is offered only then.
    pub fn has_content(&self) -> bool {
        self.editor.as_ref().is_some_and(|editor| {
            editor
                .view()
                .timeline
                .as_ref()
                .is_some_and(|timeline| !timeline.is_empty())
        })
    }

    /// A tour step or the guide shows over the editor: playback pauses
    /// under it, and nothing else changes.
    pub fn hold_for_tour(&mut self, cx: &mut Context<Self>) {
        self.stop_map();
        self.with_editor(cx, Editor::hold_for_tour);
    }

    /// Takes the keyboard back, after the guide or a tour over the editor.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.focus, cx);
    }

    /// Frees the preview's picture from the window's atlas; the shell calls
    /// it before closing the editor.
    pub fn release(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.keep_bridge_notes(cx);
        self.close_map(cx);
        let shown = [self.frame.take(), self.whole.take()].into_iter().flatten();
        for old in shown.chain(std::mem::take(&mut self.stale_frames)) {
            cx.drop_image(old, Some(window));
        }
    }

    /// Moves the preview on and swaps in a new picture when one is due.
    fn advance(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        if !editor.needs_ticks() {
            return;
        }
        let next = editor.tick(Instant::now()).and_then(as_image);
        let whole = editor.tick_whole().and_then(as_image);
        for (shown, next) in [(&mut self.frame, next), (&mut self.whole, whole)] {
            // Each frame is a new atlas entry; free the last one.
            if let Some(next) = next
                && let Some(old) = shown.replace(next)
            {
                cx.drop_image(old, Some(window));
            }
        }
        window.request_animation_frame();
    }
}

/// A decoded picture as the window draws it.
fn as_image(frame: VideoFrame) -> Option<Arc<RenderImage>> {
    let size = frame.size;
    // RenderImage holds BGRA in an RGBA-typed buffer; no swizzle.
    let buffer = image::RgbaImage::from_raw(size.width, size.height, frame.bgra)?;
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(buffer)])))
}

/// Whether the editor is narrower than [`COMPACT_BELOW`].
fn compact(cx: &App) -> bool {
    // The editor keeps its size (#408): its room is counted in px of the
    // window, not as the interface measures it.
    f32::from(crate::kit::scaled_px(crate::layout::room(cx).screen(0.))) < COMPACT_BELOW
}

fn bin_width(cx: &App) -> f32 {
    if compact(cx) {
        COMPACT_BIN_WIDTH
    } else {
        BIN_WIDTH
    }
}

fn side_width(cx: &App) -> f32 {
    if compact(cx) {
        COMPACT_SIDE_WIDTH
    } else {
        SIDE_WIDTH
    }
}

fn color(ink: EditorColor) -> Hsla {
    appearance::editor_color(ink)
}

/// A text label in the design's small UI size.
pub(crate) fn label(text: impl Into<SharedString>, ink: EditorColor) -> gpui_kit::Div {
    div()
        .text_size(px(12.))
        .text_color(color(ink))
        .whitespace_nowrap()
        .child(text.into())
}

/// The buttons to where `text`'s lack is solved, as the editor draws its
/// own: [`crate::kit::ways_out`] here.
pub(crate) fn ways_out(text: Text, bardo: &Bardo) -> Option<gpui_kit::Div> {
    let ways = bardo.ways_out(text);
    (!ways.is_empty()).then(|| {
        h_flex()
            .flex_wrap()
            .gap_1p5()
            .children(ways.into_iter().map(|way| {
                let code = way.code();
                tool_button(
                    SharedString::from(format!("way-out-{code}")),
                    crate::kit::words(way.label(), bardo),
                    true,
                    false,
                )
                .border_1()
                .border_color(color(OUTLINE))
                .debug_selector(|| format!("way-out-{code}"))
                .child(crate::kit::words(way.label(), bardo))
                .on_click(move |_, window, cx| guide::follow(way, window, cx))
            }))
    })
}

/// A refusal of the editor: its words and its way out, gone once it is
/// over.
pub(crate) fn refusal(text: Text, ink: EditorColor, bardo: &Bardo) -> gpui_kit::Div {
    v_flex()
        .gap_1p5()
        .items_start()
        .child(label(crate::kit::words(text, bardo), ink).whitespace_normal())
        .children(ways_out(text, bardo))
        .when(bardo.is_over(text), |line| line.hidden())
}

/// A piece drawn as the rest of the app is, on its ground and in its ink:
/// the editor stays dark under a light theme.
fn on_app_ground(piece: impl IntoElement, cx: &App) -> AnyElement {
    let theme = cx.theme();
    div()
        .rounded(px(4.))
        .bg(theme.background)
        .text_color(theme.foreground)
        .child(piece)
        .into_any_element()
}

/// How much of the cut is someone else's material (#444), on one line: past
/// the user's threshold too, what the networks' policies say of it waits
/// behind the mark, since the lines here take their room from the preview.
fn reuse_line(bardo: &Bardo, reuse: &bardo_app::ReuseNotice, cx: &App) -> gpui_kit::Div {
    let values = [
        ("percent", reuse.percent().to_string()),
        ("threshold", reuse.threshold.percent().to_string()),
    ];
    let values: Vec<(&str, &str)> = (values.iter())
        .map(|(name, value)| (*name, value.as_str()))
        .collect();
    let (line, more, mark, ink) = match reuse.over() {
        true => (
            Text::ReuseShareOver,
            Text::ReuseNoticeOver,
            (IconName::TriangleAlert, WARNING),
            WARNING,
        ),
        false => (
            Text::ReuseShareLine,
            Text::ReuseShareHint,
            (IconName::Info, TEXT_2),
            TEXT_2,
        ),
    };
    h_flex()
        .px_3()
        .py_1p5()
        .gap_2()
        .bg(color(RAISED))
        .border_b_1()
        .border_color(color(HAIRLINE))
        .child(icon(mark.0, mark.1))
        .child(label(SharedString::from(bardo.text_with(line, &values)), ink).min_w_0())
        .child(guide::info_inked(
            bardo,
            "reuse-share-info",
            (color(TEXT_2), color(RAISED_HOVER)),
            SharedString::from(bardo.text_with(more, &values)),
            guide::refs::EDITOR_REUSE,
            cx,
        ))
}

/// A flat toolbar button in the editor's look, 28 px high. The keyboard
/// reaches it ([`crate::kit::press`]): several together go in
/// [`grouped`], and one with only an icon is [`Press::tipped`].
pub(crate) fn tool_button(
    id: impl Into<gpui_kit::ElementId>,
    name: impl Into<SharedString>,
    enabled: bool,
    active: bool,
) -> Press {
    let base = press(id, name)
        .ringed(color(TEXT), px(4.))
        .h(px(28.))
        .min_w(px(28.))
        .px_2()
        .flex()
        .items_center()
        .justify_center()
        .gap_1()
        .rounded(px(4.))
        .text_size(px(12.));
    let base = if active {
        base.bg(color(RAISED_HOVER))
            .border_1()
            .border_color(color(OUTLINE))
            .text_color(color(TEXT))
    } else {
        base.text_color(color(if enabled { TEXT_2 } else { TEXT_3 }))
    };
    if enabled {
        base.cursor_pointer()
            .hover(|style| style.bg(color(RAISED_HOVER)))
    } else {
        base.opacity(0.5)
    }
}

fn icon(name: IconName, ink: EditorColor) -> Icon {
    Icon::new(name).size_4().text_color(color(ink))
}

/// What stands for the picture of a scene that has none: a picture's mark,
/// over what the scene waits for while it has nothing to show.
fn no_picture(bardo: &Bardo, waits: Option<SceneWaits>) -> gpui_kit::Div {
    let word = waits.map(|waits| match waits {
        SceneWaits::Composing => Text::EditorSceneToCompose,
        SceneWaits::Clip => Text::EditorSceneNoClip,
    });
    v_flex()
        .flex_none()
        .w(px(64.))
        .h(px(36.))
        .items_center()
        .justify_center()
        .rounded(px(3.))
        .bg(color(APP))
        .border_1()
        .border_color(color(OUTLINE))
        .child(
            Icon::new(Lucide::Image)
                .size(px(14.))
                .text_color(color(TEXT_3)),
        )
        .children(word.map(|word| {
            label(tr(bardo, word), TEXT_2)
                .text_size(px(10.))
                .line_height(px(13.))
        }))
}

/// `m:ss` for scene and clip lengths.
fn short_duration(duration: Duration) -> String {
    let tenths = duration.as_millis() / 100;
    format!("{}:{:02}.{}", tenths / 600, tenths / 10 % 60, tenths % 10)
}

impl EditorScreen {
    fn render_top_bar(&self, view: Option<&EditorView>, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let mono = cx.theme().mono_font_family.clone();
        let back = tool_button("editor-back", tr(bardo, Text::EditorBack), true, false)
            .child(icon(IconName::ChevronLeft, TEXT_2))
            .child(tr(bardo, Text::EditorBack))
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(EditorEvent::Close)));
        let breadcrumb = view.map(|view| {
            h_flex()
                .gap_2()
                .min_w_0()
                .overflow_hidden()
                .child(label(view.channel_name.clone(), TEXT_2))
                .child(label("›", TEXT_3))
                .child(
                    label(view.project.title.clone(), TEXT)
                        .overflow_hidden()
                        .text_ellipsis(),
                )
        });
        let status = view.map(|view| {
            label(
                bardo.text_with(
                    Text::EditorDuration,
                    &[
                        ("duration", &short_duration(view.duration())),
                        ("fps", &FPS.to_string()),
                    ],
                ),
                TEXT_3,
            )
            .font_family(mono.clone())
        });
        let jobs_label = view.and_then(|view| {
            if view.is_building() {
                Some(bardo.text_with(
                    Text::EditorJobsProxies,
                    &[
                        ("ready", &view.proxies_ready.to_string()),
                        ("total", &view.proxies_total.to_string()),
                    ],
                ))
            } else if view.is_reading_depth() {
                let (total, ready) = view.depths();
                Some(bardo.text_with(
                    Text::EditorJobsDepths,
                    &[("ready", &ready.to_string()), ("total", &total.to_string())],
                ))
            } else if view.has_failed_depth()
                || view
                    .job
                    .as_ref()
                    .is_some_and(|job| job.state() == bardo_app::bardo_domain::JobState::Failed)
            {
                Some(bardo.text(Text::EditorJobFailed).into_owned())
            } else {
                None
            }
        });
        let working = view.is_some_and(|view| view.is_building() || view.is_reading_depth());
        let failed = !working && jobs_label.is_some();
        let jobs_line = jobs_label
            .map(SharedString::from)
            .unwrap_or_else(|| tr(bardo, Text::EditorJobsIdle));
        let jobs = tool_button("editor-jobs", jobs_line.clone(), true, false)
            .when(working, |button| {
                button.child(
                    div()
                        .flex_none()
                        .size(px(6.))
                        .rounded_full()
                        .bg(color(ACCENT)),
                )
            })
            .when(failed, |button| {
                button.child(
                    div()
                        .flex_none()
                        .size(px(6.))
                        .rounded_full()
                        .bg(color(ERROR)),
                )
            })
            .child(jobs_line)
            .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(EditorEvent::ToggleJobs)));
        let can_undo = self.editor.as_ref().is_some_and(Editor::can_undo);
        let can_redo = self.editor.as_ref().is_some_and(Editor::can_redo);
        let undo = tool_button("editor-undo", tr(bardo, Text::EditorUndo), can_undo, false)
            .tipped()
            .child(icon(IconName::Undo, if can_undo { TEXT_2 } else { TEXT_3 }))
            .when(can_undo, |button| {
                button.on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.edit(EditAction::Undo, cx);
                }))
            });
        let redo = tool_button("editor-redo", tr(bardo, Text::EditorRedo), can_redo, false)
            .tipped()
            .child(icon(IconName::Redo, if can_redo { TEXT_2 } else { TEXT_3 }))
            .when(can_redo, |button| {
                button.on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.edit(EditAction::Redo, cx);
                }))
            });
        // Hidden, not disabled, while there is nothing to render.
        let has_cut = view.is_some_and(|view| {
            view.timeline
                .as_ref()
                .is_some_and(|timeline| !timeline.is_empty())
        });
        let render = has_cut.then(|| {
            press("editor-render", tr(bardo, Text::EditorReviewRender))
                .ringed(color(TEXT), px(4.))
                .clear_ring()
                .h(px(28.))
                .px_3()
                .flex()
                .items_center()
                .rounded(px(4.))
                .text_size(px(12.))
                .bg(color(ACCENT))
                .text_color(color(APP))
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .cursor_pointer()
                .hover(|style| style.opacity(0.9))
                .child(tr(bardo, Text::EditorReviewRender))
                .on_click(cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(EditorEvent::Render)))
                .tour_anchor(
                    TourAnchor::Control(Control::EditorRender),
                    Side::Below,
                    None,
                )
        });
        // The editor's tour, part one or two, once there is a cut to show.
        let tour = bardo.stage_tour(Stage::Edit, has_cut).map(|tour| {
            let started = tour.tour;
            tool_button(
                "editor-tour",
                tr(bardo, Text::TourName(tour.tour)),
                true,
                false,
            )
            .child(
                Icon::new(Lucide::BookOpen)
                    .size_4()
                    .text_color(color(TEXT_2)),
            )
            .child(tr(bardo, Text::TourName(tour.tour)))
            .when(tour.new, |button| {
                button.child(
                    div()
                        .ml_1()
                        .px_1()
                        .rounded(px(3.))
                        .border_1()
                        .border_color(color(ACCENT))
                        .text_size(px(10.))
                        .text_color(color(ACCENT))
                        .child(tr(bardo, Text::TourNew)),
                )
            })
            .tooltip(crate::kit::tip("Shift+F1"))
            .on_click(move |_, window, cx| guide::start_tour(started, window, cx))
        });
        let bar = h_flex()
            .h(px(44.))
            .flex_none()
            .px_3()
            .gap_3()
            .items_center()
            .bg(color(PANEL))
            .border_b_1()
            .border_color(color(HAIRLINE))
            .child(back)
            .when(!compact(cx), |bar| {
                bar.children(breadcrumb).children(status)
            })
            .child(div().flex_1())
            .children(tour)
            .child(jobs)
            .child(
                h_flex()
                    .relative()
                    .gap_3()
                    .child(undo)
                    .child(redo)
                    .tour_anchor(TourAnchor::Control(Control::EditorUndo), Side::Below, None),
            )
            .children(render);
        grouped(Ways::Row, bar)
    }

    /// What the narration's track is called: a highlight's is the voice of
    /// the people in it.
    fn voice_name(&self) -> Text {
        if (self.editor.as_ref()).is_some_and(|editor| editor.view().voice_is_tied()) {
            Text::EditorTrackVoice
        } else {
            Text::EditorTrackNarration
        }
    }

    fn render_bin(&self, view: Option<&EditorView>, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let mono = cx.theme().mono_font_family.clone();
        let selected_scene = self.editor.as_ref().and_then(|editor| {
            editor
                .selected_clip()
                .and_then(|index| editor.view().clips[index].shows.scene())
        });
        // A highlight is one piece of video, with no scenes to list.
        let tied = view.is_some_and(EditorView::voice_is_tied);
        // Its text and rhythm are in their place; a narrated video has its
        // opening line there (#863), beside its scenes.
        let touches = view.is_some_and(EditorView::takes_an_opening_line);
        let open = match self.bin_tab {
            BinTab::Scenes if tied => BinTab::Touches,
            BinTab::Touches if !touches => BinTab::Scenes,
            open => open,
        };
        let tab = |id: &'static str, text: Text, which: BinTab| {
            tool_button(id, tr(bardo, text), true, open == which)
                .chosen(open == which)
                .child(tr(bardo, text))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.bin_tab = which;
                    cx.notify();
                }))
        };
        // In a narrow bin the tabs wrap to a second row.
        let tabs = h_flex()
            .flex_wrap()
            .gap_1()
            .px_2()
            .py_1()
            .min_h(px(36.))
            .items_center()
            .border_b_1()
            .border_color(color(HAIRLINE))
            .when(!tied, |tabs| {
                tabs.child(tab("bin-scenes", Text::EditorBinScenes, BinTab::Scenes).flex_none())
            })
            .when(touches, |tabs| {
                tabs.child(
                    tab("bin-touches", Text::TouchesTab, BinTab::Touches)
                        .flex_none()
                        .tour_anchor(
                            TourAnchor::Control(Control::EditorTouches),
                            Side::Right,
                            None,
                        ),
                )
            })
            .child(tab("bin-media", Text::EditorBinMedia, BinTab::Media).flex_none());
        let tabs = grouped(Ways::Both, tabs);
        if let (BinTab::Touches, Some(view)) = (open, view) {
            return self.render_touches(tabs, view, cx);
        }
        if open == BinTab::Media {
            return self.render_media_bin(tabs, view, cx);
        }
        let rows = view.map_or_else(Vec::new, |view| {
            view.scenes
                .iter()
                .map(|scene| {
                    let index = scene.index;
                    let clip = view
                        .clips
                        .iter()
                        .position(|clip| clip.shows == ClipShows::Scene(index));
                    let at = clip.map(|clip| view.clips[clip].at);
                    let selected = selected_scene == Some(index);
                    let thumbnail = match self.thumbnail(scene.thumbnail.as_ref()) {
                        Some(picture) => picture
                            .w(px(64.))
                            .h(px(36.))
                            .rounded(px(3.))
                            // Behind a frame of another shape.
                            .bg(color(APP))
                            .into_any_element(),
                        None => no_picture(bardo, scene.waits).into_any_element(),
                    };
                    let shows = match scene.design {
                        Some(design) => design_line(bardo, design),
                        None if scene.found => {
                            SharedString::from(bardo.text(Text::SceneCardFound).into_owned())
                        }
                        None => SharedString::from(scene.prompt.clone()),
                    };
                    let name =
                        bardo.text_with(Text::EditorSceneLabel, &[("n", &(index + 1).to_string())]);
                    press_on(h_flex(), ("bin-scene", index), name.clone())
                        .ringed(color(TEXT), px(4.))
                        .chosen(selected)
                        .gap_2()
                        .p_2()
                        .rounded(px(4.))
                        .items_start()
                        .cursor_pointer()
                        .when(selected, |row| {
                            row.bg(color(RAISED)).border_1().border_color(color(ACCENT))
                        })
                        .hover(|style| style.bg(color(RAISED)))
                        .child(thumbnail)
                        .child(
                            v_flex()
                                .min_w_0()
                                .flex_1()
                                .gap_0p5()
                                .child(
                                    h_flex()
                                        .justify_between()
                                        .gap_1()
                                        .child(label(name, TEXT))
                                        .child(
                                            label(short_duration(scene.duration), TEXT_3)
                                                .font_family(mono.clone()),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(color(TEXT_3))
                                        .line_clamp(2)
                                        .text_ellipsis()
                                        .child(shows),
                                ),
                        )
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            if let Some(at) = at {
                                this.seek_into_view(at, cx);
                            }
                            this.select(clip.map(ItemRef::video), cx);
                        }))
                })
                .collect()
        });
        v_flex()
            .w(px(bin_width(cx)))
            .flex_none()
            .h_full()
            .bg(color(PANEL))
            .border_r_1()
            .border_color(color(HAIRLINE))
            .child(tabs)
            .child(
                v_flex()
                    .id("bin-scroll")
                    .flex_1()
                    .min_h_0()
                    .scrolls_y()
                    .p_2()
                    .child(grouped(Ways::Column, v_flex().gap_1().children(rows))),
            )
            .into_any_element()
    }

    /// The Media tab: import files, see each one with its length and state,
    /// and put it on a track at the playhead.
    fn render_media_bin(
        &self,
        tabs: AnyElement,
        view: Option<&EditorView>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let mono = cx.theme().mono_font_family.clone();
        let editing = view.is_some_and(|view| view.timeline.is_some());
        let busy = self.import_task.is_some();
        let import = tool_button(
            "media-import",
            tr(bardo, Text::EditorMediaImport),
            !busy,
            false,
        )
        .border_1()
        .border_color(color(OUTLINE))
        .child(icon(IconName::Plus, TEXT_2))
        .child(tr(bardo, Text::EditorMediaImport))
        .when(!busy, |button| {
            button.on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.import_media(cx)))
        });
        let header = v_flex()
            .gap_1p5()
            .p_2()
            .border_b_1()
            .border_color(color(HAIRLINE))
            .child(h_flex().child(import))
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(color(TEXT_3))
                    .child(tr(bardo, Text::EditorMediaImportHint)),
            )
            .when(self.importing > 0, |header| {
                let importing = if self.importing == 1 {
                    bardo.text(Text::EditorMediaImportingOne).into_owned()
                } else {
                    bardo.text_with(
                        Text::EditorMediaImporting,
                        &[("count", &self.importing.to_string())],
                    )
                };
                header.child(label(importing, ACCENT))
            })
            .children(self.import_errors.iter().map(|(file, reason)| {
                div()
                    .text_size(px(11.))
                    .text_color(color(ERROR))
                    .child(SharedString::from(bardo.text_with(
                        Text::EditorMediaImportFailed,
                        &[("file", file), ("reason", &bardo.text(*reason))],
                    )))
            }));
        // Only once the narration has performed clips; it scrolls with the
        // files, so a short window still shows them.
        let performed_switch = view.filter(|view| view.has_performed).map(|view| {
            let on = view.performed_in_rough_cut;
            let click: Click = Rc::new(move |this: &mut Self, cx: &mut Context<Self>| {
                this.set_performed_in_rough_cut(!on, cx)
            });
            v_flex()
                .gap_1()
                .p_2()
                .child(self.switch(
                    "media-performed-rough-cut",
                    tr(bardo, Text::EditorMediaPerformedRoughCut),
                    on,
                    click,
                    cx,
                ))
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(color(TEXT_3))
                        .child(tr(bardo, Text::EditorMediaPerformedRoughCutHint)),
                )
        });
        let media = view.map_or(&[][..], |view| view.media.as_slice());
        let first_map = (media.iter().map(|media| &media.asset))
            .find(|asset| asset.is_mapped())
            .map(|asset| asset.id);
        let recording = view
            .and_then(|view| view.recording.as_ref())
            .map(|recording| self.render_recording(recording, busy, cx));
        let rows: Vec<AnyElement> = media
            .iter()
            .enumerate()
            .map(|(row, media)| {
                let asset = &media.asset;
                let audio = asset.kind == MediaKind::Audio;
                let mut kind = match asset.picture {
                    Some(picture) => format!(
                        "{} · {}×{}",
                        bardo.text(Text::EditorMediaVideo),
                        picture.width,
                        picture.height
                    ),
                    None => bardo.text(Text::EditorMediaAudio).into_owned(),
                };
                if let Some(take) = media.take {
                    kind = format!(
                        "{} · {kind}",
                        bardo.text_with(Text::EditorMediaTake, &[("n", &take.to_string())])
                    );
                }
                let state = match &media.media {
                    ClipMedia::Ready => None,
                    ClipMedia::Building => Some((Text::EditorProxyBuilding, TEXT_2)),
                    ClipMedia::Missing => Some((Text::EditorMediaMissing, ERROR)),
                    ClipMedia::ProxyFailed(_) => Some((Text::EditorProxyFailed, ERROR)),
                    ClipMedia::ProxyCancelled => Some((Text::EditorProxyCancelled, ERROR)),
                };
                let id = asset.id;
                // Footage for commentary goes on the cut in excerpts only,
                // picked on its map (#479).
                let in_excerpts = view
                    .and_then(|view| view.excerpts.as_ref())
                    .is_some_and(|excerpts| excerpts.takes(id));
                let place = |button: &'static str, text: Text, track: Track| {
                    tool_button((button, row), tr(bardo, text), editing, false)
                        .h(px(22.))
                        .border_1()
                        .border_color(color(HAIRLINE))
                        .child(tr(bardo, text))
                        .when(editing, |button| {
                            button.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.edit(EditAction::Place { asset: id, track }, cx);
                            }))
                        })
                };
                // One button per track the domain lets this kind of media on.
                // A take's clip goes where the cut plays its take.
                let put_on_cut = media.take.map(|_| {
                    tool_button(
                        ("media-put-on-cut", row),
                        tr(bardo, Text::EditorMediaPutOnCut),
                        editing,
                        false,
                    )
                    .h(px(22.))
                    .border_1()
                    .border_color(color(OUTLINE))
                    .child(tr(bardo, Text::EditorMediaPutOnCut))
                    .when(editing, |button| {
                        button.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.edit(EditAction::PutOnCut { asset: id }, cx);
                        }))
                    })
                });
                let open_map = (in_excerpts || asset.is_mapped()).then(|| {
                    let footage = asset.clone();
                    let button = tool_button(
                        ("media-map", row),
                        tr(
                            bardo,
                            if in_excerpts {
                                Text::ExcerptPick
                            } else {
                                Text::FootageOpen
                            },
                        ),
                        true,
                        self.maps(id),
                    )
                    .h(px(22.))
                    .border_1()
                    .border_color(color(OUTLINE))
                    .child(tr(
                        bardo,
                        if in_excerpts {
                            Text::ExcerptPick
                        } else {
                            Text::FootageOpen
                        },
                    ))
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, window, cx| {
                            if !this.maps(footage.id) {
                                this.open_map(footage.clone(), window, cx);
                            }
                        },
                    ));
                    if first_map == Some(id) {
                        button
                            .relative()
                            .tour_anchor(
                                TourAnchor::Control(Control::EditorFootage),
                                Side::Right,
                                None,
                            )
                            .into_any_element()
                    } else {
                        button.into_any_element()
                    }
                });
                let actions = h_flex()
                    .flex_wrap()
                    .gap_1()
                    .children(put_on_cut)
                    .children(open_map)
                    .children(asset.kind.tracks().iter().filter_map(|&track| {
                        if in_excerpts {
                            return None;
                        }
                        let (button, text) = match track {
                            Track::Music => ("media-music", Text::EditorMediaAddMusic),
                            Track::Sfx => ("media-sfx", Text::EditorMediaAddSfx),
                            Track::Video => ("media-video", Text::EditorMediaAddVideo),
                            Track::Narration | Track::Captions => return None,
                        };
                        Some(place(button, text, track))
                    }));
                v_flex()
                    .id(("bin-media", row))
                    .gap_1()
                    .p_2()
                    .rounded(px(4.))
                    .hover(|style| style.bg(color(RAISED)))
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(
                                div()
                                    .w(px(4.))
                                    .h(px(28.))
                                    .flex_none()
                                    .rounded(px(2.))
                                    .bg(color(if audio { MUSIC } else { VIDEO_EDGE })),
                            )
                            .child(
                                v_flex()
                                    .min_w_0()
                                    .flex_1()
                                    .child(
                                        label(asset.name.clone(), TEXT)
                                            .overflow_hidden()
                                            .text_ellipsis(),
                                    )
                                    .child(
                                        label(kind, TEXT_3)
                                            .text_size(px(11.))
                                            .overflow_hidden()
                                            .text_ellipsis(),
                                    ),
                            )
                            .child(
                                label(short_duration(asset.duration), TEXT_3)
                                    .font_family(mono.clone()),
                            ),
                    )
                    .children(
                        state.map(|(text, tint)| label(tr(bardo, text), tint).text_size(px(11.))),
                    )
                    .child(actions)
                    .into_any_element()
            })
            .collect();
        let empty = (rows.is_empty() && recording.is_none()).then(|| {
            div()
                .p_2()
                .text_size(px(12.))
                .text_color(color(TEXT_3))
                .child(tr(bardo, Text::EditorMediaEmpty))
        });
        v_flex()
            .w(px(bin_width(cx)))
            .flex_none()
            .h_full()
            .bg(color(PANEL))
            .border_r_1()
            .border_color(color(HAIRLINE))
            .child(tabs)
            .child(header)
            .child(
                v_flex()
                    .id("media-scroll")
                    .flex_1()
                    .min_h_0()
                    .scrolls_y()
                    .p_2()
                    .gap_1()
                    .children(performed_switch)
                    .children(recording)
                    .children(empty)
                    .child(grouped(Ways::Both, v_flex().gap_1().children(rows)))
                    .when(!media.is_empty(), |list| {
                        list.child(
                            div()
                                .px_2()
                                .text_size(px(11.))
                                .text_color(color(TEXT_3))
                                .child(tr(bardo, Text::EditorMediaAddHint)),
                        )
                    }),
            )
            .into_any_element()
    }

    /// The user's recording, which is no file of the media until it is
    /// brought in.
    fn render_recording(
        &self,
        recording: &BinRecording,
        busy: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let line = |text: SharedString| {
            div()
                .text_size(px(11.))
                .text_color(color(TEXT_3))
                .child(text)
        };
        let brought = recording.clone();
        v_flex()
            .gap_1()
            .p_2()
            .child(
                h_flex()
                    .justify_between()
                    .gap_2()
                    .child(label(tr(bardo, Text::FootageRecording), TEXT))
                    .child(
                        label(short_duration(recording.duration), TEXT_3)
                            .font_family(cx.theme().mono_font_family.clone()),
                    ),
            )
            .child(line(recording.name.clone().into()))
            .child(line(tr(bardo, Text::FootageRecordingHint)))
            .child(
                h_flex().child(
                    tool_button(
                        "media-recording",
                        tr(bardo, Text::FootageBringIn),
                        !busy,
                        false,
                    )
                    .h(px(22.))
                    .border_1()
                    .border_color(color(OUTLINE))
                    .child(tr(bardo, Text::FootageBringIn))
                    .when(!busy, |button| {
                        button.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.bring_in_recording(brought.clone(), cx)
                        }))
                    }),
                ),
            )
            .into_any_element()
    }

    fn render_preview(&self, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let mono = cx.theme().mono_font_family.clone();
        let editor = self.editor.as_ref();
        let aspect = editor.map_or(AspectRatio::Landscape, Editor::aspect);
        let has_cut = editor.is_some_and(|editor| editor.view().timeline.is_some());
        let aspects = h_flex()
            .relative()
            .flex_wrap()
            .gap_0p5()
            .p_0p5()
            .rounded(px(4.))
            .bg(color(APP))
            .children(
                [AspectRatio::Landscape, AspectRatio::Vertical]
                    .into_iter()
                    .enumerate()
                    .map(|(position, option)| {
                        let name = tr(bardo, Text::AspectRatioName(option));
                        let button = tool_button(
                            ("aspect", position),
                            name.clone(),
                            has_cut,
                            option == aspect,
                        )
                        .h(px(24.))
                        .chosen(option == aspect);
                        // Whole, they would take two lines from a narrow
                        // picture.
                        let button = match compact(cx) {
                            true => button.tipped().child(option.code()),
                            false => button.child(name),
                        };
                        button.when(has_cut && option != aspect, |button| {
                            button.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.edit(EditAction::SetAspect(option), cx);
                            }))
                        })
                    }),
            )
            .tour_anchor(
                TourAnchor::Control(Control::EditorAspect),
                Side::Below,
                None,
            );
        // The cut's finish, by name beside its icon (narrow enough for a
        // 640 px window): pressing it clears the selection and puts the
        // inspector back in place of the retention and the suggestions, so
        // it shows the finishes to pick from (#445).
        let finish = editor
            .and_then(|editor| editor.view().timeline.as_ref())
            .map(|timeline| timeline.finish());
        let finish_tip: SharedString = bardo
            .text_with(
                Text::EditorFinishButton,
                &[(
                    "finish",
                    &bardo.text(Text::FinishName(finish.unwrap_or_default())),
                )],
            )
            .into();
        let finish_button = tool_button("finish", finish_tip.clone(), has_cut, false)
            .h(px(24.))
            .border_1()
            .border_color(color(OUTLINE))
            .whitespace_nowrap()
            .child(
                Icon::new(Lucide::Palette)
                    .size_4()
                    .text_color(color(TEXT_2)),
            )
            .child(tr(bardo, Text::FinishName(finish.unwrap_or_default())))
            .tooltip(crate::kit::tip(finish_tip.clone()))
            .when(has_cut, |button| {
                button.on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    if let Some(editor) = this.editor.as_mut() {
                        editor.select(None);
                    }
                    if this.retention.on {
                        this.toggle_retention(cx);
                    }
                    if this.cuts.on {
                        this.toggle_cuts(cx);
                    }
                    cx.notify();
                }))
            })
            .tour_anchor(
                TourAnchor::Control(Control::EditorFinish),
                Side::Below,
                None,
            );
        // On a narrow preview the header and the transport wrap.
        let header = h_flex()
            .min_h(px(36.))
            .flex_wrap()
            .px_3()
            .py_1()
            .gap_2()
            .items_center()
            .border_b_1()
            .border_color(color(HAIRLINE))
            .child(grouped(Ways::Row, aspects))
            .child(finish_button)
            .child(div().flex_1())
            .child(
                div()
                    .px_1p5()
                    .py_0p5()
                    .rounded(px(3.))
                    .border_1()
                    .border_color(color(OUTLINE))
                    .child(label(
                        // The top bar counts those that are ready (#975).
                        tr(bardo, Text::EditorProxyBadge),
                        TEXT_2,
                    )),
            );

        let overlay = editor.and_then(|editor| self.preview_overlay(editor, cx));
        let picture = self.frame.clone().filter(|_| {
            editor.is_some_and(|editor| !editor.view().is_empty() && editor.can_play())
        });
        let framed = editor.and_then(|editor| self.framed_window(editor));
        let ratio = match (aspect, &framed) {
            (_, Some(framed)) => framed.ratio(),
            (AspectRatio::Vertical, None) => 9. / 16.,
            (AspectRatio::Landscape, None) => 16. / 9.,
        };
        // The frame takes the stage's height at the preview's shape; on a
        // narrow stage it is clipped to the width and the picture letterboxed.
        let frame = div()
            .relative()
            .h_full()
            .max_w_full()
            .aspect_ratio(ratio)
            .overflow_hidden()
            .bg(gpui_kit::black())
            .border_1()
            .border_color(color(HAIRLINE));
        let in_two = framed.as_ref().and_then(framing::FramedWindow::in_two);
        let frame = match framed {
            Some(framed) if let Some((shot, two)) = in_two => {
                self.render_two(framed, &shot, &two, picture, bardo, cx)
            }
            Some(framed) => self.render_framing(frame, framed, picture, bardo, cx),
            None => frame.children(picture.map(|image| {
                img(ImageSource::Render(image))
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(ObjectFit::Contain)
            })),
        }
        .children(overlay);
        let stage = div()
            .flex_1()
            .min_h_0()
            .p_4()
            .flex()
            .items_center()
            .justify_center()
            .bg(color(APP))
            .child(frame);

        let playing = editor.is_some_and(Editor::is_playing);
        let can_play = editor.is_some_and(Editor::can_play);
        let playhead = editor.map_or(Duration::ZERO, Editor::playhead);
        let duration = editor.map_or(Duration::ZERO, |editor| editor.view().duration());
        let buttons = h_flex()
            .gap_1()
            .child(
                tool_button(
                    "previous-frame",
                    tr(bardo, Text::EditorPreviousFrame),
                    can_play,
                    false,
                )
                .tipped()
                .named_at(Side::Above)
                .child(icon(IconName::ChevronLeft, TEXT_2))
                .when(can_play, |button| {
                    button.on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.with_editor(cx, |editor| editor.step(-1));
                    }))
                }),
            )
            .child(
                tool_button(
                    "play",
                    tr(
                        bardo,
                        if playing {
                            Text::EditorPause
                        } else {
                            Text::EditorPlay
                        },
                    ),
                    can_play,
                    false,
                )
                .tipped()
                .named_at(Side::Above)
                .w(px(36.))
                .child(icon(
                    if playing {
                        IconName::Pause
                    } else {
                        IconName::Play
                    },
                    if can_play { TEXT } else { TEXT_3 },
                ))
                .when(can_play, |button| {
                    button.on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_play(cx)))
                }),
            )
            .child(
                tool_button(
                    "next-frame",
                    tr(bardo, Text::EditorNextFrame),
                    can_play,
                    false,
                )
                .tipped()
                .named_at(Side::Above)
                .child(icon(IconName::ChevronRight, TEXT_2))
                .when(can_play, |button| {
                    button.on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.with_editor(cx, |editor| editor.step(1));
                    }))
                }),
            );
        let transport = h_flex()
            .min_h(px(44.))
            .flex_wrap()
            .px_3()
            .py_1()
            .gap_1()
            .items_center()
            .justify_center()
            .border_t_1()
            .border_color(color(HAIRLINE))
            .child(kit::grouped(kit::Ways::Row, buttons))
            // On the narrowest preview the length goes under the playhead.
            .child(
                h_flex()
                    .flex_wrap()
                    .justify_center()
                    .gap_x_1()
                    .ml_3()
                    .child(label(timecode(playhead), TEXT_2).font_family(mono.clone()))
                    .child(label(format!("/ {}", timecode(duration)), TEXT_2).font_family(mono)),
            );
        v_flex()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(color(PANEL))
            .child(header)
            .child(stage)
            .child(transport)
            .tour_anchor(
                TourAnchor::Control(Control::EditorPreview),
                Side::Right,
                None,
            )
            .into_any_element()
    }

    /// Lists the video's files, for one just added to them.
    pub fn show_media(&mut self, cx: &mut Context<Self>) {
        self.bin_tab = BinTab::Media;
        cx.notify();
    }

    /// What covers the preview: progress while proxies build, "Media
    /// offline" over a clip it cannot show, the empty state.
    fn preview_overlay(&self, editor: &Editor, cx: &App) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let view = editor.view();
        let centered = || {
            v_flex()
                .absolute()
                .inset_0()
                .gap_2()
                .px(px(8.))
                .items_center()
                .justify_center()
                .text_center()
                .bg(color(APP).opacity(0.85))
        };
        // A line that a narrow preview does not hold wraps.
        let line = |text: SharedString, ink| label(text, ink).max_w_full().whitespace_normal();
        if view.is_empty() {
            return Some(
                centered()
                    .child(
                        label(timecode(Duration::ZERO), TEXT_3)
                            .font_family(cx.theme().mono_font_family.clone()),
                    )
                    .into_any_element(),
            );
        }
        if !editor.can_play() {
            let fraction = if view.proxies_total == 0 {
                0.0
            } else {
                view.proxies_ready as f32 / view.proxies_total as f32
            };
            return Some(
                centered()
                    .child(line(tr(bardo, Text::EditorBuildingProxies), TEXT))
                    .child(
                        div()
                            .w(px(220.))
                            .max_w_full()
                            .h(px(4.))
                            .rounded_full()
                            .bg(color(RAISED_HOVER))
                            .child(
                                div()
                                    .h_full()
                                    .rounded_full()
                                    .bg(color(ACCENT))
                                    .w(gpui_kit::relative(fraction)),
                            ),
                    )
                    // A narrow editor's preview holds no more than the line above.
                    .children(
                        (!compact(cx)).then(|| line(tr(bardo, Text::EditorKeepEditing), TEXT_3)),
                    )
                    .into_any_element(),
            );
        }
        let clip = view
            .clip_at(editor.playhead())
            .map(|index| &view.clips[index])?;
        if !matches!(clip.media, ClipMedia::Missing | ClipMedia::ProxyFailed(_)) {
            return None;
        }
        Some(
            centered()
                .child(icon(IconName::TriangleAlert, ERROR))
                .child(line(tr(bardo, Text::EditorMediaOffline), TEXT))
                .children(clip.file.clone().map(|file| label(file, TEXT_3)))
                .into_any_element(),
        )
    }

    fn render_inspector(&self, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let mono = cx.theme().mono_font_family.clone();
        let selection = self.editor.as_ref().and_then(Editor::selection);
        let selected = self.editor.as_ref().and_then(|editor| {
            editor
                .selected_clip()
                .map(|index| editor.view().clips[index].clone())
        });
        let field = |name: Text, value: String| {
            h_flex()
                .justify_between()
                .gap_2()
                .child(label(tr(bardo, name), TEXT_3))
                .child(label(value, TEXT).font_family(mono.clone()))
        };
        let remove = || {
            tool_button(
                "inspector-remove",
                tr(bardo, Text::EditorRemove),
                true,
                false,
            )
            .border_1()
            .border_color(color(OUTLINE))
            .child(icon(IconName::Delete, TEXT_2))
            .child(tr(bardo, Text::EditorRemove))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.edit(EditAction::DeleteSelection, cx);
            }))
        };
        let shortcuts = || {
            div()
                .text_size(px(11.))
                .text_color(color(TEXT_3))
                .child(tr(bardo, Text::EditorShortcuts))
        };
        let audio = selection
            .filter(|item| item.track.is_audio())
            .and_then(|item| {
                let editor = self.editor.as_ref()?;
                let piece = editor
                    .view()
                    .timeline
                    .as_ref()?
                    .audio(item.track.lane()?)
                    .get(item.index)?
                    .clone();
                Some(piece)
            });
        // The imported file an audio item plays, by the name the user knows.
        let audio_name = audio.as_ref().and_then(|piece| {
            let editor = self.editor.as_ref()?;
            Some(editor.view().media_file(&piece.file)?.asset.name.clone())
        });
        let voice = self.voice_name();
        let audio_track =
            selection
                .filter(|item| item.track.is_audio())
                .map(|item| match item.track {
                    Track::Music => Text::EditorTrackMusic,
                    Track::Sfx => Text::EditorTrackSfx,
                    _ => voice,
                });
        let lane = self.editor.as_ref().and_then(|editor| {
            Some((
                editor.selected_lane()?,
                *editor.view().timeline.as_ref()?.mix(),
            ))
        });
        let section = |text: Text| label(tr(bardo, text), TEXT_3);
        // A highlight's voice is played as it was said.
        let tied = (self.editor.as_ref()).is_some_and(|editor| editor.view().voice_is_tied());
        let fades = selection
            .filter(|item| item.track.is_audio() && !(tied && item.track == Track::Narration))
            .zip(audio.as_ref())
            .map(|(item, piece)| {
                let (fade_in, fade_out) = piece.fades();
                let set = |fade_in: Duration, fade_out: Duration| EditAction::SetFades {
                    item,
                    fade_in,
                    fade_out,
                };
                let room = piece.duration.saturating_sub(fade_in + fade_out);
                v_flex()
                    .gap_1p5()
                    .child(section(Text::EditorFades))
                    .child(
                        self.stepper(
                            "fade-in",
                            tr(bardo, Text::EditorFadeIn),
                            short_duration(fade_in),
                            (!fade_in.is_zero())
                                .then(|| set(fade_in.saturating_sub(FADE_STEP), fade_out)),
                            (!room.is_zero()).then(|| set(fade_in + FADE_STEP.min(room), fade_out)),
                            cx,
                        ),
                    )
                    .child(
                        self.stepper(
                            "fade-out",
                            tr(bardo, Text::EditorFadeOut),
                            short_duration(fade_out),
                            (!fade_out.is_zero())
                                .then(|| set(fade_in, fade_out.saturating_sub(FADE_STEP))),
                            (!room.is_zero()).then(|| set(fade_in, fade_out + FADE_STEP.min(room))),
                            cx,
                        ),
                    )
            });
        let caption = selection.filter(|item| item.track == Track::Captions);
        let body = match (caption, selected, audio, lane) {
            (Some(item), ..) => self.render_caption_inspector(item, cx),
            (None, None, None, Some((lane, mix))) => self.render_lane_inspector(lane, mix, cx),
            (None, None, Some(piece), _) => v_flex()
                .p_3()
                .gap_3()
                .child(
                    v_flex()
                        .gap_1()
                        .child(
                            div()
                                .text_size(px(13.))
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(color(TEXT))
                                .child(tr(bardo, audio_track.unwrap_or(voice))),
                        )
                        .children(audio_name.map(|name| label(name, TEXT_2))),
                )
                .child(
                    v_flex()
                        .gap_1p5()
                        .child(field(Text::EditorIn, timecode(piece.at)))
                        .child(field(Text::EditorOut, timecode(piece.end())))
                        .child(field(Text::EditorLength, short_duration(piece.duration)))
                        .child(field(Text::EditorSourceIn, timecode(piece.start))),
                )
                .children(fades)
                .child(
                    v_flex()
                        .gap_1()
                        .child(label(tr(bardo, Text::EditorFile), TEXT_3))
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(color(TEXT_2))
                                .font_family(mono.clone())
                                .child(SharedString::from(piece.file)),
                        ),
                )
                .child(remove())
                .child(shortcuts())
                .into_any_element(),
            (None, None, None, None) => v_flex()
                .flex_1()
                .gap_4()
                .p_3()
                .children(
                    self.cut_length()
                        .map(|length| field(Text::EditorLength, short_duration(length))),
                )
                .children({
                    let mut checks = [self.render_pacing_list(cx), self.render_excerpts_list(cx)];
                    if self.excerpts_form.first {
                        checks.reverse();
                    }
                    checks.into_iter().flatten()
                })
                .children(self.render_finish_controls(cx))
                .children(self.render_captions_look(cx).map(|look| {
                    v_flex()
                        .gap_1p5()
                        .child(label(tr(bardo, Text::EditorTrackCaptions), TEXT))
                        .child(look)
                }))
                .child(
                    div()
                        .pt_3()
                        .border_t_1()
                        .border_color(color(HAIRLINE))
                        .text_size(px(11.))
                        .text_color(color(TEXT_3))
                        .child(tr(bardo, Text::EditorInspectorEmpty)),
                )
                .into_any_element(),
            (None, Some(clip), _, _) => {
                // An excerpt's own form names its work and says if its sound
                // plays (#752).
                let excerpt = self.render_excerpt_controls(cx);
                let provenance = match excerpt {
                    Some(_) => Vec::new(),
                    None => provenance_lines(bardo, &clip),
                };
                let framing = (self.editor.as_ref())
                    .and_then(Editor::selected_clip)
                    .and_then(|index| self.render_framing_controls(index, cx));
                // Whom the frame shows is what there is to do in a
                // highlight's clip (#710).
                let (framing_first, framing) = match clip.shows {
                    ClipShows::Piece | ClipShows::Narrated(_) => (framing, None),
                    _ => (None, framing),
                };
                v_flex()
                    .p_3()
                    .gap_3()
                    .when(clip.media == ClipMedia::Missing, |body| {
                        body.child(
                            h_flex()
                                .gap_2()
                                .p_2()
                                .rounded(px(4.))
                                .bg(color(ERROR_FILL))
                                .border_1()
                                .border_color(color(ERROR))
                                .child(icon(IconName::TriangleAlert, ERROR))
                                .child(label(tr(bardo, Text::EditorMediaMissing), TEXT)),
                        )
                    })
                    .child(
                        v_flex()
                            .gap_1()
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                    .text_color(color(TEXT))
                                    .child(clip_name(bardo, &clip)),
                            )
                            .children(provenance.into_iter().map(|line| {
                                div()
                                    .text_size(px(12.))
                                    .text_color(color(TEXT_2))
                                    .child(SharedString::from(line))
                            }))
                            .children(clip.composed_scene.map(|composed| {
                                let scene = composed.scene;
                                h_flex().child(crate::kit::line_start(
                                    crate::kit::button(
                                        "editor-open-scene",
                                        tr(bardo, Text::SceneOpenInScenes),
                                        crate::kit::Rank::Quiet,
                                    )
                                    .on_click(cx.listener(
                                        move |_, _: &ClickEvent, _, cx| {
                                            cx.emit(EditorEvent::OpenScene(scene))
                                        },
                                    )),
                                ))
                            })),
                    )
                    .children(framing_first)
                    .children(excerpt)
                    .child(
                        v_flex()
                            .gap_1p5()
                            .child(field(Text::EditorIn, timecode(clip.at)))
                            .child(field(Text::EditorOut, timecode(clip.at + clip.duration)))
                            .child(field(Text::EditorLength, short_duration(clip.duration)))
                            .when(clip.is_clip, |fields| {
                                fields.child(field(Text::EditorSourceIn, timecode(clip.start)))
                            }),
                    )
                    .children(
                        self.editor
                            .as_ref()
                            .and_then(Editor::selected_clip)
                            .and_then(|index| self.render_performed_controls(index, cx)),
                    )
                    .children(
                        self.editor
                            .as_ref()
                            .and_then(Editor::selected_clip)
                            .and_then(|index| self.render_transition_controls(index, cx)),
                    )
                    .children(
                        self.editor
                            .as_ref()
                            .and_then(Editor::selected_clip)
                            .and_then(|index| self.render_bridge_controls(index, cx)),
                    )
                    .children(
                        self.editor
                            .as_ref()
                            .and_then(Editor::selected_clip)
                            .and_then(|index| self.render_motion_controls(index, cx)),
                    )
                    .children(framing)
                    .children(
                        self.editor
                            .as_ref()
                            .and_then(Editor::selected_clip)
                            .and_then(|index| self.render_kept_as_is(index, cx)),
                    )
                    .children(clip.file.clone().map(|file| {
                        v_flex()
                            .gap_1()
                            .child(label(tr(bardo, Text::EditorFile), TEXT_3))
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(color(TEXT_2))
                                    .font_family(mono.clone())
                                    .child(SharedString::from(file)),
                            )
                    }))
                    .when(clip.shows.scene().is_some(), |body| {
                        body.child(
                            v_flex()
                                .gap_1()
                                .child(label(tr(bardo, Text::EditorNarrationLabel), TEXT_3))
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(color(TEXT_2))
                                        .child(SharedString::from(clip.text.clone())),
                                ),
                        )
                    })
                    .child(remove())
                    .child(shortcuts())
                    .into_any_element()
            }
        };
        v_flex()
            .w(px(side_width(cx)))
            .flex_none()
            .h_full()
            .bg(color(PANEL))
            .border_l_1()
            .border_color(color(HAIRLINE))
            .child(
                h_flex()
                    .h(px(36.))
                    .px_3()
                    .items_center()
                    .border_b_1()
                    .border_color(color(HAIRLINE))
                    .child(label(
                        tr(
                            bardo,
                            if lane.is_some() {
                                Text::EditorInspectorTrack
                            } else if caption.is_some() {
                                Text::EditorInspectorCaption
                            } else if selection.is_some_and(|item| item.track.is_audio()) {
                                Text::EditorInspectorAudio
                            } else if selection.is_some() {
                                Text::EditorInspectorClip
                            } else {
                                Text::EditorInspectorCut
                            },
                        ),
                        TEXT_2,
                    )),
            )
            .child(
                // A clip's controls run past a short window.
                div()
                    .id("inspector-body")
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .scrolls_y()
                    .track_scroll(&self.inspector_scroll)
                    .child(body),
            )
            // The editor covers the arrangement, so it tags its own inspector.
            .tour_anchor(TourAnchor::Inspector, Side::Left, None)
            .into_any_element()
    }

    /// A selected caption: its text, where it shows, the project's caption
    /// style and whether captions show at all.
    fn render_caption_inspector(&self, item: ItemRef, cx: &Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let mono = cx.theme().mono_font_family.clone();
        let Some(editor) = self.editor.as_ref() else {
            return div().into_any_element();
        };
        let Some(captions) = editor
            .view()
            .timeline
            .as_ref()
            .map(|timeline| timeline.captions())
        else {
            return div().into_any_element();
        };
        let span = editor.view().span(item);
        let field = |name: Text, value: String| {
            h_flex()
                .justify_between()
                .gap_2()
                .child(label(tr(bardo, name), TEXT_3))
                .child(label(value, TEXT).font_family(mono.clone()))
        };
        let hint = |text: Text| {
            div()
                .text_size(px(11.))
                .text_color(color(TEXT_3))
                .child(tr(bardo, text))
        };
        let section = |text: Text| label(tr(bardo, text), TEXT_3);
        let typed = |text: CaptionText, name: SharedString| {
            // The field keeps the focus a click gives it.
            div()
                .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| {
                    cx.stop_propagation()
                })
                .child(
                    // In the editor's dark look, not the app's.
                    kit::reached(
                        Input::new(&self.caption_fields[text as usize].input)
                            .aria_label(name)
                            .small()
                            .bg(color(APP))
                            .text_color(color(TEXT))
                            .border_color(color(OUTLINE)),
                        &self.caption_fields[text as usize].input,
                    ),
                )
        };
        // The other language they were translated into (#718): this line's
        // text in it, and how every caption shows.
        let target = captions.target().map(|language| {
            let language = bardo.text(Text::ContentLanguageName(language));
            let named = bardo.text_with(Text::EditorCaptionTranslation, &[("language", &language)]);
            v_flex()
                .gap_1p5()
                .child(label(SharedString::from(named.clone()), TEXT_3))
                .child(typed(CaptionText::Translated, named.into()))
                .child(hint(Text::EditorCaptionTranslationHint))
        });
        let said = match target {
            Some(_) => Text::EditorCaptionSpoken,
            None => Text::EditorCaptionText,
        };
        let shows = captions.translation().map(|has| {
            v_flex()
                .gap_1p5()
                .child(section(Text::CaptionsShow))
                .child(grouped(
                    Ways::Both,
                    h_flex().flex_wrap().gap_1().children(
                        TranslationShown::ALL
                            .into_iter()
                            .enumerate()
                            .map(|(ix, shown)| {
                                tool_button(
                                    ("caption-translation", ix),
                                    tr(bardo, Text::CaptionsShown(shown)),
                                    true,
                                    has.shown == shown,
                                )
                                .chosen(has.shown == shown)
                                .child(tr(bardo, Text::CaptionsShown(shown)))
                                .on_click(cx.listener(
                                    move |this, _: &ClickEvent, _, cx| {
                                        this.show_translation(shown, cx)
                                    },
                                ))
                            }),
                    ),
                ))
        });
        let remove = tool_button(
            "inspector-remove",
            tr(bardo, Text::EditorRemove),
            true,
            false,
        )
        .border_1()
        .border_color(color(OUTLINE))
        .child(icon(IconName::Delete, TEXT_2))
        .child(tr(bardo, Text::EditorRemove))
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
            this.edit(EditAction::DeleteSelection, cx);
        }));
        v_flex()
            .p_3()
            .gap_3()
            .child(
                div()
                    .text_size(px(13.))
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .text_color(color(TEXT))
                    .child(tr(bardo, Text::EditorInspectorCaption)),
            )
            .child(
                v_flex()
                    .gap_1()
                    .child(section(said))
                    .child(typed(CaptionText::Said, tr(bardo, said)))
                    .child(hint(Text::EditorCaptionTextHint)),
            )
            .children(target)
            .children(span.map(|(at, duration)| {
                v_flex()
                    .gap_1p5()
                    .child(field(Text::EditorIn, timecode(at)))
                    .child(field(Text::EditorOut, timecode(at + duration)))
                    .child(field(Text::EditorLength, short_duration(duration)))
            }))
            .children(shows)
            .children(self.render_captions_look(cx))
            .child(remove)
            .into_any_element()
    }

    /// How every caption of the cut looks: its style, the color of the
    /// spoken word and whether they show at all. In a caption's inspector
    /// and, with nothing selected, in the cut's.
    fn render_captions_look(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let captions = self.editor.as_ref()?.view().timeline.as_ref()?.captions();
        let section = |text: Text| label(tr(bardo, text), TEXT_3);
        let hint = |text: Text| {
            div()
                .text_size(px(11.))
                .text_color(color(TEXT_3))
                .child(tr(bardo, text))
        };
        let highlight = captions.highlight();
        let swatches = h_flex().gap_2().children(CaptionStyle::ALL.map(|style| {
            let look = caption_look(style);
            let picked = captions.style() == style;
            let name = tr(bardo, Text::CaptionStyleName(style));
            let sample = if look.uppercase {
                name.to_uppercase()
            } else {
                name.to_string()
            };
            let text = div()
                .px_1()
                .text_size(px(12.))
                .font_weight(if look.bold || look.uppercase {
                    gpui_kit::FontWeight::BOLD
                } else {
                    gpui_kit::FontWeight::NORMAL
                })
                .text_color(Hsla::from(rgb(look.words_fill(highlight))))
                .when_some(look.band, |text, (band, opacity, _)| {
                    text.bg(Hsla::from(rgb(band)).opacity(opacity))
                })
                .child(sample);
            // White, on a ground that is dark in every theme.
            press_on(
                v_flex(),
                ("caption-style", style as usize),
                tr(bardo, Text::CaptionStyleName(style)),
            )
            .ringed(gpui_kit::white(), px(4.))
            .chosen(picked)
            .flex_1()
            .h(px(48.))
            .items_center()
            .justify_center()
            .rounded(px(4.))
            .cursor_pointer()
            // Dark in every theme, as a picture under the captions:
            // their white letters show on light themes too.
            .bg(Hsla::from(rgb(CAPTION_SAMPLE_GROUND)))
            .border_1()
            .border_color(color(if picked { ACCENT } else { OUTLINE }))
            .when(picked, |swatch| swatch.border_2())
            .hover(|style| style.border_color(color(TEXT_2)))
            .child(text)
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.edit(EditAction::SetCaptionStyle(style), cx);
            }))
        }));
        // The spoken word's colour: off, or one of the highlight colours.
        let highlights = h_flex()
            .flex_wrap()
            .gap_1p5()
            .children(CaptionHighlight::ALL.map(|choice| {
                let picked = highlight == choice;
                let name = tr(bardo, Text::CaptionHighlightName(choice));
                let chip = press(("caption-highlight", choice as usize), name.clone())
                    .ringed(color(TEXT), px(4.))
                    .chosen(picked)
                    .h(px(28.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(4.))
                    .cursor_pointer()
                    .bg(color(VIDEO_FILL))
                    .border_1()
                    .border_color(color(if picked { ACCENT } else { OUTLINE }))
                    .when(picked, |chip| chip.border_2())
                    .hover(|style| style.border_color(color(TEXT_2)));
                let chip = match highlight_colour(choice) {
                    Some(lit) => chip
                        .w(px(28.))
                        .child(div().size(px(14.)).rounded_full().bg(Hsla::from(rgb(lit)))),
                    None => chip
                        .px_2()
                        .text_size(px(11.))
                        .text_color(color(TEXT_2))
                        .child(name.clone()),
                };
                // *Off* is a word already: only the colours are named.
                match highlight_colour(choice) {
                    Some(_) => chip.tipped(),
                    None => chip,
                }
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.edit(EditAction::SetCaptionHighlight(choice), cx);
                }))
            }));
        Some(
            v_flex()
                .gap_3()
                .child(
                    v_flex()
                        .gap_1p5()
                        .child(section(Text::EditorCaptionStyle))
                        .child(grouped(Ways::Row, swatches))
                        .child(hint(Text::EditorCaptionStyleHint)),
                )
                .child(
                    v_flex()
                        .gap_1p5()
                        .child(section(Text::EditorCaptionHighlight))
                        .child(grouped(Ways::Both, highlights))
                        .child(hint(Text::EditorCaptionHighlightHint)),
                )
                .child(self.switch_row(
                    "captions-shown-row",
                    tr(bardo, Text::EditorShowCaptions),
                    captions.shown(),
                    EditAction::ShowCaptions(!captions.shown()),
                    cx,
                ))
                .into_any_element(),
        )
    }

    /// How long the cut is; `None` with no cut.
    fn cut_length(&self) -> Option<Duration> {
        let view = self.editor.as_ref()?.view();
        view.timeline.as_ref().map(|_| view.duration())
    }

    /// A labelled value with − and + buttons that make `less` and `more`;
    /// a button with nothing to make is drawn disabled.
    fn stepper(
        &self,
        id: &'static str,
        name: SharedString,
        value: String,
        less: Option<EditAction>,
        more: Option<EditAction>,
        cx: &Context<Self>,
    ) -> AnyElement {
        let edit = |action: EditAction| -> Click {
            Rc::new(move |this: &mut Self, cx: &mut Context<Self>| this.edit(action, cx))
        };
        self.step_row(id, name, value, less.map(edit), more.map(edit), cx)
    }

    /// A name, a value and − and + buttons that do `less` and `more`
    /// (greyed out when `None`).
    fn step_row(
        &self,
        id: &'static str,
        name: SharedString,
        value: String,
        less: Option<Click>,
        more: Option<Click>,
        cx: &Context<Self>,
    ) -> AnyElement {
        let mono = cx.theme().mono_font_family.clone();
        let bardo = self.bardo.read(cx);
        let button = |suffix: usize, glyph: IconName, says: Text, click: Option<Click>| {
            tool_button(
                (id, suffix),
                bardo.text_with(says, &[("name", &name)]),
                click.is_some(),
                false,
            )
            .h(px(24.))
            .min_w(px(24.))
            .px_1()
            .border_1()
            .border_color(color(OUTLINE))
            .child(icon(glyph, TEXT_2).size_3())
            .when_some(click, |button, click| {
                button.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    click(this, cx);
                }))
            })
        };
        h_flex()
            .justify_between()
            .gap_2()
            // A long name takes a second line before the buttons go.
            .child(label(name.clone(), TEXT_3).min_w_0().whitespace_normal())
            .child(grouped(
                Ways::Row,
                h_flex()
                    .flex_none()
                    .gap_1()
                    .items_center()
                    .child(button(0, IconName::Minus, Text::EditorStepLess, less))
                    .child(
                        label(value, TEXT)
                            .font_family(mono)
                            .min_w(px(64.))
                            .text_center(),
                    )
                    .child(button(1, IconName::Plus, Text::EditorStepMore, more)),
            ))
            .into_any_element()
    }

    /// The cut's finish, with nothing selected: one chip per finish and
    /// what the one in use does (#445).
    fn render_finish_controls(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let timeline = self.editor.as_ref()?.view().timeline.as_ref()?;
        let set = timeline.finish();
        let chip = |n: usize, finish: Finish| {
            let active = finish == set;
            tool_button(
                ("finish-pick", n),
                tr(bardo, Text::FinishName(finish)),
                true,
                active,
            )
            .chosen(active)
            .h(px(24.))
            .border_1()
            .border_color(color(OUTLINE))
            .child(tr(bardo, Text::FinishName(finish)))
            .when(!active, |button| {
                button.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.edit(EditAction::SetFinish(finish), cx);
                }))
            })
        };
        Some(
            v_flex()
                .gap_1p5()
                .child(label(tr(bardo, Text::EditorFinishTitle), TEXT_3))
                .child(grouped(
                    Ways::Both,
                    h_flex()
                        .flex_wrap()
                        .gap_1()
                        .children(Finish::ALL.into_iter().enumerate().map(|(n, f)| chip(n, f))),
                ))
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(color(TEXT_3))
                        .child(tr(bardo, Text::FinishHint(set))),
                )
                .into_any_element(),
        )
    }

    /// *Keep as it is* for a selected clip, while the cut has a finish
    /// that grades (#445): the clip is then only conformed. A clip kept
    /// shows it under any finish, so it can be turned off: two pieces of a
    /// split clip join only when both are kept the same way.
    fn render_kept_as_is(&self, index: usize, cx: &Context<Self>) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let timeline = self.editor.as_ref()?.view().timeline.as_ref()?;
        let kept = timeline.video().get(index)?.kept_as_is;
        if !timeline.finish().grades() && !kept {
            return None;
        }
        let click: Click = Rc::new(move |this: &mut Self, cx: &mut Context<Self>| {
            this.edit(EditAction::SetKeptAsIs { index, kept: !kept }, cx);
        });
        Some(
            v_flex()
                .gap_1()
                .child(self.switch(
                    "clip-kept-as-is",
                    tr(bardo, Text::EditorKeepAsIs),
                    kept,
                    click,
                    cx,
                ))
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(color(TEXT_3))
                        .child(tr(bardo, Text::EditorKeepAsIsHint)),
                )
                .into_any_element(),
        )
    }

    /// The transition into a selected clip from the one before: a cut or
    /// one of the kinds, its length, and putting it on every cut. The first
    /// clip only says why it has none.
    fn render_transition_controls(&self, index: usize, cx: &Context<Self>) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let editor = self.editor.as_ref()?;
        let timeline = editor.view().timeline.as_ref()?;
        let item = timeline.video().get(index)?;
        let hint = |text: SharedString| {
            div()
                .text_size(px(11.))
                .text_color(color(TEXT_3))
                .child(text)
        };
        let section = v_flex()
            .gap_1p5()
            .child(label(tr(bardo, Text::EditorTransition), TEXT_3));
        if index == 0 {
            return Some(
                section
                    .child(hint(tr(bardo, Text::EditorTransitionFirst)))
                    .into_any_element(),
            );
        }
        let set = item.transition;
        let target =
            move |transition: Option<Transition>| EditAction::SetTransition { index, transition };
        // A kind picked on a cut takes the channel's length; on a
        // transition, the length it has.
        let base = set.unwrap_or(editor.view().transition);
        let chip = |id: usize, name: SharedString, choice: Option<Transition>| {
            let active = choice.map(|t| t.kind) == set.map(|t| t.kind);
            tool_button(("transition", id), name.clone(), true, active)
                .chosen(active)
                .h(px(24.))
                .border_1()
                .border_color(color(OUTLINE))
                .child(name)
                .when(!active, |button| {
                    button.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.edit(target(choice), cx);
                    }))
                })
        };
        let chips = h_flex()
            .flex_wrap()
            .gap_1()
            .child(chip(0, tr(bardo, Text::TransitionCut), None))
            .children(
                TransitionKind::ALL
                    .into_iter()
                    .enumerate()
                    .map(|(n, kind)| {
                        chip(
                            n + 1,
                            tr(bardo, Text::TransitionName(kind)),
                            Some(base.with_kind(kind)),
                        )
                    }),
            );
        let (value, less, more) = match set {
            Some(transition) => (
                bardo.seconds(transition.duration()),
                (transition.frames() > Transition::MIN_FRAMES)
                    .then(|| target(Some(transition.stepped(false)))),
                (transition.frames() < Transition::MAX_FRAMES)
                    .then(|| target(Some(transition.stepped(true)))),
            ),
            None => ("—".to_owned(), None, None),
        };
        // Short clips beside it play it cut short.
        let played = timeline
            .transition_into(index)
            .map_or(0, |played| played.frames());
        let short = set
            .filter(|transition| played < u64::from(transition.frames()))
            .map(|_| {
                let length = bardo.seconds(frame_time(played));
                hint(
                    bardo
                        .text_with(Text::EditorTransitionShort, &[("length", &length)])
                        .into(),
                )
            });
        let everywhere = tool_button(
            "transition-everywhere",
            tr(bardo, Text::EditorTransitionEverywhere),
            true,
            false,
        )
        .border_1()
        .border_color(color(OUTLINE))
        .child(tr(bardo, Text::EditorTransitionEverywhere))
        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
            this.edit(EditAction::TransitionEverywhere(set), cx);
        }));
        Some(
            section
                .child(grouped(Ways::Both, chips))
                .child(self.stepper(
                    "transition-length",
                    tr(bardo, Text::EditorTransitionLength),
                    value,
                    less,
                    more,
                    cx,
                ))
                .children(short)
                .child(hint(tr(bardo, Text::EditorTransitionHint)))
                .child(everywhere)
                .into_any_element(),
        )
    }

    /// A selected performed clip: whether it plays with the narration it
    /// was made from, putting it back in sync, and covering part of it
    /// with a scene picture from the playhead.
    fn render_performed_controls(&self, index: usize, cx: &Context<Self>) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let editor = self.editor.as_ref()?;
        let view = editor.view();
        let performance = view.clips.get(index)?.performance.as_ref()?;
        let hint = |text: SharedString| {
            div()
                .text_size(px(11.))
                .text_color(color(TEXT_3))
                .child(text)
        };
        let (state, ink) = sync_line(bardo, performance.sync);
        let off = matches!(performance.sync, PerformedSync::Off(_));
        let can_sync = off && performance.can_sync;
        let put_back = tool_button(
            "performed-sync",
            tr(bardo, Text::EditorPerformedPutBack),
            can_sync,
            false,
        )
        .border_1()
        .border_color(color(OUTLINE))
        .child(tr(bardo, Text::EditorPerformedPutBack))
        .when(can_sync, |button| {
            button.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.edit(EditAction::PutBackInSync { index }, cx);
            }))
        });
        // The scene picked for this clip, else the one under the playhead.
        let scene = self
            .cover_scene
            .filter(|(clip, _)| *clip == index)
            .map(|(_, scene)| scene)
            .or_else(|| view.scene_under(editor.playhead()));
        let position =
            scene.and_then(|scene| view.scenes.iter().position(|bin| bin.index == scene));
        let pick = |to: Option<usize>| -> Option<Click> {
            let scene = view.scenes.get(to?)?.index;
            Some(Rc::new(move |this: &mut Self, cx: &mut Context<Self>| {
                this.cover_scene = Some((index, scene));
                cx.notify();
            }))
        };
        let scenes = self.step_row(
            "performed-cover-scene",
            tr(bardo, Text::EditorPerformedCoverScene),
            scene.map_or_else(
                || "—".to_owned(),
                |scene| bardo.text_with(Text::EditorSceneLabel, &[("n", &(scene + 1).to_string())]),
            ),
            pick(position.and_then(|at| at.checked_sub(1))),
            pick(position.map(|at| at + 1)),
            cx,
        );
        let length = self.cover_length;
        let lengthen = |to: Duration| -> Click {
            Rc::new(move |this: &mut Self, cx: &mut Context<Self>| {
                this.cover_length = to;
                cx.notify();
            })
        };
        let lengths = self.step_row(
            "performed-cover-length",
            tr(bardo, Text::EditorPerformedCoverLength),
            bardo.seconds(length),
            (length > COVER_STEP).then(|| lengthen(length - COVER_STEP)),
            (length < COVER_LONGEST).then(|| lengthen((length + COVER_STEP).min(COVER_LONGEST))),
            cx,
        );
        // The cover starts at the playhead, so it must be over this clip.
        let item = view.timeline.as_ref()?.video().get(index)?;
        let playhead = editor.playhead();
        let over = item.at <= playhead && playhead + frame_time(1) <= item.end();
        let target = scene.filter(|_| over);
        let cover = tool_button(
            "performed-cover",
            tr(bardo, Text::EditorPerformedCoverButton),
            target.is_some(),
            false,
        )
        .border_1()
        .border_color(color(OUTLINE))
        .child(tr(bardo, Text::EditorPerformedCoverButton))
        .when_some(target, |button, scene| {
            button.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                let reach = this.timeline.snap_reach();
                let length = this.cover_length;
                this.edit(
                    EditAction::Cover {
                        index,
                        scene,
                        length,
                        reach,
                    },
                    cx,
                );
            }))
        });
        Some(
            v_flex()
                .id("performed")
                .gap_1p5()
                .child(label(
                    bardo.text_with(
                        Text::EditorPerformedTitle,
                        &[("n", &performance.take.to_string())],
                    ),
                    TEXT_3,
                ))
                .child(label(state, ink).whitespace_normal())
                .when(performance.sync == PerformedSync::Unheard, |section| {
                    section.child(hint(tr(bardo, Text::EditorPerformedUnheardHint)))
                })
                .when(off, |section| {
                    section.child(h_flex().child(put_back)).child(hint(tr(
                        bardo,
                        if performance.can_sync {
                            Text::EditorPerformedPutBackHint
                        } else {
                            Text::EditorPerformedCannotSync
                        },
                    )))
                })
                .child(label(tr(bardo, Text::EditorPerformedCover), TEXT_3))
                .child(scenes)
                .child(lengths)
                .child(h_flex().child(cover))
                .child(hint(tr(bardo, Text::EditorPerformedCoverHint)))
                .tour_anchor(
                    TourAnchor::Control(Control::EditorPerformed),
                    Side::Left,
                    Some(&self.inspector_scroll),
                )
                .into_any_element(),
        )
    }

    /// How the view moves over a selected still: none or one of the
    /// motions, its strength, and putting it (or a varied pattern) on every
    /// still. A clip only says it moves on its own; a clip with no picture
    /// shows nothing.
    fn render_motion_controls(&self, index: usize, cx: &Context<Self>) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let editor = self.editor.as_ref()?;
        let item = editor.view().timeline.as_ref()?.video().get(index)?;
        if editor.view().clips.get(index)?.media == ClipMedia::Missing {
            return None;
        }
        let hint = |text: SharedString| {
            div()
                .text_size(px(11.))
                .text_color(color(TEXT_3))
                .child(text)
        };
        let section = v_flex()
            .id("motion")
            .gap_1p5()
            .child(label(tr(bardo, Text::EditorMotion), TEXT_3));
        if !item.is_still() {
            return Some(
                section
                    .child(hint(tr(bardo, Text::EditorMotionClip)))
                    .into_any_element(),
            );
        }
        let set = item.motion;
        let target = move |motion: Option<Motion>| EditAction::SetMotion { index, motion };
        let clip = editor.view().clips.get(index)?;
        // A motion picked on a still that has none takes the channel's
        // strength, and its depth where the still holds it; on one that
        // moves, what it has.
        let channel = editor.view().motion;
        let strength = set.map_or(channel.strength, |motion| motion.strength);
        let depth = set.map_or(
            channel.depth && clip.depth_fit == DepthFit::Holds,
            |motion| motion.depth,
        );
        let chip = |id: usize, name: SharedString, choice: Option<Motion>, active: bool| {
            tool_button(("motion", id), name.clone(), true, active)
                .chosen(active)
                .h(px(24.))
                .border_1()
                .border_color(color(OUTLINE))
                .child(name)
                .when(!active, |button| {
                    button.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.edit(target(choice), cx);
                    }))
                })
        };
        // A picture composed from a product image only zooms (#278): a
        // pan would carry the product out of the frame, so none is
        // offered.
        let composed = clip.composed;
        let kinds = h_flex()
            .flex_wrap()
            .gap_1()
            .child(chip(0, tr(bardo, Text::MotionNone), None, set.is_none()))
            .children(
                MotionKind::ALL
                    .into_iter()
                    .enumerate()
                    .filter(|(_, kind)| {
                        !composed || matches!(kind, MotionKind::ZoomIn | MotionKind::ZoomOut)
                    })
                    .map(|(n, kind)| {
                        chip(
                            n + 1,
                            tr(bardo, Text::MotionName(kind)),
                            Some(Motion::new(kind, strength).with_depth(depth)),
                            set.map(|motion| motion.kind) == Some(kind),
                        )
                    }),
            );
        let strengths = h_flex()
            .gap_1()
            .children(
                MotionStrength::ALL
                    .into_iter()
                    .enumerate()
                    .map(|(n, choice)| {
                        // Without a motion, the strength a picked kind takes.
                        let active = choice == strength;
                        let target = set
                            .filter(|_| !active)
                            .map(|motion| target(Some(motion.with_strength(choice))));
                        tool_button(
                            ("motion-strength", n),
                            tr(bardo, Text::MotionStrengthName(choice)),
                            target.is_some() || active,
                            active,
                        )
                        .chosen(active)
                        .h(px(24.))
                        .flex_1()
                        .border_1()
                        .border_color(color(OUTLINE))
                        .child(tr(bardo, Text::MotionStrengthName(choice)))
                        .when_some(target, |button, action| {
                            button.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.edit(action, cx);
                            }))
                        })
                    }),
            );
        let everywhere = tool_button(
            "motion-everywhere",
            tr(bardo, Text::EditorMotionEverywhere),
            true,
            false,
        )
        .border_1()
        .border_color(color(OUTLINE))
        .child(tr(bardo, Text::EditorMotionEverywhere))
        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
            this.edit(EditAction::MotionEverywhere(set), cx);
        }));
        let vary = tool_button(
            "motion-vary",
            tr(bardo, Text::EditorMotionVary),
            true,
            false,
        )
        .border_1()
        .border_color(color(OUTLINE))
        .child(tr(bardo, Text::EditorMotionVary))
        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
            this.edit(EditAction::VaryMotion { strength, depth }, cx);
        }));
        let with_depth = set
            .filter(|_| clip.depth_fit != DepthFit::Never)
            .map(|motion| {
                v_flex()
                    .gap_1p5()
                    .child(self.switch_row(
                        "motion-depth",
                        tr(bardo, Text::EditorMotionDepth),
                        motion.depth,
                        target(Some(motion.with_depth(!motion.depth))),
                        cx,
                    ))
                    .child(hint(tr(bardo, Text::EditorMotionDepthHint)))
                    .when(clip.depth_fit == DepthFit::Bends, |rows| {
                        let bends = bardo.text(Text::EditorMotionDepthBends);
                        let warning = if motion.depth {
                            format!("{bends} {}", bardo.text(Text::EditorMotionDepthWatch))
                        } else {
                            bends.into_owned()
                        };
                        rows.child(
                            h_flex()
                                .items_start()
                                .gap_1p5()
                                .child(icon(IconName::TriangleAlert, WARNING))
                                .child(
                                    label(SharedString::from(warning), TEXT_2)
                                        .whitespace_normal()
                                        .flex_1()
                                        .min_w_0(),
                                ),
                        )
                    })
                    .children(self.render_depth_state(clip, cx))
            });
        Some(
            section
                .child(grouped(Ways::Both, kinds))
                .child(label(tr(bardo, Text::EditorMotionStrength), TEXT_3))
                .child(grouped(Ways::Row, strengths))
                .child(hint(tr(bardo, Text::EditorMotionHint)))
                .children(with_depth)
                .when(composed, |section| {
                    section.child(hint(tr(bardo, Text::EditorMotionComposed)))
                })
                .child(grouped(
                    Ways::Both,
                    h_flex().flex_wrap().gap_1().child(everywhere).child(vary),
                ))
                .when(depth && editor.view().leaves_depth_out(index), |section| {
                    section.child(hint(tr(bardo, Text::EditorMotionDepthLeavesOut)))
                })
                .tour_anchor(
                    TourAnchor::Control(Control::EditorMotion),
                    Side::Left,
                    Some(&self.inspector_scroll),
                )
                .into_any_element(),
        )
    }

    /// What stands between a still that moves with depth and its preview
    /// showing it (#480), with a way to try a read that did not end again.
    fn render_depth_state(&self, clip: &ClipView, cx: &Context<Self>) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let said = |text: Text| {
            label(tr(bardo, text), TEXT_2)
                .whitespace_normal()
                .flex_1()
                .min_w_0()
        };
        let depth = clip.depth.as_ref()?;
        let (text, reason) = match depth {
            ClipDepth::Ready => return None,
            ClipDepth::Reading => {
                return Some(said(Text::EditorMotionDepthReading).into_any_element());
            }
            ClipDepth::Failed(reason) => (Text::EditorMotionDepthFailed, Some(reason)),
            ClipDepth::Cancelled => (Text::EditorMotionDepthCancelled, None),
        };
        Some(
            v_flex()
                .gap_1p5()
                .child(
                    h_flex()
                        .items_start()
                        .gap_1p5()
                        .child(icon(IconName::TriangleAlert, WARNING))
                        .child(said(text)),
                )
                .children(reason.map(|reason| {
                    label(SharedString::from(reason.clone()), TEXT_3).whitespace_normal()
                }))
                .child(
                    h_flex().child(
                        tool_button(
                            "retry-depth",
                            tr(bardo, Text::EditorMotionDepthRetry),
                            true,
                            false,
                        )
                        .border_1()
                        .border_color(color(OUTLINE))
                        .child(tr(bardo, Text::EditorMotionDepthRetry))
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.retry_depths(cx))),
                    ),
                )
                .into_any_element(),
        )
    }

    /// A toggle row: a name and an on/off pill that makes `action`.
    fn switch_row(
        &self,
        id: &'static str,
        name: SharedString,
        on: bool,
        action: EditAction,
        cx: &Context<Self>,
    ) -> AnyElement {
        let click: Click =
            Rc::new(move |this: &mut Self, cx: &mut Context<Self>| this.edit(action, cx));
        self.switch(id, name, on, click, cx)
    }

    /// A toggle row: a name and an on/off pill that does `click`.
    fn switch(
        &self,
        id: &'static str,
        name: SharedString,
        on: bool,
        click: Click,
        cx: &Context<Self>,
    ) -> AnyElement {
        press_on(h_flex(), id, name.clone())
            .ringed(color(TEXT), px(4.))
            .clear_ring()
            .switched(on)
            .justify_between()
            .gap_2()
            .cursor_pointer()
            // A long name wraps beside the pill in a narrow column.
            .child(label(name, TEXT_2).whitespace_normal().min_w_0().flex_1())
            .child(
                div()
                    .flex_none()
                    .w(px(28.))
                    .h(px(16.))
                    .p(px(2.))
                    .rounded_full()
                    .bg(color(if on { TEXT_2 } else { RAISED_HOVER }))
                    .border_1()
                    .border_color(color(OUTLINE))
                    .flex()
                    .when(on, |track| track.justify_end())
                    .child(div().size(px(10.)).rounded_full().bg(color(if on {
                        APP
                    } else {
                        TEXT_3
                    }))),
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| click(this, cx)))
            .into_any_element()
    }

    /// A picked lane's mix: level, mute and solo, and on the music how deep
    /// it ducks under the narration.
    fn render_lane_inspector(
        &self,
        lane: AudioLane,
        mix: bardo_app::bardo_domain::Mix,
        cx: &Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let name = match lane {
            AudioLane::Narration => self.voice_name(),
            AudioLane::Music => Text::EditorTrackMusic,
            AudioLane::Sfx => Text::EditorTrackSfx,
        };
        let current = mix.lane(lane);
        let set = |mix: LaneMix| EditAction::SetLane { lane, mix };
        let gain = |by: i16| {
            let gain = current
                .gain
                .nudged(Decibels::from_tenths(by * GAIN_STEP.tenths()), GAIN_RANGE);
            (gain != current.gain).then(|| set(LaneMix { gain, ..current }))
        };
        let title = div()
            .text_size(px(13.))
            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
            .text_color(color(TEXT))
            .child(tr(bardo, name));
        let hint = |text: Text| {
            div()
                .text_size(px(11.))
                .text_color(color(TEXT_3))
                .child(tr(bardo, text))
        };
        let level = self.stepper(
            "lane-gain",
            tr(bardo, Text::EditorLevel),
            bardo.decibels(current.gain),
            gain(-1),
            gain(1),
            cx,
        );
        let mute = self.switch_row(
            "lane-mute-row",
            tr(bardo, Text::EditorMute),
            current.muted,
            set(LaneMix {
                muted: !current.muted,
                ..current
            }),
            cx,
        );
        let solo = self.switch_row(
            "lane-solo-row",
            tr(bardo, Text::EditorSolo),
            current.solo,
            set(LaneMix {
                solo: !current.solo,
                ..current
            }),
            cx,
        );
        let ducking = (lane == AudioLane::Music).then(|| {
            let ducking = mix.ducking;
            let depth = |by: i16| {
                let depth = ducking
                    .depth
                    .nudged(Decibels::from_tenths(by * DUCK_STEP.tenths()), DUCK_RANGE);
                (ducking.on && depth != ducking.depth)
                    .then_some(EditAction::SetDucking(Ducking { depth, ..ducking }))
            };
            v_flex()
                .gap_1p5()
                .pt_2()
                .border_t_1()
                .border_color(color(HAIRLINE))
                .child(self.switch_row(
                    "lane-duck-row",
                    tr(bardo, Text::EditorDuck),
                    ducking.on,
                    EditAction::SetDucking(Ducking {
                        on: !ducking.on,
                        ..ducking
                    }),
                    cx,
                ))
                .child(self.stepper(
                    "duck-depth",
                    tr(bardo, Text::EditorDuckDepth),
                    bardo.decibels(Decibels::from_tenths(-ducking.depth.tenths())),
                    // The readout is signed, so − ducks deeper.
                    depth(1),
                    depth(-1),
                    cx,
                ))
                .child(hint(Text::EditorDuckHint))
        });
        v_flex()
            .p_3()
            .gap_3()
            .child(title)
            .child(v_flex().gap_1p5().child(level).child(mute).child(solo))
            .children(ducking)
            .child(hint(Text::EditorLaneHint))
            .into_any_element()
    }

    #[cfg(test)]
    pub(crate) fn say_for_tests(&mut self, text: Text, cx: &mut Context<Self>) {
        self.error = Some(text);
        cx.notify();
    }

    /// The banner above the timeline: clips needing attention, and a plan
    /// older than the narration.
    fn render_banners(
        &self,
        view: &EditorView,
        low: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let problems = view.problems();
        // The screen's own error first, then the preview's (e.g. no sound).
        let error = self
            .error
            .or_else(|| self.bridge_notes.refused())
            .or_else(|| self.editor.as_ref().and_then(Editor::error));
        let cut_reset = self.editor.as_ref().is_some_and(Editor::cut_reset);
        let reuse = (view.reuse.as_ref()).map(|reuse| reuse_line(bardo, reuse, cx));
        let pacing = self.render_pacing_banner(cx);
        let excerpts = self.render_excerpts_banner(cx);
        let left_over = self.render_note_left_over(view, low || compact(cx), cx);
        if problems.is_empty()
            && !view.stale
            && error.is_none()
            && !cut_reset
            && !self.footage_pushed
            && reuse.is_none()
            && pacing.is_none()
            && excerpts.is_none()
            && left_over.is_none()
        {
            return None;
        }
        let can_retry = problems
            .iter()
            .any(|problem| !matches!(problem.media, ClipMedia::Missing));
        let problem_banner = (!problems.is_empty()).then(|| {
            let title = if problems.len() == 1 {
                bardo.text(Text::EditorProblemsOne).into_owned()
            } else {
                bardo.text_with(
                    Text::EditorProblemsMany,
                    &[("count", &problems.len().to_string())],
                )
            };
            h_flex()
                .gap_3()
                .px_3()
                .py_2()
                .items_start()
                .bg(color(ERROR_FILL))
                .border_b_1()
                .border_color(color(ERROR))
                .child(icon(IconName::TriangleAlert, ERROR))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_0p5()
                        .child(label(title, TEXT).font_weight(gpui_kit::FontWeight::SEMIBOLD))
                        .children(problems.iter().take(4).map(|problem| {
                            label(problem_line(bardo, problem), TEXT_2)
                                .overflow_hidden()
                                .text_ellipsis()
                        })),
                )
                .when(can_retry, |banner| {
                    banner.child(
                        tool_button(
                            "retry-proxies",
                            tr(bardo, Text::EditorRetryProxies),
                            true,
                            true,
                        )
                        .child(tr(bardo, Text::EditorRetryProxies))
                        .on_click(
                            cx.listener(|this, _: &ClickEvent, _, cx| this.retry_proxies(cx)),
                        ),
                    )
                })
        });
        let notes = view
            .stale
            .then_some(Text::EditorStale)
            .into_iter()
            .chain(cut_reset.then_some(Text::EditorCutReset))
            .chain(self.footage_pushed.then(|| {
                // A highlight's voice and captions go with its clips.
                if (view.timeline.as_ref()).is_some_and(|cut| cut.is_tied()) {
                    Text::EditorFootagePushedVoice
                } else {
                    Text::EditorFootagePushed
                }
            }))
            .chain(error.filter(|error| !bardo.is_over(*error)))
            .map(|text| {
                h_flex()
                    .px_3()
                    .py_1p5()
                    .gap_2()
                    .bg(color(RAISED))
                    .border_b_1()
                    .border_color(color(HAIRLINE))
                    .child(icon(IconName::Info, TEXT_2))
                    .child(
                        v_flex()
                            .min_w_0()
                            .gap_1p5()
                            .items_start()
                            .child(
                                label(crate::kit::words(text, bardo), TEXT_2).whitespace_normal(),
                            )
                            .children(ways_out(text, bardo)),
                    )
            });
        Some(
            v_flex()
                .flex_none()
                .children(problem_banner)
                .children(notes)
                .children(pacing)
                .children(reuse)
                .children(excerpts)
                .children(left_over)
                .into_any_element(),
        )
    }

    fn render_empty(&self, view: &EditorView, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        v_flex()
            .flex_1()
            .items_center()
            .justify_center()
            .gap_2()
            .bg(color(APP))
            .child(
                div()
                    .text_size(px(14.))
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .text_color(color(TEXT))
                    .child(tr(bardo, Text::EditorEmptyTitle)),
            )
            .child(label(
                tr(
                    bardo,
                    if view.has_narration {
                        Text::EditorEmptyNoScenes
                    } else {
                        Text::EditorEmptyNoNarration
                    },
                ),
                TEXT_2,
            ))
            .child(
                h_flex()
                    .mt_2()
                    .gap_2()
                    .child(
                        tool_button(
                            "empty-back",
                            tr(bardo, Text::EditorBackToProject),
                            true,
                            true,
                        )
                        .child(tr(bardo, Text::EditorBackToProject))
                        .on_click(
                            cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(EditorEvent::Close)),
                        ),
                    )
                    // Media can come in before the cut: it waits in the bin.
                    .child(
                        tool_button(
                            "empty-import",
                            tr(bardo, Text::EditorMediaImport),
                            true,
                            false,
                        )
                        .border_1()
                        .border_color(color(HAIRLINE))
                        .child(tr(bardo, Text::EditorMediaImport))
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| {
                                this.bin_tab = BinTab::Media;
                                this.import_media(cx);
                            },
                        )),
                    ),
            )
            .into_any_element()
    }
}

/// Where the clip's picture comes from, for the inspector.
fn provenance_lines(bardo: &Bardo, clip: &ClipView) -> Vec<String> {
    let source = |text: Text, generation: &Generation| {
        bardo.text_with(
            text,
            &[
                (
                    "provider",
                    &bardo.text(Text::ProviderName(generation.provider)),
                ),
                ("model", &generation.model),
            ],
        )
    };
    let mut lines = Vec::new();
    // A composed scene (#473) is drawn by Bardo and never animated; said
    // when an element still moves where the cut leaves it.
    if let Some(composed) = clip.composed_scene {
        let says = match (composed.custom, composed.character) {
            _ if composed.three_d => Text::EditorThreeDScene,
            (true, _) => Text::EditorCustomScene,
            (_, true) => Text::SceneCharacterInCut,
            _ => Text::EditorComposedScene,
        };
        lines.push(bardo.text(says).into_owned());
        if composed.moving_at_cut {
            lines.push(bardo.text(Text::EditorStillMoving).into_owned());
        }
        if composed.mouth_apart {
            lines.push(bardo.text(Text::SceneCharacterMouthApart).into_owned());
        }
        return lines;
    }
    if clip.performance.is_some() {
        lines.push(bardo.text(Text::EditorSourcePerformed).into_owned());
        return lines;
    }
    if let ClipShows::Footage(_) = clip.shows {
        lines.push(bardo.text(Text::EditorSourceFootage).into_owned());
        return lines;
    }
    if let ClipShows::Narrated(_) = clip.shows {
        lines.push(bardo.text(Text::EditorSourceNarrated).into_owned());
        return lines;
    }
    if clip.shows == ClipShows::Piece {
        lines.push(bardo.text(Text::EditorSourcePiece).into_owned());
        return lines;
    }
    match &clip.image {
        Some(image) => lines.push(source(Text::EditorSourceImage, image)),
        // A composed picture came from no model: it is never animated,
        // so nothing follows.
        None if clip.composed && clip.file.is_some() => {
            lines.push(bardo.text(Text::EditorSourceComposed).into_owned());
            return lines;
        }
        None if clip.found => {
            lines.push(bardo.text(Text::EditorSourceFound).into_owned());
            return lines;
        }
        None => lines.push(bardo.text(Text::EditorSourceNone).into_owned()),
    }
    match &clip.clip {
        Some(generation) => {
            lines.push(source(Text::EditorSourceClip, generation));
            if let Some(slowed) = clip.slowed {
                lines.push(bardo.text_with(
                    Text::EditorSourceSlowed,
                    &[
                        ("recorded", &short_duration(slowed.recorded)),
                        ("played", &short_duration(slowed.played)),
                    ],
                ));
            }
        }
        None if clip.image.is_some() => {
            lines.push(bardo.text(Text::EditorSourceStill).into_owned())
        }
        None => {}
    }
    lines
}

fn problem_line(bardo: &Bardo, problem: &ClipProblem) -> String {
    let reason = match (&problem.media, &problem.file) {
        (ClipMedia::ProxyFailed(trouble), _) => bardo
            .text(match trouble {
                MediaTrouble::FileGone => Text::EditorProblemFileGone,
                MediaTrouble::Unreadable => Text::EditorProblemUnreadable,
                MediaTrouble::VisionModels => Text::EditorProblemVisionModels,
            })
            .into_owned(),
        (ClipMedia::ProxyCancelled, _) => bardo.text(Text::EditorProblemCancelled).into_owned(),
        (_, Some(_)) => bardo.text(Text::EditorProblemFileGone).into_owned(),
        (_, None) if problem.custom => bardo.text(Text::EditorProblemNoClip).into_owned(),
        (_, None) => bardo.text(Text::EditorProblemNoImage).into_owned(),
    };
    let file = problem.file.as_deref().unwrap_or("—");
    let named = |name: &str| {
        bardo.text_with(
            Text::EditorProblemFootageLine,
            &[("name", name), ("file", file), ("reason", &reason)],
        )
    };
    match &problem.shows {
        ClipShows::Scene(scene) => bardo.text_with(
            Text::EditorProblemLine,
            &[
                ("n", &(scene + 1).to_string()),
                ("file", file),
                ("reason", &reason),
            ],
        ),
        ClipShows::Footage(name) => named(name),
        ClipShows::Piece => named(&bardo.text(Text::EditorPieceLabel)),
        ClipShows::Narrated(place) => named(&bardo.text(place_name(*place))),
    }
}

/// Whether a performed clip plays with its narration, and in what ink.
pub(crate) fn sync_line(bardo: &Bardo, sync: PerformedSync) -> (SharedString, EditorColor) {
    match sync {
        PerformedSync::InSync => (tr(bardo, Text::EditorPerformedInSync), TEXT_2),
        PerformedSync::Off(off) => {
            let text = if off.seconds() > 0. {
                Text::EditorPerformedLate
            } else {
                Text::EditorPerformedEarly
            };
            let time = hundredths(bardo, off.seconds().abs());
            (bardo.text_with(text, &[("time", &time)]).into(), ACCENT)
        }
        PerformedSync::Unheard => (tr(bardo, Text::EditorPerformedUnheard), ERROR),
    }
}

/// `seconds` with two decimals, in the interface language: a frame's
/// difference shows.
fn hundredths(bardo: &Bardo, seconds: f64) -> String {
    let hundredths = (seconds * 100.).round() as u64;
    let n = format!(
        "{}{}{:02}",
        hundredths / 100,
        bardo.text(Text::DecimalSeparator),
        hundredths % 100
    );
    bardo.text_with(Text::EditorSeconds, &[("n", &n)])
}

/// A clip's name: its scene, or the imported file's name.
pub(crate) fn clip_name(bardo: &Bardo, clip: &ClipView) -> String {
    match &clip.shows {
        ClipShows::Scene(scene) => {
            bardo.text_with(Text::EditorSceneLabel, &[("n", &(scene + 1).to_string())])
        }
        ClipShows::Footage(name) => name.clone(),
        ClipShows::Piece => bardo.text(Text::EditorPieceLabel).into_owned(),
        ClipShows::Narrated(place) => bardo.text(place_name(*place)).into_owned(),
    }
}

/// The two texts a caption can have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CaptionText {
    Said,
    /// The same in the captions' other language (#718).
    Translated,
}

impl CaptionText {
    const ALL: [Self; 2] = [Self::Said, Self::Translated];
}

/// One of them, as the user types it.
struct CaptionField {
    input: Entity<InputState>,
    /// The caption the field holds, by index, and its text when loaded.
    loaded: Option<(usize, String)>,
}

impl Render for EditorScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.advance(window, cx);
        self.advance_map(window, cx);
        for text in CaptionText::ALL {
            self.sync_caption_input(text, window, cx);
        }
        self.sync_touches(window, cx);
        self.sync_excerpts(window, cx);
        self.sync_bridge_form(cx);
        self.refresh_retention(cx);
        // A drag whose clip left the preview (playback moved on, the clip
        // changed) never sees its mouse-up: drop it without an edit.
        if let Some(drag) = self.crop_drag
            && !self.is_in_hand(&drag)
        {
            self.crop_drag = None;
        }
        // Another item's controls are read from their top.
        let selected = self.editor.as_ref().and_then(Editor::selection);
        if std::mem::replace(&mut self.inspected, selected) != selected && selected.is_some() {
            self.inspector_scroll.set_offset(Default::default());
        }
        // Its keys work only while it has the keyboard: when what had the
        // ring goes away, the tracks show it, as after Esc.
        kit::falls_back_to(if self.has_content() {
            &self.tracks_focus
        } else {
            &self.focus
        });
        let view = self.editor.as_ref().map(|editor| editor.view().clone());
        let top_bar = self.render_top_bar(view.as_ref(), cx);
        let root =
            v_flex()
                .id("editor")
                .relative()
                .track_focus(&self.focus)
                .size_full()
                .bg(color(APP))
                .text_color(color(TEXT))
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    this.on_key(event, window, cx)
                }))
                .on_mouse_down(
                    gpui_kit::MouseButton::Left,
                    cx.listener(|this, _, window, cx| window.focus(&this.focus, cx)),
                )
                .child(kit::presses_in(&self.focus))
                .child(top_bar);
        let root = Self::follow_timeline_edge(root, cx);
        let Some(view) = view else {
            let bardo = self.bardo.read(cx);
            return root
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .items_center()
                        .justify_center()
                        .children(self.error.map(|error| refusal(error, ERROR, bardo))),
                )
                .into_any_element();
        };
        // The footage map has the room of the preview and the inspector,
        // and in a narrow editor the bin's too.
        let map = self.render_map(&view, cx);
        let middle = h_flex().flex_1().min_h_0();
        let middle = match map {
            Some(map) => middle
                .when(!compact(cx), |middle| {
                    middle.child(self.render_bin(Some(&view), cx))
                })
                .child(map),
            None => middle
                .child(self.render_bin(Some(&view), cx))
                .child(self.render_preview(cx))
                .child(if self.retention.on && view.timeline.is_some() {
                    self.render_retention_panel(cx)
                } else if self.cuts.on && view.timeline.is_some() {
                    self.render_cuts_panel(cx)
                } else {
                    self.render_inspector(cx)
                }),
        };
        let low = window.viewport_size().height < px(LOW_BELOW);
        let banners = self.render_banners(&view, low, cx).map(|banners| {
            div()
                .relative()
                .flex_none()
                .child(timeline::keep_bounds(self.timeline.banners.clone()))
                .child(banners)
        });
        if banners.is_none() {
            self.timeline.banners.take();
        }
        let height = self.timeline_height(window, cx);
        // With no cut there are no tracks to make room for.
        let edge = (view.timeline.is_some() && self.timeline_resizes(window))
            .then(|| self.render_timeline_edge(cx));
        let lower = if view.timeline.is_none() {
            self.render_empty(&view, cx)
        } else {
            self.render_timeline(&view, window, cx)
        };
        root.child(middle)
            .children(banners)
            .child(
                div()
                    .relative()
                    .h(px(height))
                    .flex_none()
                    .flex()
                    .flex_col()
                    .border_t_1()
                    .border_color(color(HAIRLINE))
                    .child(lower)
                    .children(edge),
            )
            .into_any_element()
    }
}
