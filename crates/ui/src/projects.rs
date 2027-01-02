//! Video projects screen: pick a channel and one of its projects, choose
//! who narrates it (the channel's default persona or one for this video),
//! then work through its stages one at a time: generate, edit and review
//! the script and get a prompt for the video's music; generate (or import
//! a recording of) and play the narration with the spoken word highlighted;
//! plan the scenes and draw their images; animate them into clips; open
//! the editor. The stages and where each stands come from `bardo_app`
//! ([`project_stages`]); the screen hands its parts to the arrangement
//! ([`crate::layout`]). Generation runs as jobs in
//! `bardo_app`; this view polls the job revision and re-reads the script,
//! narration and scenes when it moves, and re-renders while the narration
//! plays.
//! The editor keeps the user's typing: it is refilled only when the stored
//! text changes (first generation, accepting a new script).

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use bardo_app::bardo_domain::{
    AspectRatio, CaptureVoice, Channel, ChannelId, CommentaryExcerptId, Generation, HookModel, Job,
    JobId, JobKind, JobState, MediaAssetId, Money, Narration, NarrationId, NarrationSource,
    Network, NetworkAccountId, PersonaId, ProductId, ProductionMode, Provider, RenderSettingsDraft,
    SceneFieldError, ScenePlanId, SceneText, ScriptFieldError, SourceVideoId, SpendCap,
    StyleChoice, TemplateKind, UnseenKind, VideoFormat, VideoLength, VideoMetadataDraft,
    VideoProject, VideoProjectId, lined_script,
};
use bardo_app::{
    Bardo, BudgetConsent, ChaptersView, Control, Destination, ExportSummary, ExportView,
    GuidePlace, HighlightStage, MusicPromptView, MusicTrackPlayer, MusicTracksView,
    NarrationClaims, NarrationDossier, NarrationError, NarrationPlayer, NarrationView,
    PicturesConsent, PostLack, ProductionView, Recording, Removable, RenderReview, RenderSummary,
    ScenesView, ScriptError, ScriptView, SpendEstimate, Stage, StageState, StageStatus, Text,
    ThumbnailView, TourAnchor, UploadChoices, UploadReview, VarietyNotice, VarietyPlace, Wave,
    highlight_stages, opening_stage, project_stages, voice_provider_name,
};
use gpui_kit::component::input::{EditorState, InputEvent, InputState, TextareaState};
use gpui_kit::component::searchable_list::{SearchableListItem, SearchableVec};
use gpui_kit::component::select::{SelectEvent, SelectState};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{
    ActiveTheme as _, IconName, Sizable as _, StyledExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Entity, EventEmitter, FocusHandle, KeyDownEvent,
    PathPromptOptions, ScrollHandle, SharedString, Subscription, Task, Window, div, point, px,
};

use crate::appearance::look;
use crate::dossier::{DossierChanged, DossierPanel};
use crate::dossier_media::PickExcerpt;
use crate::empties;
use crate::graphics::{GraphicsForm, VideoGraphicsChanged};
use crate::icons::{self, Lucide};
use crate::kit::Scrolls as _;
use crate::kit::{self, As, Spoken as _, TextRoles as _, Tone};
use crate::parts::{
    Action, EmptyState, Fact, Header, Inspector, More, MoreItem, Notice, OnClick, PageRoom,
    ScreenParts, Stages,
};
use crate::product_cutout::CutoutPanel;
use crate::removal::{RemovalEvent, RemovalMode, RemovalPanel};
use crate::run_ahead::{RunAheadEvent, RunAheadPanel, UnseenPick};
use crate::runs_ahead::RunsMoved;
use crate::shell::tr;
use crate::style_in_use::{StyleTarget, StyleUseChanged, StyleUsePanel};
use crate::who_appears::{WhoAppearsChanged, WhoAppearsPanel};
use crate::{guide, layout, variety};

mod ad_review;
mod brief;
mod capture;
mod character_form;
mod claims;
mod composed_scenes;
mod credits;
mod custom_scenes;
mod dossier_check;
mod end_card;
mod excerpts;
mod export;
pub(crate) mod found_scenes;
mod highlight;
mod list;
mod loose;
mod made_review;
mod models;
mod music;
mod narration_ask;
mod narration_check;
mod placements;
mod post_now;
mod post_review;
mod render;
mod scene_chat;
mod scenes;
mod script_note;
mod script_page;
#[cfg(test)]
mod script_page_tests;
mod script_review;

pub(crate) use composed_scenes::{design_line, render_image};
pub(crate) use found_scenes::synthetic_reasons;
pub(crate) use highlight::on_screen_name;
pub(crate) use post_review::open_notes;
pub(crate) use scenes::{Frame, framed_picture};
pub(crate) use upload::credits_line;
#[cfg(test)]
mod header_tests;
#[cfg(test)]
mod lacks_tests;
#[cfg(test)]
mod narration_tests;
#[cfg(test)]
mod narrator_tests;
#[cfg(test)]
mod post_now_tests;
#[cfg(test)]
pub(crate) mod publish_tests;
#[cfg(test)]
pub(crate) use stage_video::tests::rendered;
#[cfg(test)]
mod settings_tests;
mod stage_help;
mod stage_video;
mod three_d_scenes;
#[cfg(test)]
mod titles_tests;
mod unsaved;
#[cfg(test)]
mod unsaved_fields_tests;
#[cfg(test)]
mod unsaved_tests;
mod upload;
mod versions;
mod youtube;

use narration_ask::{NarrationAsk, NarrationWay};
use script_page::{ScriptPage, ScriptTab};

/// How often the screen checks the job queue for changes, and moves the
/// highlighted word while the narration plays.
const POLL_EVERY: Duration = Duration::from_millis(50);

/// One option of a select: a value and its name.
#[derive(Clone)]
struct Choice<T> {
    value: T,
    title: SharedString,
}

impl<T: Clone + PartialEq> SearchableListItem for Choice<T> {
    type Value = T;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn render(&self, _: &mut Window, _: &mut App) -> impl IntoElement {
        kit::option_name(self.title())
    }

    fn value(&self) -> &T {
        &self.value
    }
}

type ChoiceSelect<T> = Entity<SelectState<SearchableVec<Choice<T>>>>;

/// One production mode of the video's settings: its row says what the
/// whole video would cost in it, and which key it lacks; closed, the
/// select names the mode alone, as the line under it says the rest (#779).
#[derive(Clone)]
struct ModeOption {
    value: Option<ProductionMode>,
    name: SharedString,
    title: SharedString,
}

impl SearchableListItem for ModeOption {
    type Value = Option<ProductionMode>;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn render(&self, _: &mut Window, _: &mut App) -> impl IntoElement {
        kit::option_name(self.title())
    }

    fn display_title(&self) -> Option<AnyElement> {
        Some(self.name.clone().into_any_element())
    }

    fn value(&self) -> &Self::Value {
        &self.value
    }
}

/// What a video uses of one setting until told otherwise, as a choice: its
/// channel's (`channel`, with its `key`), or the video's own default when it
/// is `loose` and has none.
fn followed(bardo: &Bardo, loose: bool, channel: Text, key: &str, value: &str) -> SharedString {
    let (text, key) = if loose {
        (Text::ProjectLooseDefault, "value")
    } else {
        (channel, key)
    };
    SharedString::from(bardo.text_with(text, &[(key, value)]))
}

/// What keeps `mode` from running now: the key it lacks, or the account
/// not signed in.
fn mode_lacks(bardo: &Bardo, view: &ProductionView, mode: ProductionMode) -> Option<String> {
    let provider = view.estimate(mode)?.missing_key?;
    Some(bardo.text_with(
        if provider.signs_in() {
            Text::ProjectModeMissingSignIn
        } else {
            Text::ProjectModeMissingKey
        },
        &[("provider", &bardo.text(Text::ProviderName(provider)))],
    ))
}

/// What the video's mode does, with the model its clips are made with.
fn mode_about(view: &ProductionView) -> Text {
    match view.mode {
        ProductionMode::AnimatedHook if view.hook_model == HookModel::Kling26 => {
            Text::HookModelBeforeAbout
        }
        mode => Text::ProductionModeAbout(mode),
    }
}

/// What the Publish stage's retention was read for: the project and the
/// latest metrics sync, with its state.
type PostRetentionKey = (
    VideoProjectId,
    Option<(
        bardo_app::bardo_domain::JobId,
        bardo_app::bardo_domain::JobState,
    )>,
);

/// Which generation's prompt is open.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PromptShown {
    Source,
    Pending,
    ScenePlan,
    MusicPrompt,
    Metadata,
}

/// Asks the window to open a project in the editor, at `at`.
pub struct OpenEditor {
    pub project: VideoProjectId,
    pub at: EditorAt,
}

/// What the editor opens at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorAt {
    Cut,
    /// The cut, with the video's files listed beside it (#879).
    Media,
    /// The cut, with the playhead at this moment (#905).
    Moment(Duration),
    /// The pacing check's list, with the playhead at the start of a still
    /// stretch (#475).
    Still(Duration),
    /// The list of excerpts for commentary, or one of them (#479).
    Excerpts(Option<CommentaryExcerptId>),
    /// The map of a file, to pick an excerpt of it (#479).
    Map(MediaAssetId),
}

impl EventEmitter<OpenEditor> for ProjectsScreen {}

/// Asks the shell for a source video on Highlights: a highlight's *Open
/// the source*.
pub struct OpenSource(pub SourceVideoId);

impl EventEmitter<OpenSource> for ProjectsScreen {}

/// *New video* over the list (#901): the shell shows Ideas, where a video
/// starts, on the channel picked over the list when there is one.
pub struct StartVideo {
    pub channel: Option<ChannelId>,
}

impl EventEmitter<StartVideo> for ProjectsScreen {}
impl EventEmitter<crate::batches::BatchesMoved> for ProjectsScreen {}

/// Asks the window to show a global product's *Ad angles* tab, picked in
/// *New ad…* (ADR-0064).
pub struct NewAd(pub bardo_app::bardo_domain::ProductId);

impl EventEmitter<NewAd> for ProjectsScreen {}
impl EventEmitter<RunsMoved> for ProjectsScreen {}

/// *Open Products*, on *New ad…* when no product is ready (#698): the
/// global library's Products.
pub struct OpenProducts;

impl EventEmitter<OpenProducts> for ProjectsScreen {}

/// *Open … in the World*, on the form of a character's scene (#826): the
/// item to show there, if any, with its pose sheet in `look`.
pub struct OpenWorld {
    pub item: Option<bardo_app::bardo_domain::WorldItem>,
    pub look: Option<bardo_app::bardo_domain::Look>,
    /// The video has no project: only the global library's World is there.
    pub loose: bool,
}

impl EventEmitter<OpenWorld> for ProjectsScreen {}

impl EventEmitter<crate::performance::OpenRetention> for ProjectsScreen {}

/// The cards that something elsewhere led to (#856): each is set until the
/// first frame draws it, which scrolls it into view.
#[derive(Default)]
struct LedTo {
    music: Rc<Cell<bool>>,
    thumbnail: Rc<Cell<bool>>,
    chapters: Rc<Cell<bool>>,
    /// The items of an ad, from beside its held export (#984).
    ad: Rc<Cell<bool>>,
    /// Why a button did nothing, said away from it (#965).
    refusal: Rc<Cell<bool>>,
    /// A post just sent: its review, often longer than the page, closed.
    post: Rc<Cell<bool>>,
}

impl LedTo {
    /// The card of what YouTube's post lacks.
    fn of(&self, lack: PostLack) -> Rc<Cell<bool>> {
        match lack {
            PostLack::Thumbnail => self.thumbnail.clone(),
            PostLack::Chapters => self.chapters.clone(),
        }
    }

    /// One never drawn does not wait for another visit.
    fn forget(&self) {
        self.music.set(false);
        self.thumbnail.set(false);
        self.chapters.set(false);
        self.ad.set(false);
        self.refusal.set(false);
        self.post.set(false);
    }
}

/// Why a link, an unlink or a sync did not happen.
enum PostSaid {
    Refused(Text),
    /// What is wrong with the link typed.
    Link(SharedString),
}

pub struct ProjectsScreen {
    /// The focus of the networks of Render and of Publish.
    target_keys: FocusHandle,
    bardo: Entity<Bardo>,
    /// The video whose render review lists every still stretch (#475).
    stretches_shown: Option<VideoProjectId>,
    /// The excerpt record being saved (#479).
    record_saving: excerpts::RecordSaving,
    channels: Vec<Channel>,
    /// The project's narrator: the channel's default (`None`) or a persona.
    narrator_select: ChoiceSelect<Option<PersonaId>>,
    /// The project's format: the channel's (`None`), Short or Long.
    format_select: ChoiceSelect<Option<VideoFormat>>,
    /// The project's length: its format's (`None`) or its own (#253).
    length_select: ChoiceSelect<Option<VideoLength>>,
    /// The project's visual style: its channel's (`None`) or its own
    /// (#259).
    style_select: ChoiceSelect<Option<StyleChoice>>,
    /// The project's production mode: the channel's (`None`) or its own,
    /// each with what the whole video would cost in it.
    mode_select: Entity<SelectState<SearchableVec<ModeOption>>>,
    /// The project's mode, its estimates and its cap.
    production: Option<ProductionView>,
    /// The video's spend cap, as the user types it.
    spend_cap_input: Entity<InputState>,
    /// What saving the cap said.
    spend_cap_note: Option<(Tone, Text)>,
    /// The open video's summary under its title (#366).
    summary: Option<bardo_app::VideoSummary>,
    /// What the open video is made with (#607).
    models: Option<bardo_app::VideoModelsView>,
    /// Given the keyboard as the settings popup opens, so Esc closes it.
    settings_focus: FocusHandle,
    /// The block *Post* and an ad's items, where Tab goes on from after a
    /// button that is gone or that led there.
    post_focus: FocusHandle,
    ad_focus: FocusHandle,
    channel: Option<ChannelId>,
    /// *No project* is open: the list is the loose videos (#341).
    loose: bool,
    /// *New loose video*, while open.
    loose_form: Option<loose::LooseForm>,
    /// The list of videos (#400), shown in place of the open video.
    list: list::VideoList,
    /// *Move to a project*, while open.
    move_form: Option<loose::MoveForm>,
    /// *New ad…*, while open: the products it offers.
    new_ad: Option<loose::NewAdForm>,
    projects: Vec<VideoProject>,
    /// The listed projects that are concepts (#280), read as they load.
    concepts: std::collections::HashSet<VideoProjectId>,
    /// The channel's archived videos (#336).
    archived: std::collections::HashSet<VideoProjectId>,
    /// The list shows the archived videos instead of the others.
    show_archived: bool,
    /// The archive or delete dialog of the open video, while open.
    removal: Option<(Entity<RemovalPanel>, Subscription)>,
    /// Set as that dialog closes: the menu it came from takes the keyboard.
    removal_back: Rc<Cell<bool>>,
    /// Who appears in the open video, on the Scenes stage (#337).
    who_appears: Entity<WhoAppearsPanel>,
    /// Style for this video (#383), in the settings popup.
    learned_style: Entity<StyleUsePanel>,
    /// The graphics of the open video's composed scenes (#504), in its
    /// settings.
    graphics: Entity<GraphicsForm>,
    /// The open video's Dossier stage (#435).
    dossier: Entity<DossierPanel>,
    /// Running the video ahead: its form, its strip and what is unseen
    /// (#506).
    run_ahead: Entity<RunAheadPanel>,
    /// The open video has a dossier: the stage's tour is offered.
    dossier_started: bool,
    /// The open video's real people (#435): a prompt for a model that
    /// draws or animates naming one is marked where it is edited.
    real_people: bardo_app::bardo_domain::RealPeople,
    project: Option<VideoProjectId>,
    /// The stage on screen.
    stage: Stage,
    /// The scene open in the inspector at the Scenes and Clips stages.
    selected_scene: Option<usize>,
    /// The scene the stage opened on by itself, with none picked. It stays
    /// open while it has something left: a clip that arrives elsewhere does
    /// not change it under the pointer.
    opened_scene: Cell<Option<usize>>,
    /// The cutouts of the photos the ad's product shots show (#300), by
    /// product and photo.
    cutouts: Vec<(ProductId, Entity<CutoutPanel>, Subscription)>,
    /// Takes ↑/↓ and Enter over the scenes.
    scene_keys: FocusHandle,
    /// Scrolls the scenes when their form (the table) lists them in a scroll
    /// of its own.
    scene_scroll: ScrollHandle,
    /// Scrolls the Script and Narration pages, so a tour can bring their
    /// controls into view.
    page_scroll: ScrollHandle,
    /// Capture just opened: the step that leads comes into view.
    page_opened: Rc<kit::Reveal>,
    settings_scroll: ScrollHandle,
    /// The inspector's scroll, for the Scenes, Clips and Render tours.
    inspector_scroll: ScrollHandle,
    /// The Publish stage's post beside the networks, for its tour.
    publish_scroll: ScrollHandle,
    /// The cards a click elsewhere led to (#856), each scrolled into view
    /// the first frame it is drawn.
    led_to: LedTo,
    /// The narrated video has no music, nor any on its way: its Narration
    /// stage offers it.
    offers_music: bool,
    /// Whether the scene grid shows only the scenes with something left.
    pending_only: bool,
    /// What the stage on screen drew that its help explains (#558).
    drawn: stage_help::DrawnCell,
    /// Which of the stages' fields holds the focus, for its hint.
    on_field: stage_help::FieldFocus,
    view: Option<ScriptView>,
    narration: Option<NarrationView>,
    /// The narration loaded for playback, once the user plays it.
    player: Option<NarrationPlayer>,
    /// The wave of the narration of that id: `None` while it is made, and
    /// when it could not be.
    wave: Option<(NarrationId, Option<Rc<Wave>>)>,
    wave_making: Option<Task<()>>,
    /// What Render, Publish and Highlight play (#905).
    stage_player: stage_video::StagePlayer,
    /// The narration's words as they scroll, and the one spoken when they
    /// were last drawn.
    words_scroll: ScrollHandle,
    word_shown: Cell<Option<usize>>,
    /// Whether the player was playing at the last poll, so the view also
    /// redraws once when playback reaches the end on its own.
    was_playing: bool,
    narration_error: Option<Text>,
    scenes: Option<ScenesView>,
    /// Each scene's motion guide panel (#625), in order.
    scene_guides: Vec<bardo_app::SceneGuideView>,
    scenes_error: Option<Text>,
    /// The scene prompt open in `scene_editor`: which scene, and whether
    /// its image or motion prompt.
    editing_scene: Option<(ScenePlanId, usize, SceneText)>,
    /// The in point scrubber of the found footage the inspector shows
    /// (#444).
    found_slider: Option<found_scenes::InPointSlider>,
    /// The form of the composed scene the inspector shows (#473).
    composed_form: Option<composed_scenes::ComposedForm>,
    /// What the inspector holds open of a custom scene (#742).
    custom_form: Option<custom_scenes::CustomForm>,
    /// The form of the 3D scene shown (#735).
    three_d_form: Option<three_d_scenes::ThreeDForm>,
    /// The frames that stand for the scenes that are only a clip.
    scene_frames: crate::miniatures::MiniatureLoader,
    /// The pictures of a capture's takes.
    take_frames: crate::miniatures::MiniatureLoader,
    scene_editor: Entity<TextareaState>,
    scene_field_error: Option<SceneFieldError>,
    /// The picked scene's chat, while open (#368).
    scene_chat: scene_chat::SceneChat,
    /// "Plan again" was clicked on scenes that have images: the panel asks
    /// before discarding them.
    confirm_replan: bool,
    /// A scene action held back at a budget, and what it would cost.
    scenes_ask: Option<(scenes::SceneAction, SpendEstimate)>,
    /// The clips to animate, some of them paid for already (#297), that
    /// wait for the user to pick: fetch those, or pay for new ones.
    clips_paid_ask: Option<(scenes::SceneAction, bardo_app::PaidClips)>,
    /// A script generation held back at a budget.
    script_ask: Option<SpendEstimate>,
    /// What should change when the script is written again (#854).
    script_note: Entity<TextareaState>,
    /// The job a note was sent with, and the note as sent: the field lets
    /// go of it once that job wrote its script.
    note_sent: Option<(JobId, String)>,
    /// The video the note is about.
    note_of: Option<VideoProjectId>,
    /// A claims check that waits for the user's word on its cost.
    claims_ask: Option<SpendEstimate>,
    /// The budget question of a dossier check asked for by hand (#438).
    dossier_check_ask: Option<SpendEstimate>,
    /// Why the check asked for by hand did not start, said beside its
    /// button (#787): a stage shows one check at most.
    check_refused: Option<Text>,
    /// The scene whose motion guide was not made because the model picked
    /// for the AI checks cannot check it, and why (#788).
    guide_refused: Option<(usize, Text)>,
    /// What is said on the AI review of the script (#790).
    script_review: script_review::ReviewPanel,
    made_review: made_review::MadePanel,
    narration_check: narration_check::CheckPanel,
    /// What is said on the AI review of the post texts (#796).
    post_review: post_review::PostReviewPanel,
    /// Which reviews run by themselves on the open video.
    review_switches: Vec<bardo_app::ReviewSwitchView>,
    /// Versions in other languages, at the Script stage.
    versions: Option<bardo_app::VersionsView>,
    versions_error: Option<Text>,
    /// A version held back at a budget: the channel, and what it costs.
    version_ask: Option<(ChannelId, SpendEstimate)>,
    /// A narration held back at the scenes' pictures or at a budget.
    narration_ask: Option<NarrationAsk>,
    /// Choosing or reading a recording to import; dropping it stops
    /// waiting for the result.
    choosing_recording: Option<Task<()>>,
    /// Whether the chosen file is being read.
    reading_recording: bool,
    /// A recording read and waiting for the user to confirm the import,
    /// with what aligning it would cost.
    recording: Option<(Recording, SpendEstimate)>,
    /// An import held back at the scenes' pictures or at a budget.
    import_ask: Option<NarrationAsk>,
    /// Importing a capture, and what the Capture stage says.
    capture: capture::CaptureImport,
    /// The take prompt open in the Capture stage, as the user types it.
    take_prompt_editor: Entity<TextareaState>,
    /// The video's cap on performed takes, as the user types it.
    take_cap_input: Entity<InputState>,
    /// The music prompt card, and the prompt as the user types it.
    music: Option<MusicPromptView>,
    music_editor: Entity<TextareaState>,
    /// The prompt text the field was last filled with.
    music_loaded: Option<String>,
    music_error: Option<Text>,
    music_notice: Option<Text>,
    /// The music prompt waiting on a budget answer.
    music_ask: Option<SpendEstimate>,
    /// The music made from the prompt: the track in use and the one in
    /// review.
    tracks: Option<MusicTracksView>,
    /// The track loaded for playback, once the user plays one.
    track_player: Option<MusicTrackPlayer>,
    track_error: Option<Text>,
    track_notice: Option<Text>,
    /// The provider picked beside **Generate music** (#574).
    music_provider: Provider,
    /// A track waiting on a budget answer.
    /// The budget question, with the provider whose estimate it shows.
    track_ask: Option<(Provider, SpendEstimate)>,
    /// A long video's YouTube thumbnail, and its text and background
    /// prompt as typed.
    thumbnail: Option<ThumbnailView>,
    thumbnail_text: Entity<InputState>,
    thumbnail_prompt: Entity<TextareaState>,
    /// The text and prompt the fields were last filled with.
    thumbnail_loaded: Option<(String, String)>,
    thumbnail_error: Option<Text>,
    /// Why a press on the thumbnail card did nothing, under its button.
    thumbnail_refused: Option<(youtube::ThumbnailButton, Text)>,
    /// Writing or drawing waiting on a budget answer.
    thumbnail_ask: Option<(youtube::ThumbnailCall, SpendEstimate)>,
    /// The picture being made off the UI thread; dropping it stops
    /// waiting for it.
    thumbnail_saving: Option<Task<()>>,
    /// A long video's YouTube chapters.
    chapters: Option<ChaptersView>,
    chapters_error: Option<Text>,
    /// Why the chapters were not written, under the button.
    chapters_refused: Option<Text>,
    chapters_ask: Option<SpendEstimate>,
    /// Whether the question about a budget just opened in the thumbnail's
    /// card and in the chapters', to scroll into view with its button
    /// (#934). One each: both questions may be open.
    thumbnail_asked: Rc<Cell<bool>>,
    chapters_asked: Rc<Cell<bool>>,
    /// The chapter whose title is being typed, and its field.
    chapter_editing: Option<Duration>,
    chapter_title: Entity<InputState>,
    /// The Render stage's review of the project's cut.
    render_review: Option<RenderReview>,
    /// Where the project's renders stand, for its Render stage.
    render_summary: Option<RenderSummary>,
    /// What the last check found; applies while the cut stays the same.
    render_found: Option<bardo_app::CheckFound>,
    /// The encoders and the mix being checked off the UI thread; dropping
    /// it stops waiting for the result.
    render_checking: Option<Task<()>>,
    /// The last check failed: no new one starts until "Check again".
    render_check_failed: bool,
    /// Targets the user ticked in or out of the render; the others follow
    /// whether their last file is current.
    render_choices: Vec<(NetworkAccountId, bool)>,
    /// The target open in the inspector.
    selected_target: Option<NetworkAccountId>,
    /// The shown target's settings for this video (#360): the network the
    /// boxes hold, and its frame, size and codec as picked.
    render_draft: Option<(Network, RenderSettingsDraft)>,
    render_bitrate: Entity<InputState>,
    render_max_duration: Entity<InputState>,
    render_loudness: Entity<InputState>,
    render_settings_errors: Vec<bardo_app::bardo_domain::NetworkAccountFieldError>,
    render_settings_saved: bool,
    /// "Render" was clicked: the page asks before the job starts.
    confirm_render: bool,
    /// Its answer takes the keyboard as it opens: the button that asked
    /// goes away.
    render_answer: Rc<Cell<bool>>,
    /// That button takes it back once the user goes back.
    render_back: Rc<Cell<bool>>,
    /// Asks before files that show an earlier cut are exported (#962).
    confirm_export: bool,
    /// As [`Self::render_answer`] and [`Self::render_back`], for *Export*.
    export_answer: Rc<Cell<bool>>,
    export_back: Rc<Cell<bool>>,
    render_error: Option<Text>,
    /// The Publish stage: every network's metadata and export.
    export_view: Option<ExportView>,
    /// The YouTube post's curve over the project's cut, with the project
    /// and the latest metrics sync it was read for: read again only when
    /// either moves, or on `reload` (the editor closed, the cut may differ).
    post_retention: Option<(PostRetentionKey, Option<bardo_app::CutRetention>)>,
    /// Where the project's exports stand, for its Publish stage.
    export_summary: Option<ExportSummary>,
    export_error: Option<Text>,
    /// Why the picked network's texts could not start being written again.
    rewrite_error: Option<Text>,
    /// Reading the Publish stage failed; cleared by the next good read.
    export_load_error: Option<Text>,
    export_notice: Option<Text>,
    /// Writing the metadata waits on a budget answer.
    metadata_ask: Option<(export::Rewrite, SpendEstimate)>,
    /// "Write again" was clicked over edited metadata: the page asks first.
    confirm_metadata: Option<export::Rewrite>,
    /// The picture that stands for the video where a post has none of its
    /// own, and its miniature.
    post_picture: Option<bardo_app::Pictured>,
    post_pictures: crate::miniatures::MiniatureLoader,
    /// Networks the user ticked in or out of the export; the others follow
    /// whether their last export is current.
    export_choices: Vec<(Network, bool)>,
    /// The network open in the inspector.
    selected_network: Option<Network>,
    metadata_title: Entity<InputState>,
    metadata_description: Entity<TextareaState>,
    metadata_tags: Entity<InputState>,
    /// The network and stored metadata the fields were last filled with.
    metadata_loaded: Option<(Network, VideoMetadataDraft)>,
    /// The post's link as the user pastes it.
    post_link: Entity<InputState>,
    /// "Change link" was clicked on a linked post.
    post_editing: bool,
    /// Gives the keyboard to what follows the link's field once it closes:
    /// *Open post* (#1019).
    post_after: Rc<Cell<bool>>,
    /// The question about unlinking a post just opened: *Keep* takes the
    /// keyboard.
    post_keep: Rc<Cell<bool>>,
    /// "Unlink" was clicked: the inspector asks first.
    post_confirm_remove: bool,
    /// Why the last link, unlink or sync did not happen, as said.
    post_error: Option<PostSaid>,
    /// Linking a post was refused because it replaces an upload: the
    /// inspector asks first.
    post_confirm_replace: bool,
    /// The last page re-check of the shown video's found media (#442),
    /// kept until another video is shown.
    page_checks: Option<credits::PageChecks>,
    /// A page re-check running off the UI thread.
    page_checking: Option<credits::PageChecking>,
    /// The upload review of the shown network as stored now, when Bardo
    /// uploads to it.
    upload_now: Option<UploadReview>,
    /// "Review upload" was clicked: the review the user sees and their
    /// choices, kept until they upload or go back.
    upload_draft: Option<(UploadReview, UploadChoices)>,
    /// Why the upload did not start, or what its job action did not do.
    upload_error: Option<Text>,
    /// The post would reach the network's budget (X bills each post): the
    /// review asks before it goes.
    upload_budget_ask: Option<SpendEstimate>,
    /// "Schedule" is chosen in the open review.
    upload_scheduled: bool,
    /// The publish date and time as the user types them, in the review or
    /// when changing a scheduled upload's time.
    schedule_date: Entity<InputState>,
    schedule_time: Entity<InputState>,
    /// Why the typed publish time cannot be used.
    schedule_problem: Option<Text>,
    /// A Reel's cover time as the user types it, in the review.
    upload_cover: Entity<InputState>,
    /// Why the typed cover time cannot be used.
    cover_problem: Option<Text>,
    /// The keys of an ad's review items the user ticked on the Publish
    /// stage, for its export and every upload review.
    ad_acknowledged: Vec<String>,
    /// The commercial disclosure picked in an ad's open upload review;
    /// `None` keeps its default.
    ad_disclosure: Option<bardo_app::bardo_domain::CommercialDisclosure>,
    /// A paid Reel's brand accounts as the user types them.
    ad_sponsors: Entity<InputState>,
    /// Why the typed brand accounts cannot go.
    sponsor_problem: Option<Text>,
    /// Checking an ad's post texts would pass Claude's budget: asked first.
    posts_check_ask: Option<SpendEstimate>,
    /// An ad's export for ads (#283).
    placements: placements::Placements,
    /// "Change time" or "Cancel schedule" was clicked on a scheduled upload.
    schedule_edit: Option<upload::ScheduleEdit>,
    /// The change being sent to the network.
    schedule_task: Option<Task<()>>,
    /// How the last change ended.
    schedule_notice: Option<(Tone, Text)>,
    /// An ad project's Brief stage; `None` for any other project.
    brief: Option<bardo_app::BriefView>,
    /// The offer, the call to action and the link of this video, as the
    /// user types them.
    brief_offer: Entity<InputState>,
    brief_call_to_action: Entity<InputState>,
    brief_link: Entity<InputState>,
    /// The Highlight stage of the open video, when it is a highlight.
    highlight: Option<HighlightStage>,
    /// Something the stages show was changed where no window was at hand.
    reload_soon: bool,
    highlight_form: highlight::CreditForm,
    /// The stored words the three fields were last filled with.
    brief_loaded: Option<(String, String, String)>,
    brief_errors: Vec<bardo_app::bardo_domain::BriefFieldError>,
    brief_error: Option<Text>,
    brief_notice: Option<Text>,
    /// An ad's end card (#281), for its editor in the Scenes inspector.
    end_card: Option<bardo_app::EndCardView>,
    /// Its headline and second line as the user types them.
    card_headline: Entity<InputState>,
    card_second_line: Entity<InputState>,
    /// The stored lines the two fields were last filled with.
    card_loaded: Option<(String, String)>,
    card_errors: Vec<bardo_app::bardo_domain::CardFieldError>,
    card_notice: Option<Text>,
    editor: Entity<EditorState>,
    /// The stored text last placed in the editor.
    loaded: Option<String>,
    /// The script as a page: its tabs, its lines and its marks (#903).
    page: ScriptPage,
    /// What is typed on the stage and not saved (#951).
    unsaved: unsaved::Unsaved,
    field_error: Option<ScriptFieldError>,
    error: Option<Text>,
    notice: Option<Text>,
    prompt_shown: Option<PromptShown>,
    revision: u64,
    _poll: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl ProjectsScreen {
    pub fn new(bardo: Entity<Bardo>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let narrator_select = cx.new(|cx| {
            SelectState::new(SearchableVec::new(Vec::new()), None, window, cx).searchable(true)
        });
        let format_select =
            cx.new(|cx| SelectState::new(SearchableVec::new(Vec::new()), None, window, cx));
        let length_select =
            cx.new(|cx| SelectState::new(SearchableVec::new(Vec::new()), None, window, cx));
        let style_select = cx.new(|cx| {
            SelectState::new(SearchableVec::new(Vec::new()), None, window, cx).searchable(true)
        });
        let mode_select =
            cx.new(|cx| SelectState::new(SearchableVec::new(Vec::new()), None, window, cx));
        let spend_cap_input = cx.new(|cx| InputState::new(window, cx));
        let editor = cx.new(|cx| kit::sheet_state(window, cx));
        let script_note = cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, 5));
        let scene_editor = cx.new(|cx| TextareaState::new(window, cx).auto_grow(3, 8));
        let music_editor = cx.new(|cx| TextareaState::new(window, cx).auto_grow(3, 8));
        let take_prompt_editor = cx.new(|cx| TextareaState::new(window, cx).auto_grow(3, 8));
        let take_cap_input = cx.new(|cx| InputState::new(window, cx));
        let thumbnail_text = cx.new(|cx| InputState::new(window, cx));
        let thumbnail_prompt = cx.new(|cx| TextareaState::new(window, cx).auto_grow(2, 6));
        let chapter_title = cx.new(|cx| InputState::new(window, cx));
        let metadata_title = cx.new(|cx| InputState::new(window, cx));
        let metadata_description = cx.new(|cx| TextareaState::new(window, cx).auto_grow(4, 12));
        let metadata_tags = cx.new(|cx| InputState::new(window, cx));
        let post_link = cx.new(|cx| InputState::new(window, cx));
        let schedule_date = cx.new(|cx| InputState::new(window, cx));
        let schedule_time = cx.new(|cx| InputState::new(window, cx));
        let upload_cover = cx.new(|cx| InputState::new(window, cx));
        let ad_sponsors = cx.new(|cx| InputState::new(window, cx).placeholder("17841400000000000"));
        let placements = placements::Placements::new(window, cx);
        let brief_offer = cx.new(|cx| InputState::new(window, cx));
        let brief_call_to_action = cx.new(|cx| InputState::new(window, cx));
        let brief_link = cx.new(|cx| InputState::new(window, cx));
        let highlight_form = highlight::CreditForm::new(&bardo, window, cx);
        let card_headline = cx.new(|cx| InputState::new(window, cx));
        let render_bitrate = cx.new(|cx| InputState::new(window, cx));
        let render_max_duration = cx.new(|cx| InputState::new(window, cx));
        let render_loudness = cx.new(|cx| InputState::new(window, cx));
        let card_second_line = cx.new(|cx| InputState::new(window, cx));
        let poll = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL_EVERY).await;
                if this
                    .update_in(cx, |this, window, cx| this.poll(window, cx))
                    .is_err()
                {
                    break;
                }
            }
        });
        // Typing updates the counters and retires a "saved" notice.
        let typed = |this: &mut Self, event: &InputEvent, cx: &mut Context<Self>| {
            if matches!(event, InputEvent::Change) {
                if this.export_notice == Some(Text::MetadataSaved) {
                    this.export_notice = None;
                }
                cx.notify();
            }
        };
        let subscriptions = vec![
            cx.subscribe(&metadata_title, move |this, _, event, cx| {
                typed(this, event, cx)
            }),
            cx.subscribe(&metadata_description, move |this, _, event, cx| {
                typed(this, event, cx)
            }),
            cx.subscribe(&metadata_tags, move |this, _, event, cx| {
                typed(this, event, cx)
            }),
            cx.subscribe_in(
                &post_link,
                window,
                |this, _, event: &InputEvent, window, cx| match event {
                    InputEvent::Change if this.post_error.is_some() => {
                        this.post_error = None;
                        cx.notify();
                    }
                    InputEvent::PressEnter { .. } => {
                        let view = this.export_view.as_ref();
                        let shown = view.and_then(|view| this.shown_network(view));
                        if let Some(network) = shown.map(|target| target.network) {
                            this.mark_posted(network, false, window, cx);
                        }
                    }
                    _ => {}
                },
            ),
            cx.subscribe_in(
                &chapter_title,
                window,
                |this, _, event: &InputEvent, window, cx| {
                    if matches!(event, InputEvent::PressEnter { .. }) {
                        this.save_chapter_title(window, cx);
                    }
                },
            ),
            cx.subscribe(&schedule_date, |this, _, event: &InputEvent, cx| {
                this.schedule_typed(event, cx)
            }),
            cx.subscribe(&schedule_time, |this, _, event: &InputEvent, cx| {
                this.schedule_typed(event, cx)
            }),
            cx.subscribe(&upload_cover, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) && this.cover_problem.is_some() {
                    this.cover_problem = None;
                    cx.notify();
                }
            }),
            cx.subscribe_in(
                &narrator_select,
                window,
                |this,
                 _,
                 event: &SelectEvent<SearchableVec<Choice<Option<PersonaId>>>>,
                 window,
                 cx| {
                    if let SelectEvent::Confirm(Some(persona)) = event {
                        this.set_narrator(*persona, window, cx);
                    }
                },
            ),
            cx.subscribe_in(
                &format_select,
                window,
                |this,
                 _,
                 event: &SelectEvent<SearchableVec<Choice<Option<VideoFormat>>>>,
                 window,
                 cx| {
                    if let SelectEvent::Confirm(Some(format)) = event {
                        this.set_format(*format, window, cx);
                    }
                },
            ),
            cx.subscribe_in(
                &length_select,
                window,
                |this,
                 _,
                 event: &SelectEvent<SearchableVec<Choice<Option<VideoLength>>>>,
                 window,
                 cx| {
                    if let SelectEvent::Confirm(Some(length)) = event {
                        this.set_length(*length, window, cx);
                    }
                },
            ),
            cx.subscribe_in(
                &style_select,
                window,
                |this,
                 _,
                 event: &SelectEvent<SearchableVec<Choice<Option<StyleChoice>>>>,
                 window,
                 cx| {
                    if let SelectEvent::Confirm(Some(style)) = event {
                        this.set_style(*style, window, cx);
                    }
                },
            ),
            cx.subscribe_in(
                &mode_select,
                window,
                |this, _, event: &SelectEvent<SearchableVec<ModeOption>>, window, cx| {
                    if let SelectEvent::Confirm(Some(mode)) = event {
                        this.set_mode(*mode, window, cx);
                    }
                },
            ),
        ];
        let mut subscriptions = subscriptions;
        // Typing a render setting clears what the last save said.
        for input in [&render_bitrate, &render_max_duration, &render_loudness] {
            subscriptions.push(cx.subscribe(input, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.render_settings_errors.clear();
                    this.render_settings_saved = false;
                    cx.notify();
                }
            }));
        }
        let who_appears = cx.new(|_| WhoAppearsPanel::new(bardo.clone()));
        // A new pick marks the plan for review: the stage reads it again.
        subscriptions.push(
            cx.subscribe(&who_appears, |this, _, _: &WhoAppearsChanged, cx| {
                if let Some(id) = this.project {
                    this.load_scenes(id, cx);
                }
                cx.notify();
            }),
        );
        let dossier = cx.new(|cx| DossierPanel::new(bardo.clone(), window, cx));
        // What is typed in these panels is kept with the video too (#1011).
        let media = dossier.read(cx).media().clone();
        let pool = media.read(cx).pool().clone();
        subscriptions.push(cx.observe(&who_appears, |this, _, cx| this.panel_moved(cx)));
        subscriptions.push(cx.observe(&dossier, |this, _, cx| this.panel_moved(cx)));
        subscriptions.push(cx.observe(&media, |this, _, cx| this.panel_moved(cx)));
        subscriptions.push(cx.observe(&pool, |this, _, cx| this.panel_moved(cx)));
        // A change to the dossier changes the stages' marks and what the
        // script and scene plan read: read the video again.
        subscriptions.push(cx.subscribe_in(
            &dossier,
            window,
            |this, _, _: &DossierChanged, window, cx| {
                this.load(window, cx);
                cx.notify();
            },
        ));
        let dossier_media = dossier.read(cx).media().clone();
        subscriptions.push(cx.subscribe_in(
            &dossier_media,
            window,
            |this, _, _: &DossierChanged, window, cx| {
                this.load(window, cx);
                cx.notify();
            },
        ));
        subscriptions.push(
            cx.subscribe(&dossier_media, |this, _, event: &PickExcerpt, cx| {
                if let Some(project) = this.project {
                    this.pause_control();
                    cx.emit(OpenEditor {
                        project,
                        at: EditorAt::Map(event.0),
                    });
                }
            }),
        );
        let run_ahead = cx.new(|cx| RunAheadPanel::new(bardo.clone(), window, cx));
        subscriptions.push(cx.observe(&run_ahead, |_, _, cx| cx.notify()));
        subscriptions.push(cx.subscribe_in(
            &run_ahead,
            window,
            |this, _, event: &RunAheadEvent, window, cx| match event {
                RunAheadEvent::Changed => {
                    cx.emit(RunsMoved);
                    this.load(window, cx);
                    cx.notify();
                }
                RunAheadEvent::Open(stage, pick) => {
                    match *pick {
                        Some(UnseenPick::Scene(scene)) => {
                            this.selected_scene = Some(scene);
                            this.show_scene_details(cx);
                        }
                        Some(UnseenPick::File(render)) => this.pick_render(render, window, cx),
                        Some(UnseenPick::Post(network)) => this.pick_post(network, window, cx),
                        Some(UnseenPick::Entry(entry)) => {
                            let scroll = this.page_scroll.clone();
                            this.dossier
                                .update(cx, |dossier, cx| dossier.show_entry(entry, scroll, cx));
                        }
                        Some(UnseenPick::Found(found)) => {
                            let scroll = this.page_scroll.clone();
                            this.dossier
                                .update(cx, |dossier, cx| dossier.show_found(found, scroll, cx));
                        }
                        Some(UnseenPick::Music | UnseenPick::Thumbnail) | None => {}
                    }
                    this.pick_stage(*stage, cx);
                    // Their cards may be out of sight on that stage.
                    match *pick {
                        Some(UnseenPick::Music) => {
                            this.show_music(window, cx);
                            crate::layout::fold_attention(cx);
                        }
                        Some(UnseenPick::Thumbnail) => {
                            this.show_lacking(PostLack::Thumbnail, window, cx)
                        }
                        _ => {}
                    }
                }
            },
        ));
        let learned_style = cx.new(|_| StyleUsePanel::new(bardo.clone()));
        // The estimates are of prompts that hold the style, and the
        // Narration stage shows its delivery notes: read the video again.
        subscriptions.push(cx.subscribe_in(
            &learned_style,
            window,
            |this, _, _: &StyleUseChanged, window, cx| {
                this.load(window, cx);
                // Apply to this video may have set the format (#390) and
                // the graphics of a loose one (#504).
                this.fill_format(window, cx);
                this.graphics
                    .update(cx, |form, cx| form.refresh_video(window, cx));
                cx.notify();
            },
        ));
        let graphics = cx.new(|cx| GraphicsForm::new(bardo.clone(), window, cx));
        subscriptions.push(cx.subscribe_in(
            &graphics,
            window,
            |this, _, _: &VideoGraphicsChanged, window, cx| {
                this.load(window, cx);
                this.learned_style
                    .update(cx, |panel, cx| panel.read_suggestions(cx));
                cx.notify();
            },
        ));
        // The caret in a mark leads to its note (#903).
        subscriptions.push(cx.observe_in(&editor, window, |this, _, window, cx| {
            this.follow_caret(window, cx);
        }));
        // How long the script runs follows it as it is typed (#853).
        subscriptions.push(cx.subscribe(&editor, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        }));
        // Typed on a stage, kept a while after (#951, #953).
        let areas = [
            &music_editor,
            &scene_editor,
            &take_prompt_editor,
            &thumbnail_prompt,
            &metadata_description,
            placements.primary(),
        ];
        for area in areas {
            subscriptions.push(cx.subscribe(area, Self::kept_as_typed));
        }
        let lines = [
            &thumbnail_text,
            &chapter_title,
            &metadata_title,
            &metadata_tags,
            &brief_offer,
            &brief_call_to_action,
            &brief_link,
            &card_headline,
            &card_second_line,
            placements.headline(),
        ];
        for line in lines {
            subscriptions.push(cx.subscribe(line, Self::kept_as_typed));
        }
        // Bardo closing: by its window, or by itself for an update.
        subscriptions.push(cx.on_release(|this, cx| {
            this.keep_unsaved(cx);
        }));
        subscriptions.push(cx.on_app_quit(|this, cx| {
            this.keep_unsaved(cx);
            async {}
        }));
        // The price, and whether the button waits, follow the note. A
        // question about the cost of another note goes (#854).
        subscriptions.push(
            cx.subscribe(&script_note, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.unsaved.touched();
                    this.script_ask = None;
                    cx.notify();
                }
            }),
        );
        // Typing in the brief shows Save, and clears what the last save
        // said.
        // Typing on the end card shows Save, and clears what the last
        // save said.
        for input in [&card_headline, &card_second_line] {
            subscriptions.push(cx.subscribe(input, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.card_errors.clear();
                    this.card_notice = None;
                    cx.notify();
                }
            }));
        }
        for input in [&brief_offer, &brief_call_to_action, &brief_link] {
            subscriptions.push(cx.subscribe(input, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.brief_errors.clear();
                    this.brief_notice = None;
                    cx.notify();
                }
            }));
        }
        // What is typed may be what a press was refused for.
        let refused = |this: &mut Self, event: &InputEvent, cx: &mut Context<Self>| {
            if matches!(event, InputEvent::Change) && this.thumbnail_refused.take().is_some() {
                cx.notify();
            }
        };
        subscriptions.push(cx.subscribe(&thumbnail_text, move |this, _, event, cx| {
            refused(this, event, cx)
        }));
        subscriptions.push(cx.subscribe(&thumbnail_prompt, move |this, _, event, cx| {
            refused(this, event, cx)
        }));
        let revision = bardo.read(cx).jobs_revision();
        let mut screen = Self {
            target_keys: crate::parts::list_focus(cx),
            bardo,
            stretches_shown: None,
            record_saving: Default::default(),
            channels: Vec::new(),
            narrator_select,
            format_select,
            length_select,
            style_select,
            mode_select,
            production: None,
            spend_cap_input,
            spend_cap_note: None,
            summary: None,
            models: None,
            settings_focus: cx.focus_handle(),
            post_focus: cx.focus_handle(),
            post_after: Rc::default(),
            post_keep: Rc::default(),
            ad_focus: cx.focus_handle(),
            channel: None,
            loose: false,
            loose_form: None,
            list: list::VideoList::new(),
            move_form: None,
            new_ad: None,
            projects: Vec::new(),
            concepts: Default::default(),
            archived: Default::default(),
            show_archived: false,
            removal: None,
            removal_back: Rc::default(),
            who_appears,
            learned_style,
            graphics,
            dossier,
            run_ahead,
            dossier_started: false,
            real_people: Default::default(),
            project: None,
            stage: Stage::Script,
            selected_scene: None,
            opened_scene: Cell::new(None),
            cutouts: Vec::new(),
            scene_keys: cx.focus_handle(),
            scene_scroll: ScrollHandle::new(),
            page_scroll: ScrollHandle::new(),
            page_opened: Rc::default(),
            settings_scroll: ScrollHandle::new(),
            inspector_scroll: ScrollHandle::new(),
            publish_scroll: ScrollHandle::new(),
            led_to: LedTo::default(),
            offers_music: false,
            pending_only: false,
            drawn: stage_help::DrawnCell::default(),
            on_field: stage_help::FieldFocus::default(),
            view: None,
            narration: None,
            player: None,
            wave: None,
            wave_making: None,
            stage_player: Default::default(),
            words_scroll: ScrollHandle::new(),
            word_shown: Cell::default(),
            was_playing: false,
            narration_error: None,
            scenes: None,
            scene_guides: Vec::new(),
            scenes_error: None,
            editing_scene: None,
            found_slider: None,
            composed_form: None,
            custom_form: None,
            three_d_form: None,
            take_frames: Default::default(),
            scene_frames: Default::default(),
            scene_editor,
            scene_field_error: None,
            scene_chat: scene_chat::SceneChat::new(),
            confirm_replan: false,
            scenes_ask: None,
            clips_paid_ask: None,
            script_ask: None,
            script_note,
            note_sent: None,
            note_of: None,
            claims_ask: None,
            dossier_check_ask: None,
            script_review: Default::default(),
            made_review: Default::default(),
            narration_check: Default::default(),
            post_review: Default::default(),
            review_switches: Vec::new(),
            check_refused: None,
            guide_refused: None,
            versions: None,
            versions_error: None,
            version_ask: None,
            narration_ask: None,
            choosing_recording: None,
            reading_recording: false,
            recording: None,
            import_ask: None,
            capture: capture::CaptureImport::default(),
            music: None,
            music_editor,
            take_prompt_editor,
            take_cap_input,
            music_loaded: None,
            music_error: None,
            music_notice: None,
            music_ask: None,
            tracks: None,
            track_player: None,
            track_error: None,
            track_notice: None,
            music_provider: Provider::ElevenLabs,
            track_ask: None,
            thumbnail: None,
            thumbnail_text,
            thumbnail_prompt,
            thumbnail_loaded: None,
            thumbnail_error: None,
            thumbnail_refused: None,
            thumbnail_ask: None,
            thumbnail_saving: None,
            chapters: None,
            chapters_error: None,
            chapters_refused: None,
            chapters_ask: None,
            thumbnail_asked: Rc::default(),
            chapters_asked: Rc::default(),
            chapter_editing: None,
            chapter_title,
            render_review: None,
            render_summary: None,
            render_found: None,
            render_checking: None,
            render_check_failed: false,
            render_choices: Vec::new(),
            render_draft: None,
            render_bitrate,
            render_max_duration,
            render_loudness,
            render_settings_errors: Vec::new(),
            render_settings_saved: false,
            selected_target: None,
            confirm_render: false,
            render_answer: Rc::default(),
            render_back: Rc::default(),
            confirm_export: false,
            export_answer: Rc::default(),
            export_back: Rc::default(),
            render_error: None,
            export_view: None,
            post_retention: None,
            export_summary: None,
            export_error: None,
            rewrite_error: None,
            export_load_error: None,
            export_notice: None,
            metadata_ask: None,
            confirm_metadata: None,
            post_picture: None,
            post_pictures: Default::default(),
            export_choices: Vec::new(),
            selected_network: None,
            metadata_title,
            metadata_description,
            metadata_tags,
            metadata_loaded: None,
            post_link,
            post_editing: false,
            post_confirm_remove: false,
            post_error: None,
            post_confirm_replace: false,
            page_checks: None,
            page_checking: None,
            upload_now: None,
            upload_draft: None,
            upload_error: None,
            upload_budget_ask: None,
            upload_scheduled: false,
            schedule_date,
            schedule_time,
            schedule_problem: None,
            upload_cover,
            ad_acknowledged: Vec::new(),
            ad_disclosure: None,
            ad_sponsors,
            sponsor_problem: None,
            posts_check_ask: None,
            placements,
            cover_problem: None,
            schedule_edit: None,
            schedule_task: None,
            schedule_notice: None,
            brief: None,
            brief_offer,
            brief_call_to_action,
            brief_link,
            highlight: None,
            reload_soon: false,
            highlight_form,
            brief_loaded: None,
            brief_errors: Vec::new(),
            brief_error: None,
            brief_notice: None,
            end_card: None,
            card_headline,
            card_second_line,
            card_loaded: None,
            card_errors: Vec::new(),
            card_notice: None,
            editor,
            loaded: None,
            page: ScriptPage::default(),
            unsaved: Default::default(),
            field_error: None,
            error: None,
            notice: None,
            prompt_shown: None,
            revision,
            _poll: poll,
            _subscriptions: subscriptions,
        };
        screen.reload(window, cx);
        screen
    }

    #[cfg(test)]
    pub(crate) fn refuse_checks_for_tests(&mut self, why: Text) {
        self.check_refused = Some(why);
        self.guide_refused = Some((0, why));
    }

    #[cfg(test)]
    pub(crate) fn checks_refused_for_tests(&self) -> bool {
        self.check_refused.is_some() || self.guide_refused.is_some()
    }

    /// Re-reads channels and projects (themes approved elsewhere start new
    /// ones), keeping the selection when it still exists.
    pub fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.post_retention = None;
        self.error = None;
        self.notice = None;
        // A key saved, or another model picked, in Settings is the way out
        // of these.
        self.check_refused = None;
        self.guide_refused = None;
        // Back on the place, a stage opens on what waits by now.
        self.opened_scene.set(None);
        self.channels = self.bardo.read(cx).channels().unwrap_or_default();
        let loose = self.bardo.read(cx).loose_open();
        if loose != self.loose {
            self.loose = loose;
            // Words typed there are still *No project*'s: the shell asks
            // before they go (#1007).
            self.put_loose_form_away(cx);
            self.move_form = None;
            self.new_ad = None;
            self.project = None;
            self.show_archived = false;
            self.list_another_project();
        }
        if loose {
            self.channel = None;
            self.load_projects(cx);
            let keep = self
                .project
                .filter(|id| self.projects.iter().any(|p| p.id == *id));
            match keep {
                Some(_) => {
                    self.load(window, cx);
                    self.fill_narrator(window, cx);
                    self.fill_format(window, cx);
                }
                None => {
                    let first = self.projects.first().map(|project| project.id);
                    self.select_project(first, window, cx);
                }
            }
            self.load_list(cx);
            cx.notify();
            return;
        }
        let keep = self
            .channel
            .filter(|id| self.channels.iter().any(|c| c.id == *id));
        let target = keep.or_else(|| self.channels.first().map(|c| c.id));
        match target {
            Some(_) if keep.is_some() => {
                self.load_projects(cx);
                self.load(window, cx);
                // Personas may have been added or renamed elsewhere.
                self.fill_narrator(window, cx);
                self.fill_format(window, cx);
            }
            Some(id) => self.select_channel(id, window, cx),
            None => {
                self.leave_texts(cx);
                self.channel = None;
                self.projects.clear();
                self.project = None;
                self.view = None;
            }
        }
        self.load_list(cx);
        cx.notify();
    }

    /// Selects `project` on its channel, for an editor opened from
    /// elsewhere (Performance's "Show in editor").
    pub fn show_project(
        &mut self,
        project: VideoProjectId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The Overview features the video the user opened last (#397).
        self.bardo.read(cx).video_opened(project);
        self.leave_list(cx);
        if self.project == Some(project) {
            return;
        }
        let bardo = self.bardo.read(cx);
        if self.loose {
            if bardo
                .loose_videos()
                .is_ok_and(|videos| videos.iter().any(|v| v.id == project))
            {
                let archived = bardo.archived_videos().contains(&project);
                if archived != self.show_archived {
                    self.show_archived = archived;
                    self.load_projects(cx);
                }
                self.select_project(Some(project), window, cx);
            }
            return;
        }
        let Some(channel) = self
            .channels
            .iter()
            .map(|channel| channel.id)
            .find(|channel| {
                bardo
                    .video_projects(*channel)
                    .is_ok_and(|projects| projects.iter().any(|p| p.id == project))
            })
        else {
            return;
        };
        // An archived video is listed with the archived ones.
        let archived = self.bardo.read(cx).archived_videos().contains(&project);
        if archived != self.show_archived {
            self.show_archived = archived;
            self.channel = None;
        }
        if self.channel != Some(channel) {
            self.channel = Some(channel);
            self.load_projects(cx);
        }
        self.select_project(Some(project), window, cx);
    }

    fn select_channel(&mut self, id: ChannelId, window: &mut Window, cx: &mut Context<Self>) {
        self.channel = Some(id);
        self.project = None;
        self.load_projects(cx);
        let first = self.projects.first().map(|project| project.id);
        self.select_project(first, window, cx);
    }

    fn load_projects(&mut self, cx: &mut Context<Self>) {
        let listed = match (self.loose, self.channel) {
            (true, _) => self.bardo.read(cx).loose_videos().map_err(|_| ()),
            (false, Some(channel)) => self.bardo.read(cx).video_projects(channel).map_err(|_| ()),
            (false, None) => return,
        };
        let archived = self.bardo.read(cx).archived_videos();
        let show_archived = self.show_archived;
        match listed {
            // The list shows the archived videos, or the others (#336).
            Ok(projects) => {
                self.projects = projects
                    .into_iter()
                    .filter(|project| archived.contains(&project.id) == show_archived)
                    .collect();
            }
            Err(_) => {
                self.projects.clear();
                self.error = Some(Text::ProjectsNotLoaded);
            }
        }
        self.archived = archived;
        let bardo = self.bardo.read(cx);
        self.concepts = self
            .projects
            .iter()
            .filter(|project| bardo.is_concept_project(project))
            .map(|project| project.id)
            .collect();
        if self
            .project
            .is_some_and(|id| !self.projects.iter().any(|p| p.id == id))
        {
            self.project = self.projects.first().map(|project| project.id);
        }
    }

    fn kept_as_typed<T>(&mut self, _: Entity<T>, event: &InputEvent, cx: &mut Context<Self>) {
        if matches!(event, InputEvent::Change) {
            self.unsaved.touched();
            cx.notify();
        }
    }

    fn select_project(
        &mut self,
        id: Option<VideoProjectId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.project = id;
        // Another video's settings were open: they close (#366).
        self.bardo
            .update(cx, |bardo, _| bardo.close_video_settings());
        self.removal = None;
        self.move_form = None;
        // What is typed and not saved stays with the video it is of (#951).
        self.leave_texts(cx);
        self.page.reset();
        self.page_scroll.set_offset(point(px(0.), px(0.)));
        self.page_opened.ask();
        // The cap box is filled again from the next project's own cap.
        self.production = None;
        self.spend_cap_note = None;
        self.field_error = None;
        self.error = None;
        self.notice = None;
        self.prompt_shown = None;
        self.player = None;
        self.words_scroll.set_offset(point(px(0.), px(0.)));
        self.narration_error = None;
        self.scenes_error = None;
        self.scene_field_error = None;
        self.scene_chat.reset();
        self.confirm_replan = false;
        self.scenes_ask = None;
        self.clips_paid_ask = None;
        self.script_ask = None;
        self.claims_ask = None;
        self.dossier_check_ask = None;
        self.check_refused = None;
        self.guide_refused = None;
        self.script_review = Default::default();
        self.made_review = Default::default();
        self.narration_check = Default::default();
        self.post_review = Default::default();
        self.ad_acknowledged.clear();
        self.posts_check_ask = None;
        self.placements.reset();
        self.versions_error = None;
        self.version_ask = None;
        self.narration_ask = None;
        self.choosing_recording = None;
        self.reading_recording = false;
        self.recording = None;
        self.import_ask = None;
        self.close_control(usize::MAX, window, cx);
        self.capture = capture::CaptureImport::default();
        self.music_error = None;
        self.music_notice = None;
        self.music_ask = None;
        self.track_player = None;
        self.track_error = None;
        self.track_notice = None;
        self.track_ask = None;
        self.music_provider = Provider::ElevenLabs;
        self.thumbnail_error = None;
        self.thumbnail_refused = None;
        self.thumbnail_ask = None;
        self.thumbnail_saving = None;
        self.chapters_error = None;
        self.chapters_refused = None;
        self.chapters_ask = None;
        self.thumbnail_asked.set(false);
        self.chapters_asked.set(false);
        self.render_found = None;
        self.render_checking = None;
        self.render_check_failed = false;
        self.render_choices.clear();
        self.selected_target = None;
        self.render_draft = None;
        self.render_settings_errors.clear();
        self.render_settings_saved = false;
        self.confirm_render = false;
        self.confirm_export = false;
        self.render_error = None;
        self.export_error = None;
        self.rewrite_error = None;
        self.export_load_error = None;
        self.export_notice = None;
        self.metadata_ask = None;
        self.confirm_metadata = None;
        self.export_choices.clear();
        self.selected_network = None;
        self.brief_errors.clear();
        self.leave_highlight(cx);
        // Nor what was typed or said on another project's end card.
        self.end_card = None;
        self.card_errors.clear();
        self.card_notice = None;
        self.brief_error = None;
        self.brief_notice = None;
        self.reset_post(window, cx);
        self.selected_scene = None;
        self.opened_scene.set(None);
        self.pending_only = false;
        self.load(window, cx);
        self.stage = self
            .stages()
            .map_or(Stage::Script, |stages| opening_stage(&stages));
        self.ensure_render_checked(cx);
        self.fill_narrator(window, cx);
        self.fill_format(window, cx);
        if self.unsaved.holds_some() {
            self.error = Some(Text::UnsavedNotKept);
        }
        cx.notify();
    }

    /// Every stage of the open project and where it stands.
    fn stages(&self) -> Option<Vec<StageStatus>> {
        if self.view.as_ref()?.project.is_highlight() {
            return Some(highlight_stages(
                self.highlight.as_ref()?.standing(),
                self.render_summary.as_ref()?,
                self.export_summary.as_ref()?,
            ));
        }
        Some(project_stages(
            self.view.as_ref()?,
            self.narration.as_ref()?,
            self.scenes.as_ref()?,
            self.render_summary.as_ref()?,
            self.export_summary.as_ref()?,
        ))
    }

    /// Opens the project in the editor, at `at`.
    fn open_editor_at(&mut self, at: EditorAt, cx: &mut Context<Self>) {
        if let Some(project) = self.project {
            self.pause_control();
            cx.emit(OpenEditor { project, at });
        }
    }

    /// Shows a stage; Edit opens the project in the editor instead.
    fn pick_stage(&mut self, stage: Stage, cx: &mut Context<Self>) {
        if stage == Stage::Edit {
            self.open_editor_at(EditorAt::Cut, cx);
        } else if stage.is_page() {
            if self.stage != stage {
                self.opened_scene.set(None);
                // Another stage's page starts at its top.
                self.page_scroll.set_offset(point(px(0.), px(0.)));
                self.page_opened.ask();
            }
            if self.stage != stage {
                // A question about a cost belongs to the stage it was asked on.
                self.script_ask = None;
                self.claims_ask = None;
                self.dossier_check_ask = None;
                self.check_refused = None;
                self.guide_refused = None;
                self.script_review = Default::default();
                self.made_review = Default::default();
                self.narration_check = Default::default();
                self.post_review = Default::default();
            }
            if self.stage != stage {
                self.page.tab = ScriptTab::default();
                // Why a button of the other stage did nothing stays there.
                let bardo = self.bardo.read(cx);
                self.error = (self.error).filter(|error| bardo.ways_out(*error).is_empty());
                self.scenes_error =
                    (self.scenes_error).filter(|error| bardo.ways_out(*error).is_empty());
            }
            let opened = self.stage != stage && stage == Stage::Publish;
            self.led_to.forget();
            self.stage = stage;
            if opened {
                self.refresh_export(cx);
                self.refresh_placements(cx);
            }
            self.ensure_render_checked(cx);
            cx.notify();
        }
    }

    /// The stage on screen, when a project is open.
    /// The video open on Videos, whatever screen is on display.
    pub fn open_video(&self) -> Option<VideoProjectId> {
        self.project
    }

    /// The channel and the narrator of the open video, for the screens a
    /// refusal leads to.
    pub fn who_makes_it(&self) -> (Option<ChannelId>, Option<PersonaId>) {
        self.view.as_ref().map_or((None, None), |view| {
            let persona = view.project.persona;
            (view.project.channel, persona)
        })
    }

    /// The stages the open video shows, a locked one with what it waits
    /// on, for the command palette (#407); none while no video is open.
    pub fn stages_offered(&self, cx: &App) -> Vec<bardo_app::StageOffered> {
        if self.project.is_none() {
            return Vec::new();
        }
        let bardo = self.bardo.read(cx);
        self.stages()
            .unwrap_or_default()
            .into_iter()
            .map(|status| bardo_app::StageOffered {
                stage: status.stage,
                locked: (status.state == StageState::Locked).then(|| bardo.stage_note(status.note)),
            })
            .collect()
    }

    pub fn current_stage(&self) -> Option<Stage> {
        self.project?;
        Some(
            self.stages()
                .map_or(self.stage, |stages| self.shown_stage(&stages)),
        )
    }

    /// The stage drawn: the one picked, unless it locked since (the scenes
    /// planned again), then the one the project would open on.
    fn shown_stage(&self, stages: &[StageStatus]) -> Stage {
        if stages
            .iter()
            .any(|status| status.stage == self.stage && status.state != StageState::Locked)
        {
            self.stage
        } else {
            opening_stage(stages)
        }
    }

    /// Whether a project is open: the screen offers its tour only then.
    pub fn has_content(&self) -> bool {
        self.stages().is_some()
    }

    /// The stage on screen, and whether it has made something (a script,
    /// a narration, scenes, a clip, a cut to review): its tour is offered
    /// only then.
    pub fn stage_content(&self) -> Option<(Stage, bool)> {
        if self.list.shown {
            // The list shows no stage.
            return None;
        }
        let stage = self.shown_stage(&self.stages()?);
        let plan = self.scenes.as_ref().and_then(|scenes| scenes.plan.as_ref());
        let made = match stage {
            // A started dossier is something made.
            Stage::Dossier => self.dossier_started,
            // An ad project always has its brief to show.
            Stage::Brief => self.brief.is_some(),
            // Nor is a highlight's page ever empty.
            Stage::Highlight => self.highlight.is_some(),
            Stage::Script => self.view.as_ref().is_some_and(|view| view.script.is_some()),
            Stage::Narration => self
                .narration
                .as_ref()
                .is_some_and(|view| view.narration.is_some()),
            Stage::Capture => self
                .narration
                .as_ref()
                .is_some_and(|view| view.capture.is_some()),
            Stage::Scenes => plan.is_some(),
            Stage::Clips => plan.is_some_and(|plan| {
                plan.scenes()
                    .iter()
                    .any(|scene| scene.clip().is_some() || scene.pending_clip().is_some())
            }),
            // A cut to review: the stage shows its figures and targets.
            Stage::Render => self.render_review.is_some(),
            // Networks to post on: the stage shows their posts.
            Stage::Publish => self
                .export_view
                .as_ref()
                .is_some_and(|view| !view.targets.is_empty()),
            // The editor opens over the window instead of a stage page.
            Stage::Edit => false,
        };
        Some((stage, made))
    }

    /// Shows a stage of the open project, as the editor's "Review &
    /// render" asks.
    ///
    /// The Brief is an ad project's stage, and Highlight a highlight's:
    /// asked for while another kind of project is open (a guide link), it
    /// opens the newest of its kind, the open channel's first.
    pub fn show_stage(&mut self, stage: Stage, window: &mut Window, cx: &mut Context<Self>) {
        if stage == Stage::Brief && !self.open_project_is(VideoProject::is_ad) {
            self.show_newest(VideoProject::is_ad, window, cx);
        }
        if stage == Stage::Highlight && !self.open_project_is(VideoProject::is_highlight) {
            self.show_newest(VideoProject::is_highlight, window, cx);
        }
        self.leave_list(cx);
        self.pick_stage(stage, cx);
    }

    /// Shows scene `index` on the Scenes stage: the editor's *Open in
    /// Scenes* on a composed scene (#473).
    pub fn show_scene(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.show_stage(Stage::Scenes, window, cx);
        self.selected_scene = Some(index);
        self.show_scene_details(cx);
        cx.notify();
    }

    /// Shows the open video's music: its prompt and tracks, a tab of the
    /// Script stage.
    pub fn show_music(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_stage(Stage::Script, window, cx);
        self.page.tab = ScriptTab::Music;
        self.led_to.music.set(true);
        cx.notify();
    }

    /// *Go to the music*, as a notice offers it.
    fn music_action(&self, id: &'static str, cx: &Context<Self>) -> Action {
        Action::on(
            id,
            tr(self.bardo.read(cx), Text::MusicGo),
            kit::Rank::Quiet,
            cx.listener(|this, _: &ClickEvent, window, cx| this.show_music(window, cx)),
        )
    }

    fn open_project_is(&self, kind: fn(&VideoProject) -> bool) -> bool {
        self.project.is_some_and(|id| {
            self.projects
                .iter()
                .any(|project| project.id == id && kind(project))
        })
    }

    /// Opens the newest project of a kind there is, looking in the open
    /// channel first; nothing changes when there is none.
    fn show_newest(
        &mut self,
        kind: fn(&VideoProject) -> bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.loose {
            let found = self.projects.iter().find(|project| kind(project));
            if let Some(project) = found.map(|project| project.id) {
                self.show_project(project, window, cx);
            }
            return;
        }
        let bardo = self.bardo.read(cx);
        let open = self.channel;
        let found = open
            .into_iter()
            .chain(
                self.channels
                    .iter()
                    .map(|channel| channel.id)
                    .filter(|id| Some(*id) != open),
            )
            .find_map(|channel| bardo.video_projects(channel).ok()?.into_iter().find(kind))
            .map(|project| project.id);
        if let Some(project) = found {
            self.show_project(project, window, cx);
        }
    }

    /// The look job's walk ([`crate::showcase`]): past the Brief and the
    /// Highlight stages it goes back to the open channel's newest project
    /// that is neither, the one whose other stages have something to show.
    #[cfg(any(test, feature = "showcase"))]
    pub(crate) fn leave_special_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let special = |project: &VideoProject| project.is_ad() || project.is_highlight();
        if !self.open_project_is(special) {
            return;
        }
        let other = self
            .projects
            .iter()
            .find(|project| !special(project))
            .map(|project| project.id);
        if other.is_some() {
            self.select_project(other, window, cx);
        }
    }

    /// The settings the video's stages read: its own when it holds them
    /// (a loose video, or one that was), else its channel's.
    fn settings_of(
        &self,
        project: &VideoProject,
        cx: &App,
    ) -> Option<bardo_app::bardo_domain::ChannelDetails> {
        self.bardo.read(cx).video_details(project).ok().flatten()
    }

    /// The narrator choices: the channel's default (named), then every
    /// persona; selects the project's own persona or the default.
    fn fill_narrator(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(project) = self.view.as_ref().map(|view| view.project.clone()) else {
            return;
        };
        let bardo = self.bardo.read(cx);
        let personas = bardo.personas().unwrap_or_default();
        let channel_default = self
            .settings_of(&project, cx)
            .and_then(|details| details.default_persona())
            .and_then(|id| personas.iter().find(|persona| persona.id == id));
        let loose = project.channel.is_none();
        let default_title = match channel_default {
            Some(persona) => followed(
                bardo,
                loose,
                Text::ProjectNarratorChannel,
                "name",
                persona.details.name(),
            ),
            None if loose => tr(bardo, Text::ProjectLooseDefaultNone),
            None => tr(bardo, Text::ProjectNarratorChannelNone),
        };
        let choices = SearchableVec::new(
            std::iter::once(Choice {
                value: None,
                title: default_title,
            })
            .chain(personas.iter().map(|persona| Choice {
                value: Some(persona.id),
                title: SharedString::from(persona.details.name().to_owned()),
            }))
            .collect::<Vec<_>>(),
        );
        self.narrator_select.update(cx, |select, cx| {
            select.set_items(choices, window, cx);
            select.set_selected_value(&project.persona, window, cx);
            if select.selected_value().is_none() {
                select.set_selected_value(&None, window, cx);
            }
        });
    }

    /// The format choices: the channel's (named), then Short and Long;
    /// selects the project's own format or the channel's. Refills the
    /// length choices too, which name the format's length.
    fn fill_format(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(project) = self.view.as_ref().map(|view| view.project.clone()) else {
            return;
        };
        let bardo = self.bardo.read(cx);
        let channel_format = self
            .settings_of(&project, cx)
            .map(|details| details.format())
            .unwrap_or_default();
        let channel_title = followed(
            bardo,
            project.channel.is_none(),
            Text::ProjectFormatChannel,
            "format",
            &bardo.text(Text::VideoFormatBrief(channel_format)),
        );
        let choices = SearchableVec::new(
            std::iter::once(Choice {
                value: None,
                title: channel_title,
            })
            .chain(VideoFormat::ALL.map(|format| Choice {
                value: Some(format),
                title: tr(bardo, Text::VideoFormatBrief(format)),
            }))
            .collect::<Vec<_>>(),
        );
        self.format_select.update(cx, |select, cx| {
            select.set_items(choices, window, cx);
            select.set_selected_value(&project.format, window, cx);
        });
        self.fill_length(project.format(channel_format), project.length, window, cx);
        self.fill_style(window, cx);
    }

    /// The style choices: the channel's (named), then the notes and the
    /// catalog; selects the project's own style or the channel's.
    fn fill_style(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(project) = self.view.as_ref().map(|view| view.project.clone()) else {
            return;
        };
        let bardo = self.bardo.read(cx);
        let channel_style = self
            .settings_of(&project, cx)
            .map(|details| details.style())
            .unwrap_or_default();
        let loose = project.channel.is_none();
        // "Channel's: From the channel's notes" would read twice over, and
        // right above the same words as a choice of the video's own.
        let channel_title = match channel_style {
            StyleChoice::FromNotes if loose => tr(bardo, Text::ProjectLooseDefaultNotes),
            StyleChoice::FromNotes => tr(bardo, Text::ProjectStyleChannelNotes),
            StyleChoice::Catalog(_) => followed(
                bardo,
                loose,
                Text::ProjectStyleChannel,
                "style",
                &bardo.text(Text::VisualStyleName(channel_style)),
            ),
        };
        let choices = SearchableVec::new(
            std::iter::once(Choice {
                value: None,
                title: channel_title,
            })
            .chain(StyleChoice::all().map(|style| Choice {
                value: Some(style),
                title: tr(bardo, Text::VisualStyleName(style)),
            }))
            .collect::<Vec<_>>(),
        );
        self.style_select.update(cx, |select, cx| {
            select.set_items(choices, window, cx);
            select.set_selected_value(&project.style, window, cx);
        });
    }

    /// Saves the project's style. Nothing is drawn: the Scenes stage says
    /// which scenes are now in another style.
    fn set_style(
        &mut self,
        style: Option<StyleChoice>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(project) = self.view.as_ref().map(|view| &view.project) else {
            return;
        };
        if project.style == style {
            return;
        }
        let id = project.id;
        match self.bardo.read(cx).set_project_style(id, style) {
            Ok(_) => self.error = None,
            Err(error) => self.error = Some(error.message()),
        }
        // A question still open on the Scenes stage was about the scenes
        // and the cost of the style before: it is asked again.
        self.confirm_replan = false;
        self.scenes_ask = None;
        self.clips_paid_ask = None;
        self.load(window, cx);
        self.fill_format(window, cx);
        cx.notify();
    }

    /// The length choices: the format's (named with its length), then 30
    /// seconds, 1 minute and 3 minutes; selects the project's own.
    fn fill_length(
        &mut self,
        format: VideoFormat,
        length: Option<VideoLength>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let bardo = self.bardo.read(cx);
        let format_title = SharedString::from(bardo.text_with(
            Text::ProjectLengthFormat,
            &[("length", &bardo.text(Text::VideoFormatLength(format)))],
        ));
        let choices = SearchableVec::new(
            std::iter::once(Choice {
                value: None,
                title: format_title,
            })
            .chain(VideoLength::ALL.map(|length| Choice {
                value: Some(length),
                title: tr(bardo, Text::VideoLengthName(length)),
            }))
            .collect::<Vec<_>>(),
        );
        self.length_select.update(cx, |select, cx| {
            select.set_items(choices, window, cx);
            select.set_selected_value(&length, window, cx);
        });
    }

    /// Saves the project's length and re-reads the estimate it changes.
    fn set_length(
        &mut self,
        length: Option<VideoLength>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(project) = self.view.as_ref().map(|view| &view.project) else {
            return;
        };
        if project.length == length {
            return;
        }
        let id = project.id;
        match self.bardo.read(cx).set_project_length(id, length) {
            Ok(_) => self.error = None,
            Err(error) => self.error = Some(error.message()),
        }
        self.load(window, cx);
        self.fill_format(window, cx);
        cx.notify();
    }

    /// Saves the project's format and re-reads what depends on it.
    fn set_format(
        &mut self,
        format: Option<VideoFormat>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(project) = self.view.as_ref().map(|view| &view.project) else {
            return;
        };
        if project.format == format {
            return;
        }
        let id = project.id;
        match self.bardo.read(cx).set_project_format(id, format) {
            Ok(_) => self.error = None,
            Err(error) => self.error = Some(error.message()),
        }
        self.load(window, cx);
        self.fill_format(window, cx);
        // The sample is in the video's shape.
        self.graphics
            .update(cx, |form, cx| form.refresh_video(window, cx));
        cx.notify();
    }

    /// Reads the project's mode and estimates, and refills the mode menu
    /// with them.
    fn load_production(&mut self, id: VideoProjectId, window: &mut Window, cx: &mut Context<Self>) {
        let production = self.bardo.read(cx).production(id).ok();
        let loose = self.open_project_is(|project| project.channel.is_none());
        let bardo = self.bardo.read(cx);
        let amount = |view: &ProductionView, mode: ProductionMode| {
            bardo.money(view.total(mode).unwrap_or_default())
        };
        let option = |view: &ProductionView, value: Option<ProductionMode>, name: String| {
            let mode = value.unwrap_or(view.channel_mode);
            let mut title = bardo.text_with(
                Text::ProjectModeOption,
                &[("mode", &name), ("amount", &amount(view, mode))],
            );
            if let Some(lacks) = mode_lacks(bardo, view, mode) {
                title.push_str(" · ");
                title.push_str(&lacks);
            }
            ModeOption {
                value,
                name: SharedString::from(name),
                title: SharedString::from(title),
            }
        };
        let choices = production.as_ref().map(|view| {
            let channel = followed(
                bardo,
                loose,
                Text::ProjectModeChannel,
                "mode",
                &bardo.text(Text::ProductionModeName(view.channel_mode)),
            );
            SearchableVec::new(
                std::iter::once(option(view, None, channel.to_string()))
                    .chain(ProductionMode::ALL.map(|mode| {
                        let name = bardo.text(Text::ProductionModeName(mode)).into_owned();
                        option(view, Some(mode), name)
                    }))
                    .collect::<Vec<_>>(),
            )
        });
        let placeholder = tr(bardo, Text::SpendCapPlaceholder);
        if let (Some(choices), Some(view)) = (choices, production.as_ref()) {
            let own = view.own;
            self.mode_select.update(cx, |select, cx| {
                select.set_items(choices, window, cx);
                select.set_selected_value(&own, window, cx);
            });
        }
        self.spend_cap_input.update(cx, |input, cx| {
            input.set_placeholder(placeholder, window, cx)
        });
        let cap_moved = self.production.as_ref().map(|view| view.cap)
            != production.as_ref().map(|view| view.cap);
        self.production = production;
        if cap_moved {
            self.fill_spend_cap(window, cx);
        }
    }

    /// Puts the saved cap in its field, as the interface's language writes
    /// it (#782); empty without one.
    fn fill_spend_cap(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        let saved = self
            .production
            .as_ref()
            .and_then(|view| view.cap)
            .map(|cap| bardo.amount_typed(cap))
            .unwrap_or_default();
        self.spend_cap_input
            .update(cx, |input, cx| input.set_value(saved, window, cx));
    }

    /// Saves the project's mode and re-reads what depends on it.
    fn set_mode(
        &mut self,
        mode: Option<ProductionMode>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(production) = self.production.as_ref() else {
            return;
        };
        if production.own == mode {
            return;
        }
        let Some(id) = self.project else {
            return;
        };
        match self.bardo.read(cx).set_project_production(id, mode) {
            Ok(_) => self.error = None,
            Err(error) => self.error = Some(error.message()),
        }
        self.load(window, cx);
        cx.notify();
    }

    /// Saves the cap the user typed; nothing typed takes it away.
    fn save_spend_cap(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.project else {
            return;
        };
        let typed = self.spend_cap_input.read(cx).value().to_string();
        // The default left as the field showed it, or typed again with the
        // other decimal separator, stays the default, also
        // when the video's format (and so its default) changed since the
        // field was filled.
        let default_untouched = self.production.as_ref().is_some_and(|view| {
            view.cap_choice == SpendCap::Default
                && view.cap.is_some()
                && view.cap == Money::parse(&typed).ok()
        });
        let bardo = self.bardo.read(cx);
        let saved = if default_untouched {
            bardo.use_default_spend_cap(id)
        } else {
            bardo.set_spend_cap(id, &typed)
        };
        self.spend_cap_note = Some(match saved {
            Ok(_) => (Tone::Success, Text::SpendCapSaved),
            Err(error) => (Tone::Danger, error.message()),
        });
        self.load(window, cx);
        cx.notify();
    }

    /// Puts the video on the default cap of its format (`true`), or keeps
    /// a video from before default caps without one.
    fn answer_default_cap(&mut self, accept: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.project else {
            return;
        };
        let bardo = self.bardo.read(cx);
        let saved = if accept {
            bardo.use_default_spend_cap(id)
        } else {
            bardo.decline_default_spend_cap(id)
        };
        self.spend_cap_note = Some(match saved {
            Ok(_) if accept => (Tone::Success, Text::SpendCapSaved),
            Ok(_) => (Tone::Success, Text::SpendCapKept),
            Err(error) => (Tone::Danger, error.message()),
        });
        self.load(window, cx);
        cx.notify();
    }

    /// Moves a video from before (#862) to the model new videos animate
    /// their hook with.
    fn use_new_hook(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.project else {
            return;
        };
        self.error = self
            .bardo
            .read(cx)
            .use_new_hook(id)
            .err()
            .map(|error| error.message());
        self.load(window, cx);
        cx.notify();
    }

    /// Saves the project's narrator and re-reads what depends on it.
    fn set_narrator(
        &mut self,
        persona: Option<PersonaId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(project) = self.view.as_ref().map(|view| &view.project) else {
            return;
        };
        if project.persona == persona {
            return;
        }
        let id = project.id;
        match self.bardo.read(cx).set_project_persona(id, persona) {
            Ok(_) => {
                self.error = None;
                self.narration_error = None;
            }
            Err(error) => self.error = error.form_message(),
        }
        self.load(window, cx);
        self.fill_narrator(window, cx);
        cx.notify();
    }

    /// A run ahead took a step or ended: the open video may be its.
    pub fn runs_moved(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.load(window, cx);
        cx.notify();
    }

    fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let video = self.project;
        self.stage_player.read_again();
        self.run_ahead.update(cx, |panel, cx| panel.show(video, cx));
        self.enter_texts(video, cx);
        let Some(id) = self.project else {
            self.view = None;
            self.production = None;
            self.summary = None;
            self.models = None;
            self.narration = None;
            self.player = None;
            self.scenes = None;
            self.music = None;
            self.tracks = None;
            self.track_player = None;
            self.render_review = None;
            self.render_summary = None;
            self.export_view = None;
            self.export_summary = None;
            self.thumbnail = None;
            self.chapters = None;
            self.versions = None;
            self.brief = None;
            self.highlight = None;
            self.end_card = None;
            self.who_appears
                .update(cx, |panel, cx| panel.show(None, window, cx));
            self.dossier
                .update(cx, |panel, cx| panel.show(None, window, cx));
            self.dossier_started = false;
            self.real_people = Default::default();
            return;
        };
        self.load_brief(id, window, cx);
        self.load_highlight(id, window, cx);
        self.dossier_started = self
            .dossier
            .update(cx, |panel, cx| panel.show(Some(id), window, cx));
        self.fill_dossier(window, cx);
        self.real_people = self.bardo.read(cx).real_people(id).unwrap_or_default();
        self.load_narration(id, cx);
        self.load_versions(id, cx);
        self.load_scenes(id, cx);
        self.who_appears
            .update(cx, |panel, cx| panel.show(Some(id), window, cx));
        self.fill_who_appears(window, cx);
        self.load_end_card(id, window, cx);
        self.load_music(id, window, cx);
        self.load_render(id, cx);
        self.fill_render_settings(false, window, cx);
        self.load_export(id, window, cx);
        self.load_youtube(id, window, cx);
        self.load_production(id, window, cx);
        self.load_models(id, cx);
        self.summary = self.bardo.read(cx).video_summary(id).ok();
        if self.highlight.is_some() {
            // The settings of a video made from a script do not apply.
            self.summary = None;
            self.production = None;
        }
        match self.bardo.read(cx).script(id) {
            Ok(view) => {
                let stored = view
                    .script
                    .as_ref()
                    .map(|script| script.text().as_str().to_owned());
                self.take_stored_script(stored, window, cx);
                self.view = Some(view);
                self.settle_script_note(window, cx);
            }
            Err(error) => {
                tracing::warn!("could not read the video: {error:?}");
                self.view = None;
                self.error = Some(error.message());
            }
        }
        self.reopen_editors(window, cx);
    }

    fn load_narration(&mut self, id: VideoProjectId, cx: &mut Context<Self>) {
        // What fails to read is said by the parts it belongs to.
        self.offers_music = self.bardo.read(cx).offers_music(id).unwrap_or(false);
        match self.bardo.read(cx).narration(id) {
            Ok(view) => {
                // A new narration replaced the one loaded for playback.
                let current = view.narration.as_ref().map(|n| n.id);
                if self
                    .player
                    .as_ref()
                    .is_some_and(|player| Some(player.narration().id) != current)
                {
                    self.player = None;
                }
                self.leave_take_prompt(&view, cx);
                self.narration = Some(view);
                self.want_take_frames(cx);
            }
            Err(error) => {
                self.narration = None;
                self.player = None;
                self.narration_error = Some(error.message());
            }
        }
    }

    /// The queue as the screen last read it.
    #[cfg(test)]
    pub(crate) fn revision_for_tests(&self) -> u64 {
        self.revision
    }

    /// A job was cancelled or run again just now: what shows of it says so
    /// at once.
    pub(crate) fn read_jobs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.poll(window, cx);
    }

    fn poll(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.unsaved.is_due() {
            let said = self.error;
            self.keep_unsaved(cx);
            if self.error != said {
                cx.notify();
            }
        }
        let revision = self.bardo.read(cx).jobs_revision();
        // The last request of a stopped making ends with no word of it.
        if revision != self.revision || self.reload_soon || self.highlight_stopping() {
            self.reload_soon = false;
            self.revision = revision;
            self.load(window, cx);
            cx.notify();
        } else {
            let playing = self.player.as_ref().is_some_and(|p| p.is_playing())
                || self.track_player.as_ref().is_some_and(|p| p.is_playing());
            if playing || playing != self.was_playing {
                cx.notify();
            }
            self.was_playing = playing;
        }
    }

    fn narration_running(&self) -> bool {
        self.narration
            .as_ref()
            .and_then(|view| view.job.as_ref())
            .is_some_and(|job| job.state().is_active())
    }

    fn generate_narration(
        &mut self,
        pictures: PicturesConsent,
        consent: BudgetConsent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.narration_ask = None;
        let Some(id) = self.project else {
            return;
        };
        if let Some(player) = self.player.as_mut() {
            player.pause();
        }
        let started = self
            .bardo
            .read(cx)
            .generate_narration(id, pictures, consent);
        self.narration_error = match started {
            Ok(_) => None,
            Err(NarrationError::WouldOutdatePictures(stake)) => {
                self.narration_ask = Some(NarrationAsk::Pictures(stake));
                None
            }
            Err(NarrationError::OverBudget(estimate)) => {
                self.narration_ask = Some(NarrationAsk::Budget(pictures, estimate));
                None
            }
            Err(error) => {
                self.led_to.refusal.set(true);
                Some(error.message())
            }
        };
        self.load(window, cx);
        cx.notify();
    }

    /// Why an import did nothing, in view: it is said at the top of the page,
    /// and the button is under the narration.
    fn refuse_narration(&mut self, why: Text) {
        self.led_to.refusal.set(true);
        self.narration_error = Some(why);
    }

    /// Asks for a recording of the script, then reads it in the
    /// background to show its length and cost before importing.
    fn choose_recording(&mut self, cx: &mut Context<Self>) {
        self.narration_error = None;
        self.import_ask = None;
        let Some(project) = self.project else {
            return;
        };
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr(self.bardo.read(cx), Text::ImportNarrationDialog)),
        });
        self.choosing_recording = Some(cx.spawn(async move |this, cx| {
            let (path, failed) = match chosen.await {
                Ok(Ok(Some(paths))) => (paths.into_iter().next(), false),
                Ok(Err(_)) => (None, true),
                Ok(Ok(None)) | Err(_) => (None, false),
            };
            let Some(path) = path else {
                let _ = this.update(cx, |this, cx| {
                    this.choosing_recording = None;
                    if failed {
                        this.refuse_narration(Text::FileDialogFailed);
                    }
                    cx.notify();
                });
                return;
            };
            let _ = this.update(cx, |this, cx| {
                this.reading_recording = true;
                cx.notify();
            });
            let read = cx
                .background_executor()
                .spawn(async move { Recording::open(&path) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.choosing_recording = None;
                this.reading_recording = false;
                match read.and_then(|recording| {
                    let estimate = this.bardo.read(cx).import_estimate(project, &recording)?;
                    Ok((recording, estimate))
                }) {
                    Ok(chosen) => this.recording = Some(chosen),
                    Err(error) => this.refuse_narration(error.message()),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Starts importing the chosen recording.
    fn import_recording(
        &mut self,
        pictures: PicturesConsent,
        consent: BudgetConsent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.import_ask = None;
        let (Some(id), Some((recording, _))) = (self.project, self.recording.as_ref()) else {
            return;
        };
        if let Some(player) = self.player.as_mut() {
            player.pause();
        }
        let started = self
            .bardo
            .read(cx)
            .import_narration(id, recording, pictures, consent);
        match started {
            Ok(_) => {
                self.recording = None;
                self.narration_error = None;
            }
            Err(NarrationError::WouldOutdatePictures(stake)) => {
                self.import_ask = Some(NarrationAsk::Pictures(stake));
            }
            Err(NarrationError::OverBudget(estimate)) => {
                self.import_ask = Some(NarrationAsk::Budget(pictures, estimate));
            }
            Err(error) => self.refuse_narration(error.message()),
        }
        self.load(window, cx);
        cx.notify();
    }

    fn cancel_recording(&mut self, cx: &mut Context<Self>) {
        self.recording = None;
        self.import_ask = None;
        cx.notify();
    }

    /// The player, loading the narration on first use.
    fn player(&mut self, cx: &mut Context<Self>) -> Option<&mut NarrationPlayer> {
        if self.player.is_none() {
            let id = self.project?;
            match self.bardo.read(cx).play_narration(id) {
                Ok(player) => self.player = Some(player),
                Err(error) => self.refuse_narration(error.message()),
            }
        }
        self.player.as_mut()
    }

    fn toggle_playback(&mut self, cx: &mut Context<Self>) {
        self.narration_check.playing = None;
        let result = self.player(cx).map(|player| player.toggle());
        self.after_playback(result, cx);
    }

    /// Goes to `at` in the narration, playing or not as it was.
    fn go_to(&mut self, at: Duration, cx: &mut Context<Self>) {
        self.narration_check.playing = None;
        self.narration_check.picked = None;
        let result = self.player(cx).map(|player| player.seek(at));
        self.show_word(cx);
        self.after_playback(result, cx);
    }

    /// Brings the word being spoken into view, wherever the words were
    /// scrolled to: the narration was moved from elsewhere.
    fn show_word(&mut self, cx: &mut Context<Self>) {
        self.word_shown.set(None);
        cx.notify();
    }

    /// Keeps the word being spoken in view: the words scroll with it while
    /// the user leaves them where they follow, and after the narration was
    /// moved ([`Self::show_word`]). `at` is the word's place among the
    /// elements of the words.
    fn follow_word(&self, at: Option<usize>) {
        let Some(at) = at else {
            return self.word_shown.set(None);
        };
        let before = self.word_shown.replace(Some(at));
        if before == Some(at) {
            return;
        }
        let scroll = &self.words_scroll;
        let followed = before.is_none_or(|before| {
            let view = scroll.bounds();
            scroll.bounds_for_item(before).is_some_and(|word| {
                let top = word.top() + scroll.offset().y;
                top < view.bottom() && top + word.size.height > view.top()
            })
        });
        if !followed {
            return;
        }
        let (view, now) = (scroll.bounds(), scroll.offset().y);
        let Some(word) = scroll.bounds_for_item(at) else {
            return scroll.scroll_to_item(at);
        };
        // With the line after it in sight as well, the words stay. Else its
        // line goes near the top, and what comes next can be read.
        let line = word.size.height;
        let top = word.top() + now;
        if top < view.top() || top + line * 2. > view.bottom() {
            let to = view.top() + view.size.height / 3. - word.top();
            let to = to.clamp(-scroll.max_offset().y, px(0.));
            scroll.set_offset(point(px(0.), to));
        }
    }

    /// Gets the narration's wave, once per narration.
    fn want_wave(&mut self, cx: &mut Context<Self>) {
        let narration = self.narration.as_ref();
        let Some(id) = narration.and_then(|view| Some(view.narration.as_ref()?.id)) else {
            return;
        };
        if self.wave.as_ref().is_some_and(|(of, _)| *of == id) {
            return;
        }
        self.wave = Some((id, None));
        let Some(maker) = self
            .project
            .and_then(|video| self.bardo.read(cx).narration_wave(video).ok().flatten())
        else {
            return;
        };
        self.wave_making = Some(cx.spawn(async move |this, cx| {
            let made = cx.background_executor().spawn(async { maker.run() }).await;
            let _ = this.update(cx, |this, cx| match made {
                Ok(wave) => {
                    if let Some((of, kept)) = this.wave.as_mut()
                        && *of == id
                    {
                        *kept = Some(Rc::new(wave));
                        cx.notify();
                    }
                }
                // The line goes on working in its place.
                Err(error) => tracing::warn!("a narration's wave was not made: {error}"),
            });
        }));
    }

    /// Says how what the player was asked for went.
    fn after_playback(
        &mut self,
        result: Option<Result<(), NarrationError>>,
        cx: &mut Context<Self>,
    ) {
        if let Some(Err(error)) = result {
            self.narration_error = Some(error.message());
        } else if result.is_some() {
            self.narration_error = None;
        }
        cx.notify();
    }

    /// Plays from word `index`.
    fn play_from(&mut self, index: usize, cx: &mut Context<Self>) {
        self.narration_check.playing = None;
        self.narration_check.picked = None;
        let result = self.player(cx).map(|player| {
            player.seek_to_word(index)?;
            if !player.is_playing() {
                player.toggle()?;
            }
            Ok(())
        });
        self.after_playback(result, cx);
    }

    fn running(&self) -> bool {
        self.view
            .as_ref()
            .and_then(|view| view.job.as_ref())
            .is_some_and(|job| job.state().is_active())
    }

    /// Whether the stage's job wrote a script that is here, the current
    /// one or (`pending`) the new one waiting for review. What such a job
    /// still does, or failed at, is the claims check.
    fn job_wrote(&self, pending: bool) -> bool {
        let Some(view) = self.view.as_ref() else {
            return false;
        };
        let (Some(job), Some(script)) = (view.job.as_ref(), view.script.as_ref()) else {
            return false;
        };
        let generation = if pending {
            script.pending().map(|pending| pending.generation())
        } else {
            script.generation()
        };
        generation.is_some_and(|generation| generation.job == Some(job.id()))
    }

    /// Why a button of the page did nothing, brought into view: it is said
    /// above, and the button may be a screen below.
    fn refused_in_view(&self, error: Text, cx: &App) -> gpui_kit::Div {
        div()
            .relative()
            .child(kit::said(Tone::Danger, error, self.bardo.read(cx), cx))
            .child(kit::reveal_once(
                self.led_to.refusal.clone(),
                Some(&self.page_scroll),
            ))
    }

    fn generate(&mut self, consent: BudgetConsent, window: &mut Window, cx: &mut Context<Self>) {
        self.script_ask = None;
        let Some(id) = self.project else {
            return;
        };
        let note = self.typed_script_note(cx);
        if !note.is_empty() && self.script_unsaved(cx) {
            // The line under the field says to save first.
            cx.notify();
            return;
        }
        self.error = match self.bardo.read(cx).rewrite_script(id, &note, consent) {
            Ok(job) => {
                self.note_sent = (!note.is_empty()).then_some((job, note));
                self.unsaved.touched();
                None
            }
            Err(ScriptError::OverBudget(estimate)) => {
                self.ask_script_cost(estimate);
                None
            }
            Err(error) => {
                self.led_to.refusal.set(true);
                Some(error.message())
            }
        };
        self.notice = None;
        self.load(window, cx);
        cx.notify();
    }

    /// Asks about the cost of writing the script, where it is seen.
    fn ask_script_cost(&mut self, estimate: SpendEstimate) {
        self.script_ask = Some(estimate);
        self.page.to_ask.set(true);
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.project else {
            return;
        };
        let text = self.typed_script(cx);
        match self.bardo.read(cx).save_script_text(id, &text) {
            Ok(script) => {
                self.field_error = None;
                self.error = None;
                self.notice = Some(Text::ScriptSaved);
                // The editor already shows the saved text: only what was
                // typed on one line may take several (#903).
                self.loaded = Some(script.text().as_str().to_owned());
                self.edits_start_here();
                self.page.forget_discarded();
                self.line_script_again(window, cx);
            }
            Err(error) => {
                self.field_error = error.field_error();
                self.error = self.field_error.is_none().then(|| error.message());
                self.notice = None;
            }
        }
        self.load(window, cx);
        self.keep_unsaved(cx);
        cx.notify();
    }

    fn revert(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.drop_script_edits(cx);
        self.field_error = None;
        self.notice = None;
        self.load(window, cx);
        self.keep_unsaved(cx);
        // The button is gone with the edits: the keyboard goes to the text,
        // where undo brings them back.
        self.editor.update(cx, |sheet, cx| sheet.focus(window, cx));
        cx.notify();
    }

    fn review(&mut self, accept: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.project else {
            return;
        };
        let bardo = self.bardo.read(cx);
        let result = if accept {
            bardo.accept_script(id)
        } else {
            bardo.reject_script(id)
        };
        self.error = result.err().map(|error| error.message());
        self.notice = None;
        self.prompt_shown = None;
        // It was about the cost of changing the script as it was.
        self.script_ask = None;
        self.load(window, cx);
        cx.notify();
    }

    /// Shows the archived videos, or the others, and opens the first.
    fn toggle_archived(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_archived = !self.show_archived;
        self.project = None;
        self.load_projects(cx);
        let first = self.projects.first().map(|project| project.id);
        self.select_project(first, window, cx);
        self.load_list(cx);
    }

    /// Opens the archive or delete dialog of the open video.
    fn start_removal(&mut self, mode: RemovalMode, window: &mut Window, cx: &mut Context<Self>) {
        let Some(project) = self.view.as_ref().map(|view| &view.project) else {
            return;
        };
        let (id, name) = (project.id, project.title.clone());
        // Its files go to the bin: nothing may be reading them.
        self.stage_player.stop();
        let bardo = self.bardo.clone();
        let panel =
            cx.new(|cx| RemovalPanel::new(bardo, Removable::Video(id), mode, name, window, cx));
        let subscription = cx.subscribe_in(
            &panel,
            window,
            |this, _, event: &RemovalEvent, window, cx| {
                this.removal = None;
                this.removal_back.set(true);
                if let RemovalEvent::Done(_) = event {
                    // Gone from this list: the next one opens.
                    this.load_projects(cx);
                    let next = this
                        .project
                        .filter(|id| this.projects.iter().any(|p| p.id == *id));
                    let next = next.or_else(|| this.projects.first().map(|project| project.id));
                    this.select_project(next, window, cx);
                }
                cx.notify();
            },
        );
        self.removal = Some((panel, subscription));
        // The page may be scrolled: what it does is read before its buttons.
        kit::show_answer();
        cx.notify();
    }

    fn unarchive(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.project else {
            return;
        };
        let unarchived = self.bardo.update(cx, |bardo, cx| {
            let unarchived = bardo.unarchive_video(id);
            cx.notify();
            unarchived
        });
        match unarchived {
            Ok(()) => {
                // It is among the others now: the list goes back to them,
                // and the video stays open (#880).
                self.show_archived = false;
                self.load_projects(cx);
                self.select_project(Some(id), window, cx);
                self.load_list(cx);
            }
            Err(error) => {
                self.error = Some(error.message());
                cx.notify();
            }
        }
    }

    /// *Show archived*, a filter of the list, as a row of the *more* menu.
    fn archived_item(&self, cx: &mut Context<Self>) -> MoreItem {
        let screen = cx.entity().downgrade();
        let bardo = self.bardo.read(cx);
        MoreItem::new(
            tr(bardo, Text::VideosShowArchived),
            IconName::Inbox,
            move |window, cx| {
                let _ = screen.update(cx, |this, cx| this.toggle_archived(window, cx));
            },
        )
        .checked(self.show_archived)
    }

    /// What Videos says with none to list (#869): where a video starts,
    /// or the way back from the archived ones.
    fn no_videos(&self, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let icon = icons::destination(Destination::Videos);
        let empty = if self.show_archived {
            EmptyState::new(Lucide::Archive, tr(bardo, Text::VideosArchivedEmpty))
                .why(tr(bardo, Text::VideosArchivedEmptyWhy))
                .action(Action::on(
                    "videos-archived-back",
                    tr(bardo, Text::VideosArchivedBack),
                    kit::Lead::NextStep,
                    cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.toggle_archived(window, cx);
                    }),
                ))
        } else if self.loose {
            let empty = EmptyState::new(icon, tr(bardo, Text::LooseEmpty))
                .why(tr(bardo, Text::LooseEmptyWhy));
            // The form it opens is on screen already.
            if self.loose_form.is_some() {
                empty
            } else {
                empty.action(Action::on(
                    "loose-new-first",
                    tr(bardo, Text::LooseNew),
                    kit::Lead::NextStep,
                    cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.start_loose_form(window, cx);
                    }),
                ))
            }
        } else {
            EmptyState::new(icon, tr(bardo, Text::ProjectsEmptyTitle))
                .why(tr(bardo, Text::ProjectsEmpty))
                .action(empties::open(
                    bardo,
                    Text::OverviewOpenIdeas,
                    GuidePlace::Screen(Destination::Themes),
                ))
        };
        empties::page(empty, cx)
    }

    /// *New loose video*, with no project open (#341).
    fn new_loose_action(&self, cx: &mut Context<Self>) -> Option<Action> {
        self.loose.then(|| {
            Action::on(
                "loose-new",
                tr(self.bardo.read(cx), Text::LooseNew),
                kit::Rank::Secondary,
                cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.start_loose_form(window, cx);
                }),
            )
            .icon(IconName::Plus)
            .anchor(TourAnchor::Control(Control::LooseNew))
        })
    }

    /// *New ad…*, beside *New loose video* with no project open
    /// (ADR-0064).
    fn new_ad_action(&self, cx: &mut Context<Self>) -> Option<Action> {
        self.loose.then(|| {
            Action::on(
                "loose-new-ad",
                tr(self.bardo.read(cx), Text::LooseNewAd),
                kit::Rank::Secondary,
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.start_new_ad(cx);
                }),
            )
            .icon(IconName::Plus)
            .anchor(TourAnchor::Control(Control::LooseNewAd))
        })
    }

    /// The loose videos' two actions, with no project open, in the
    /// header over their list: *New loose video* and *New ad…*. In a
    /// narrow window *New ad…* is the first row of the ⋯ menu, so the
    /// title keeps its room and *New loose video* stays the one labelled
    /// button (#698).
    pub(super) fn loose_actions(&self, header: &mut Header, cx: &mut Context<Self>) {
        let Some(new_loose) = self.new_loose_action(cx) else {
            return;
        };
        header.actions.push(new_loose);
        let Some(new_ad) = self.new_ad_action(cx) else {
            return;
        };
        if layout::window_class(cx) != bardo_app::WindowClass::Narrow {
            header.actions.push(new_ad);
            return;
        }
        let screen = cx.entity().downgrade();
        let item = MoreItem::new(new_ad.label.clone(), IconName::Plus, move |_, cx| {
            let _ = screen.update(cx, |this, cx| this.start_new_ad(cx));
        })
        .anchor(new_ad.anchor);
        match &mut header.more {
            Some(more) => more.items.insert(0, item),
            None => {
                header.more = Some(More {
                    back: Some(Rc::clone(&self.removal_back)),
                    id: "video-more".into(),
                    name: tr(self.bardo.read(cx), Text::VideoMoreActions),
                    items: vec![item],
                })
            }
        }
    }

    /// The header: the way to the list, the project and its switcher, and
    /// the video's settings as its facts (#366, #399).
    fn header(&self, cx: &mut Context<Self>) -> Header {
        let screen = cx.entity().downgrade();
        let facts = self.summary_facts(cx);
        let archived_item = self.archived_item(cx);
        let open_settings: OnClick =
            Rc::new(cx.listener(|this, _: &ClickEvent, window, cx| this.open_settings(window, cx)));
        let back = self.list_link(cx);
        let bardo = self.bardo.read(cx);
        let more_name = tr(bardo, Text::VideoMoreActions);
        let Some(project) = self.view.as_ref().map(|view| &view.project) else {
            let mut header = Header::new(tr(bardo, Text::DestinationName(Destination::Videos)));
            header.more = Some(More {
                back: Some(Rc::clone(&self.removal_back)),
                id: "video-more".into(),
                name: more_name,
                items: vec![archived_item],
            });
            if self.loose {
                // No project is open: the loose videos (#341).
                header.title = tr(bardo, Text::LooseTitle).into_any_element();
                header.help.explain(tr(bardo, Text::LooseHint), None);
                self.loose_actions(&mut header, cx);
                return header;
            }
            // Its channel has no video to show: the list has the others'.
            header.back = Some(back);
            header.facts.extend(
                self.channel_name()
                    .map(|name| Fact::new(name).tip(tr(bardo, Text::ProjectChannel))),
            );
            return header;
        };
        let current = project.id;
        let concept = self.concepts.contains(&current);
        let archived = self.archived.contains(&current);
        let projects: Vec<(VideoProjectId, SharedString)> = self
            .projects
            .iter()
            .map(|project| {
                // An ad and a highlight say so in the list, and a concept too.
                let mut title = if project.is_ad() {
                    format!("{} · {}", project.title, bardo.text(Text::ProjectAd))
                } else if project.is_highlight() {
                    format!(
                        "{} · {}",
                        project.title,
                        bardo.text(Text::OverviewHighlight)
                    )
                } else {
                    project.title.clone()
                };
                if self.concepts.contains(&project.id) {
                    title = format!("{title} · {}", bardo.text(Text::ConceptBadge));
                }
                (project.id, SharedString::from(title))
            })
            .collect();
        // Under the channel's videos, the way to each other channel's.
        let others: Vec<(ChannelId, SharedString)> = self
            .channels
            .iter()
            .filter(|channel| !self.loose && self.channel != Some(channel.id))
            .map(|channel| {
                let name = channel.details.name();
                let row = bardo.text_with(Text::ProjectSwitchChannel, &[("channel", name)]);
                (channel.id, SharedString::from(row))
            })
            .collect();
        let switcher = kit::icon_button(
            "project-switcher",
            IconName::ChevronsUpDown,
            tr(bardo, Text::ProjectSwitch),
            kit::Rank::Quiet,
        )
        .opening(move |menu, _, _| {
            let menu = projects
                .iter()
                .fold(menu.scrollable(true), |menu, (id, title)| {
                    let id = *id;
                    let screen = screen.clone();
                    menu.item(
                        kit::menu_item(title.clone())
                            .checked(id == current)
                            .on_click(move |_, window, cx| {
                                let _ = screen.update(cx, |this, cx| {
                                    if this.project != Some(id) {
                                        this.bardo.read(cx).video_opened(id);
                                        this.select_project(Some(id), window, cx);
                                    }
                                });
                            }),
                    )
                });
            if others.is_empty() {
                return menu;
            }
            others.iter().fold(menu.separator(), |menu, (id, row)| {
                let id = *id;
                let screen = screen.clone();
                menu.item(kit::menu_item(row.clone()).on_click(move |_, window, cx| {
                    let _ = screen.update(cx, |this, cx| this.select_channel(id, window, cx));
                }))
            })
        });
        let mut header = Header::new(
            kit::anchor(
                TourAnchor::Control(Control::ProjectSwitcher),
                h_flex()
                    .gap_1()
                    .min_w_0()
                    .items_center()
                    .child(
                        div()
                            .relative()
                            .min_w_0()
                            .truncate()
                            .child(SharedString::from(project.title.clone()))
                            .child(kit::whole_when_cut(
                                "project-title-whole",
                                project.title.clone().into(),
                            )),
                    )
                    .when(archived, |row| {
                        row.child(div().flex_none().child(kit::chip(
                            Tone::Neutral,
                            tr(bardo, Text::ArchivedTag),
                            cx,
                        )))
                    })
                    .when(concept, |row| {
                        let hint = tr(bardo, Text::ConceptBadgeHint);
                        row.child(
                            div()
                                .id("project-concept-badge")
                                .flex_none()
                                .child(kit::chip(Tone::Info, tr(bardo, Text::ConceptBadge), cx))
                                .tooltip(crate::kit::tip(hint.clone())),
                        )
                    })
                    .child(switcher),
            )
            .min_w_0(),
        );
        header.back = Some(back);
        // The facts: its channel (a loose video has none, #341), for an ad
        // the product it is for, then the video's settings, then what it
        // is about, its age and what it has spent. The ones with no room
        // wait behind "+N".
        header.facts.extend(
            self.channel_name()
                .map(|name| Fact::new(name).tip(tr(bardo, Text::ProjectChannel))),
        );
        if let Some(brief) = self.brief.as_ref().filter(|_| project.is_ad()) {
            header.facts.push(Fact::new(bardo.text_with(
                Text::ProjectAdFor,
                &[("product", brief.product.brief.name())],
            )));
        }
        if project.is_highlight() {
            header
                .facts
                .push(Fact::new(tr(bardo, Text::OverviewHighlight)));
        }
        header.facts.extend(facts);
        header.facts.push(Fact::new(project.niche.label()));
        header.facts.push(
            Fact::new(bardo.time_ago(project.created_at)).tip(bardo.exact_time(project.created_at)),
        );
        if let Some(view) = self.view.as_ref().filter(|view| !view.spent.is_zero()) {
            header.facts.push(
                Fact::new(
                    bardo.text_with(Text::ProjectSpent, &[("amount", &bardo.money(view.spent))]),
                )
                .figure(),
            );
        }
        // A fact opens the settings, and so does Edit beside them.
        if self.summary.is_some() {
            header.on_facts = Some(open_settings.clone());
            let open = open_settings.clone();
            header.controls.push(
                kit::anchor(
                    TourAnchor::Control(Control::ProjectSettingsEdit),
                    kit::icon_button(
                        "video-settings-edit",
                        Lucide::Pencil,
                        tr(bardo, Text::ProjectSettingsEdit),
                        kit::Rank::Quiet,
                    )
                    .on_click(move |event, window, cx| open(event, window, cx)),
                )
                .into_any_element(),
            );
        }
        // Show archived, move, show folder, archive (or bring back) and
        // delete wait in the ⋯ menu (#366, #399).
        let folder = bardo.video_folder(project.id);
        let mut items = vec![archived_item];
        // What a run ahead left unseen stays at hand once its strip is
        // closed.
        let unseen = self.run_ahead.read(cx).unseen().items.len();
        if unseen > 0 {
            let list = self.run_ahead.clone();
            items.push(MoreItem::new(
                SharedString::from(
                    bardo.text_with(Text::UnseenCount, &[("n", &unseen.to_string())]),
                ),
                IconName::Eye,
                move |window, cx| {
                    list.update(cx, |panel, cx| panel.open_unseen(window, cx));
                },
            ));
        }
        if self.loose && !archived {
            let to_move = cx.entity().downgrade();
            items.push(MoreItem::new(
                tr(bardo, Text::LooseMove),
                IconName::ArrowRight,
                move |window, cx| {
                    let _ = to_move.update(cx, |this, cx| this.start_move(window, cx));
                },
            ));
        }
        items.push(MoreItem::new(
            tr(bardo, Text::ShowFolder),
            IconName::FolderOpen,
            move |_, cx| cx.open_with_system(&folder),
        ));
        let to_archive = cx.entity().downgrade();
        items.push(MoreItem::new(
            tr(
                bardo,
                if archived {
                    Text::Unarchive
                } else {
                    Text::ArchiveVideoAction
                },
            ),
            if archived {
                IconName::Undo
            } else {
                IconName::Inbox
            },
            move |window, cx| {
                let _ = to_archive.update(cx, |this, cx| {
                    if archived {
                        this.unarchive(window, cx);
                    } else {
                        this.start_removal(RemovalMode::Archive, window, cx);
                    }
                });
            },
        ));
        let to_delete = cx.entity().downgrade();
        items.push(
            MoreItem::new(
                tr(bardo, Text::DeleteAction),
                IconName::Delete,
                move |window, cx| {
                    let _ = to_delete.update(cx, |this, cx| {
                        this.start_removal(RemovalMode::Delete, window, cx);
                    });
                },
            )
            .separated(),
        );
        header.more = Some(More {
            back: Some(Rc::clone(&self.removal_back)),
            id: "video-more".into(),
            name: more_name,
            items,
        });
        if self.run_ahead.read(cx).offered() {
            let open = cx.entity().downgrade();
            header.actions.push(
                Action::on(
                    "run-ahead",
                    tr(bardo, Text::RunAheadOpen),
                    kit::Rank::Secondary,
                    move |_, window, cx| {
                        let _ = open.update(cx, |this, cx| {
                            this.run_ahead
                                .update(cx, |panel, cx| panel.open_form(window, cx));
                        });
                    },
                )
                .icon(Lucide::ChevronsRight)
                .disabled(self.run_ahead.read(cx).refused(cx))
                .anchor(TourAnchor::Control(Control::RunAhead)),
            );
        }
        // *New loose video* and *New ad…* are the list's: an open
        // video's header keeps its own (#698).
        header
    }

    /// The video over its cap (#248), said on every stage.
    fn cap_warning(&self, cx: &App) -> Option<Notice> {
        let bardo = self.bardo.read(cx);
        (self.production.as_ref())
            .filter(|production| production.over_cap())
            .map(|production| {
                let cap = bardo.limit(production.cap.unwrap_or_default());
                Notice::brief(
                    "over-cap",
                    Tone::Warning,
                    bardo.text_with(Text::SpendCapOver, &[("cap", &cap)]),
                )
            })
    }

    /// The month's budgets past 80% (#462), said on every stage.
    fn budgets_warning(&self, cx: &App) -> Option<Notice> {
        self.project
            .and_then(|_| crate::spend::budget_notice(self.bardo.read(cx), cx))
    }

    /// Opens the run form over `video`, the one on screen (#511).
    pub fn open_run_form(
        &mut self,
        video: VideoProjectId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.project == Some(video) {
            self.run_ahead
                .update(cx, |panel, cx| panel.open_form(window, cx));
        }
    }

    /// Goes where something the open video repeats is changed (#476).
    pub fn open_variety_place(
        &mut self,
        place: VarietyPlace,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match place {
            VarietyPlace::Stage(stage) => self.show_stage(stage, window, cx),
            VarietyPlace::VideoSettings => self.open_settings(window, cx),
            // The shell changes screens, once this one is done.
            VarietyPlace::Templates => cx.defer_in(window, |_, window, cx| {
                guide::go(GuidePlace::Screen(Destination::Templates), window, cx)
            }),
        }
    }

    /// The variety notice of a Publishing review (#476); `id` tells the
    /// export's from the upload's.
    fn variety_notice(
        &self,
        id: &'static str,
        notice: Option<&VarietyNotice>,
        cx: &Context<Self>,
    ) -> Option<Notice> {
        let screen = cx.entity().downgrade();
        Some(variety::notice(
            self.bardo.read(cx),
            notice?,
            variety::Shown {
                id: id.into(),
                video: None,
                here: Some(VarietyPlace::Stage(Stage::Publish)),
                go: Rc::new(move |place, window, cx| {
                    let _ = screen.update(cx, |this, cx| {
                        this.open_variety_place(place, window, cx);
                    });
                }),
            },
            cx,
        ))
    }

    /// Opens the open video's settings popup, with the keyboard in it so
    /// Esc closes it.
    pub(crate) fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.project else {
            return;
        };
        self.bardo
            .update(cx, |bardo, _| bardo.open_video_settings(id));
        self.spend_cap_note = None;
        // The language may have changed since the field was filled.
        self.fill_spend_cap(window, cx);
        // A key saved or a switch turned meanwhile changes what is offered.
        self.load_models(id, cx);
        // A choice left unsaved by an earlier visit is not kept.
        self.learned_style.update(cx, |panel, cx| {
            panel.show(None, window, cx);
            panel.show(Some(StyleTarget::Video(id)), window, cx);
        });
        self.graphics
            .update(cx, |form, cx| form.relabel(window, cx));
        self.show_graphics(window, cx);
        window.focus(&self.settings_focus, cx);
        cx.notify();
    }

    /// The video's settings, with the keyboard on who narrates it.
    fn choose_narrator(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_settings(window, cx);
        self.narrator_select
            .update(cx, |select, cx| select.focus(window, cx));
    }

    /// Shows the open video's graphics as they are saved now.
    fn show_graphics(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.project else {
            return;
        };
        let ad = self.view.as_ref().is_some_and(|view| view.project.is_ad());
        self.graphics
            .update(cx, |form, cx| form.show_video(id, ad, window, cx));
    }

    /// Closes the popup; a cap typed and not saved goes back to the saved
    /// one, as the summary shows it.
    fn close_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.bardo
            .update(cx, |bardo, _| bardo.close_video_settings());
        self.fill_spend_cap(window, cx);
        self.spend_cap_note = None;
        cx.notify();
    }

    /// The name of the channel the screen shows; `None` for the loose
    /// videos, which have none (#341).
    fn channel_name(&self) -> Option<SharedString> {
        let open = self.channel.filter(|_| !self.loose)?;
        let channel = self.channels.iter().find(|channel| channel.id == open)?;
        Some(SharedString::from(channel.details.name().to_owned()))
    }

    /// The video's settings as the header's facts (#366, #399): who
    /// narrates it, who appears in it, its format, its mode and what the
    /// whole video costs against its cap, then its length and look. Each names its setting on
    /// hover, and a click on any opens every setting in a popup.
    fn summary_facts(&self, cx: &App) -> Vec<Fact> {
        let Some(summary) = self.summary.as_ref() else {
            return Vec::new();
        };
        let bardo = self.bardo.read(cx);
        let narrator = summary.narrator.clone().map_or_else(
            || tr(bardo, Text::ProjectSummaryNoNarrator),
            SharedString::from,
        );
        let length = tr(
            bardo,
            match summary.length {
                Some(length) => Text::VideoLengthName(length),
                None => Text::VideoFormatLength(summary.format),
            },
        );
        let style: SharedString = match &summary.learned_style {
            Some(style) => crate::style_in_use::learned_look_name(bardo, Some(style)).into(),
            None => tr(bardo, Text::VisualStyleName(summary.style)),
        };
        // Who appears (#337), which opens the settings where it is chosen:
        // the first name and how many more, so it stays near the title.
        let who = self.who_appears.read(cx);
        let names = who.names();
        let shown: SharedString = match names.as_slice() {
            [] => tr(bardo, Text::WhoAppearsNobody),
            [one] => SharedString::from((*one).to_owned()),
            [first, rest @ ..] => format!("{first} +{}", rest.len()).into(),
        };
        let mut facts = vec![
            Fact::new(narrator)
                .tip(tr(bardo, Text::ProjectNarrator))
                .anchor(TourAnchor::Control(Control::ProjectNarrator)),
            Fact::new(shown)
                .tip(tr(bardo, Text::WhoAppearsTitle))
                .in_full((names.len() > 1).then(|| names.join(", ")))
                .warns(who.changed_after_plan())
                .anchor(TourAnchor::Control(Control::WhoAppears)),
            Fact::new(tr(bardo, Text::VideoFormatBrief(summary.format)))
                .tip(tr(bardo, Text::ProjectFormat))
                .anchor(TourAnchor::Control(Control::ProjectFormat)),
        ];
        if let Some(production) = self.production.as_ref() {
            let total = bardo.money(production.total(production.mode).unwrap_or_default());
            let text = match production.cap {
                Some(cap) => bardo.text_with(
                    Text::ProjectSummarySpend,
                    &[("total", &total), ("cap", &bardo.limit(cap))],
                ),
                None => bardo.text_with(Text::ProjectSummarySpendNoCap, &[("total", &total)]),
            };
            facts.push(
                Fact::new(text)
                    .tip(tr(bardo, Text::SpendCap))
                    .figure()
                    .warns(production.over_cap()),
            );
        }
        // The header puts its last facts away first: what the video costs
        // stays longer than its mode, whose names are the longest here, its
        // length and its look (#900).
        facts.push(
            Fact::new(tr(bardo, Text::ProductionModeName(summary.mode)))
                .tip(tr(bardo, Text::ProjectMode))
                .anchor(TourAnchor::Control(Control::ProjectMode)),
        );
        facts.push(Fact::new(length).tip(tr(bardo, Text::ProjectLength)));
        facts.push(Fact::new(style).tip(tr(bardo, Text::ProjectStyle)));
        facts.extend(self.models_fact(bardo));
        facts
    }

    /// The default cap offered to a video from before default caps (#248),
    /// and what answering said.
    fn cap_notices(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(production) = self.production.as_ref() else {
            return Vec::new();
        };
        let answer = |accept: bool| {
            cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.answer_default_cap(accept, window, cx)
            })
        };
        let (accept, decline) = (answer(true), answer(false));
        let bardo = self.bardo.read(cx);
        let default_cap = bardo.limit(production.default_cap);
        // Its text wraps where the screen is narrow (the Jobs panel open,
        // or a small window), and the answers follow it.
        let offer = production.cap_choice.is_offer_due().then(|| {
            kit::card(cx)
                .w_full()
                .px_3()
                .py(kit::scaled(6.))
                .child(
                    h_flex()
                        .w_full()
                        .flex_wrap()
                        .gap_x_3()
                        .gap_y_1()
                        .items_center()
                        .child(
                            div()
                                .flex_1()
                                .min_w(kit::scaled(240.))
                                .text_caption()
                                .child(SharedString::from(
                                    bardo.text_with(Text::SpendCapOffer, &[("cap", &default_cap)]),
                                )),
                        )
                        .child(
                            h_flex()
                                .flex_wrap()
                                .min_w_0()
                                .gap_2()
                                .child(
                                    kit::button(
                                        "accept-default-spend-cap",
                                        SharedString::from(bardo.text_with(
                                            Text::SpendCapOfferAccept,
                                            &[("cap", &default_cap)],
                                        )),
                                        kit::Rank::Secondary,
                                    )
                                    .on_click(accept),
                                )
                                .child(
                                    kit::button(
                                        "decline-default-spend-cap",
                                        tr(bardo, Text::SpendCapOfferDecline),
                                        kit::Rank::Quiet,
                                    )
                                    .on_click(decline),
                                ),
                        ),
                )
                .into_any_element()
        });
        // What answering the offer said shows here; the popup shows its
        // own saves.
        let note = self
            .spend_cap_note
            .filter(|_| !bardo.video_settings_open(self.project))
            .map(|(tone, text)| {
                kit::said(tone, text, bardo, cx)
                    .text_caption()
                    .into_any_element()
            });
        offer.into_iter().chain(note).collect()
    }

    /// The video's settings in a popup over the screen (#366): what the
    /// video is (narrator, format, length, look), then how it is made and
    /// what it may spend. Close and Esc close it.
    fn settings_popup(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.bardo.read(cx).video_settings_open(self.project)
            || self.view.is_none()
            // A highlight has no narrator, length or style to set.
            || self.summary.is_none()
        {
            return None;
        }
        let production = self.production_form(cx);
        let models = self.models_form(cx);
        let reviews = self.reviews_form(cx);
        let close = cx.listener(|this, _: &ClickEvent, window, cx| this.close_settings(window, cx));
        let bardo = self.bardo.read(cx);
        let t = look(cx).tokens;
        let muted = cx.theme().muted_foreground;
        // A change that failed says so here, not only behind the popup.
        let error = self
            .error
            .map(|error| kit::said(Tone::Danger, error, bardo, cx).text_caption());
        let setting = |label: Text, width: f32, control: AnyElement| {
            v_flex()
                .gap_1()
                .w(kit::scaled(width))
                .max_w_full()
                .child(
                    div()
                        .text_caption()
                        .text_color(muted)
                        .child(tr(bardo, label)),
                )
                .child(kit::with_label(tr(bardo, label), control))
        };
        // What explains the field that holds the focus, under the four
        // of them and as wide as they are together (#558): a hint under
        // its own field would be a column 260 px wide.
        let on = self.on_field;
        let hint = [
            (
                on.narrator,
                Text::ProjectNarratorHint,
                guide::refs::PROJECTS_NARRATOR,
            ),
            (
                on.format,
                Text::ProjectFormatHint,
                guide::refs::PROJECTS_FORMAT,
            ),
            (
                on.length,
                Text::ProjectLengthHint,
                guide::refs::PROJECTS_LENGTH,
            ),
            (
                on.style,
                Text::ProjectStyleHint,
                guide::refs::PROJECTS_STYLE,
            ),
        ]
        .into_iter()
        .find(|(focused, ..)| *focused)
        .map(|(_, text, section)| {
            guide::note(bardo, "video-setting-more", tr(bardo, text), section, cx)
        });
        let video = v_flex()
            .w_full()
            .gap_2()
            .child(group_caption(bardo, Text::ProjectSettingsVideo, cx))
            .children(self.channel_name().map(|name| {
                // What the header's channel leads to: which channel the
                // video follows. It is no choice (#900).
                setting(
                    Text::ProjectChannel,
                    532.,
                    v_flex()
                        .w_full()
                        .child(div().text_body().child(name))
                        .child(kit::field_note(tr(bardo, Text::ProjectChannelHint), cx))
                        .into_any_element(),
                )
            }))
            .child(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .gap_x_3()
                    .gap_y_3()
                    .items_start()
                    .child(setting(
                        Text::ProjectNarrator,
                        260.,
                        kit::select(&self.narrator_select)
                            .search_placeholder(tr(bardo, Text::PersonasTitle))
                            .into_any_element(),
                    ))
                    .child(setting(
                        Text::ProjectFormat,
                        260.,
                        kit::select(&self.format_select).into_any_element(),
                    ))
                    .child(setting(
                        Text::ProjectLength,
                        260.,
                        kit::select(&self.length_select).into_any_element(),
                    ))
                    .child(setting(
                        Text::ProjectStyle,
                        260.,
                        kit::select(&self.style_select)
                            .search_placeholder(tr(bardo, Text::ChannelStyle))
                            .into_any_element(),
                    )),
            )
            .children(hint);
        let heading = h_flex()
            .w_full()
            .flex_none()
            .gap_2()
            .items_center()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(kit::title(bardo.text(Text::ProjectSettingsTitle))),
            )
            .child(
                kit::icon_button(
                    "video-settings-close",
                    IconName::Close,
                    tr(bardo, Text::ProjectSettingsClose),
                    kit::Rank::Quiet,
                )
                .on_click(close),
            );
        let card = kit::overlay(cx)
            .w(kit::scaled(640.))
            .max_w_full()
            .max_h_full()
            .p_4()
            .gap_3()
            .border_color(t.accent_edge)
            .child(heading)
            .child(
                v_flex()
                    .id("video-settings-body")
                    .w_full()
                    .flex_shrink_1()
                    .min_h_0()
                    .scrolls_y()
                    .track_scroll(&self.settings_scroll)
                    .gap_4()
                    .children(error)
                    .child(video)
                    .child(self.who_appears.clone())
                    .children(models)
                    .children(reviews)
                    .child(self.learned_style.clone())
                    .child(self.graphics.clone())
                    .children(production),
            );
        // Over the screen, which takes no clicks while it is up.
        let layer = div()
            .id("video-settings")
            .absolute()
            .inset_0()
            .occlude()
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    this.close_settings(window, cx);
                    cx.stop_propagation();
                }
            }))
            .p_6()
            .flex()
            .items_center()
            .justify_center()
            .bg(t.app.opacity(0.8))
            .child(card);
        Some(kit::dialog(layer, &self.settings_focus))
    }

    /// The production mode, what the whole video costs in it, and the
    /// video's spend cap (#248), as a group of the settings popup, with
    /// what saving the cap said.
    fn production_form(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let production = self.production.as_ref()?;
        let save = cx.listener(|this, _: &ClickEvent, window, cx| this.save_spend_cap(window, cx));
        let use_default = cx
            .listener(|this, _: &ClickEvent, window, cx| this.answer_default_cap(true, window, cx));
        let use_new_hook =
            cx.listener(|this, _: &ClickEvent, window, cx| this.use_new_hook(window, cx));
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let default_cap = bardo.limit(production.default_cap);
        // Where the cap stands against the default: following it, set
        // apart from it (with the way back), or not yet offered it.
        let default = match production.cap_choice {
            SpendCap::Default => Some(
                kit::chip(Tone::Neutral, tr(bardo, Text::SpendCapDefault), cx).into_any_element(),
            ),
            SpendCap::Own(_) | SpendCap::Off => Some(
                kit::button(
                    "use-default-spend-cap",
                    SharedString::from(
                        bardo.text_with(Text::SpendCapUseDefault, &[("cap", &default_cap)]),
                    ),
                    kit::Rank::Quiet,
                )
                .on_click(use_default)
                .into_any_element(),
            ),
            SpendCap::NotOffered => None,
        };
        let total = production.total(production.mode).unwrap_or_default();
        let partial = production
            .estimate(production.mode)
            .is_some_and(|estimate| estimate.partial);
        let mut estimate = bardo.text_with(
            if partial {
                Text::ProjectEstimatePartial
            } else {
                Text::ProjectEstimate
            },
            &[
                ("total", &bardo.money(total)),
                ("spent", &bardo.money(production.spent)),
            ],
        );
        // The closed select names the mode alone.
        if let Some(lacks) = mode_lacks(bardo, production, production.mode) {
            estimate.push_str(" · ");
            estimate.push_str(&lacks);
        }
        // A video from before keeps the model its hook had, and says what
        // the new one would cost.
        let hook_move = production.hook_move_total().map(|total| {
            let total = bardo.money(total);
            v_flex()
                .w_full()
                .gap_2()
                .child(
                    div()
                        .text_caption()
                        .text_color(theme.muted_foreground)
                        .child(SharedString::from(
                            bardo.text_with(Text::HookModelBefore, &[("total", &total)]),
                        )),
                )
                .child(
                    h_flex().child(
                        kit::button(
                            "use-new-hook",
                            tr(bardo, Text::HookModelMove),
                            kit::Rank::Secondary,
                        )
                        .on_click(use_new_hook),
                    ),
                )
        });
        let over = production.over_cap().then(|| {
            kit::notice(
                Tone::Warning,
                SharedString::from(bardo.text_with(
                    Text::SpendCapOver,
                    &[("cap", &bardo.limit(production.cap.unwrap_or_default()))],
                )),
                cx,
            )
            .text_caption()
        });
        let note = self
            .spend_cap_note
            .map(|(tone, text)| kit::said(tone, text, bardo, cx).text_caption());
        let field = |label: Text, control: AnyElement| {
            v_flex()
                .w_full()
                .gap_1()
                .child(
                    div()
                        .text_caption()
                        .text_color(theme.muted_foreground)
                        .child(tr(bardo, label)),
                )
                .child(kit::with_label(tr(bardo, label), control))
        };
        let info = guide::info(
            bardo,
            "project-mode-info",
            SharedString::from(format!(
                "{} {} {}",
                bardo.text(mode_about(production)),
                bardo.text(Text::ProjectModeHint),
                bardo.text(Text::SpendCapHint)
            )),
            guide::refs::PROJECTS_MODE,
        );
        Some(
            v_flex()
                .w_full()
                .gap_2()
                .child(
                    h_flex()
                        .gap_1()
                        .items_center()
                        .child(group_caption(bardo, Text::ProjectSettingsProduction, cx))
                        .child(info),
                )
                // On a line of its own, as wide as the two columns of
                // *Video* above: the longest name is wider than one.
                .child(
                    field(
                        Text::ProjectMode,
                        kit::select(&self.mode_select)
                            .menu_width(kit::scaled_px(600.))
                            .into_any_element(),
                    )
                    .w(kit::scaled(532.))
                    .max_w_full(),
                )
                .child(
                    div()
                        .text_caption()
                        .text_color(theme.muted_foreground)
                        .child(estimate),
                )
                .children(self.over_mode_note(bardo, cx))
                .children(hook_move)
                .child(
                    field(
                        Text::SpendCap,
                        h_flex()
                            .gap_1()
                            .items_center()
                            .child(
                                div()
                                    .w(kit::scaled(90.))
                                    .child(kit::input(&self.spend_cap_input)),
                            )
                            .child(
                                kit::button(
                                    "save-spend-cap",
                                    tr(bardo, Text::SaveSpendCap),
                                    kit::Rank::Quiet,
                                )
                                .on_click(save),
                            )
                            .children(default)
                            .into_any_element(),
                    )
                    .pt_1(),
                )
                .children(over)
                .children(note)
                .into_any_element(),
        )
    }

    /// A running generation, or why the last one stopped.
    fn render_job(&self, cx: &App) -> Option<AnyElement> {
        let job = self.view.as_ref()?.job.as_ref()?;
        let bardo = self.bardo.read(cx);
        match job.state() {
            JobState::Queued | JobState::Running => Some(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(Spinner::new().small())
                    .child(div().text_body().child(tr(
                        bardo,
                        match job.kind() {
                            JobKind::ClaimsCheck => Text::ScriptClaimsRunning,
                            JobKind::DossierCheck => Text::ScriptDossierRunning,
                            _ => Text::ScriptRunning,
                        },
                    )))
                    .into_any_element(),
            ),
            JobState::Failed => {
                let failure = job.failure()?;
                Some(
                    v_flex()
                        .gap_1()
                        .child(kit::notice(
                            Tone::Danger,
                            tr(
                                bardo,
                                if job.kind() == JobKind::ClaimsCheck {
                                    Text::ScriptClaimsStopped
                                } else if job.kind() == JobKind::DossierCheck {
                                    Text::ScriptDossierStopped
                                } else if self.job_wrote(false) || self.job_wrote(true) {
                                    // The script is saved; only its check
                                    // failed: an ad's claims check, or
                                    // another video's dossier check.
                                    if self.view.as_ref().is_some_and(|view| view.claims.is_some())
                                    {
                                        Text::ScriptWrittenCheckStopped
                                    } else {
                                        Text::ScriptWrittenDossierStopped
                                    }
                                } else {
                                    Text::ScriptStopped
                                },
                            ),
                            cx,
                        ))
                        .child(kit::failure(
                            "script-failure-details",
                            tr(bardo, Text::JobFailureKindName(failure.kind)),
                            tr(bardo, Text::Details),
                            failure.detail.clone(),
                        ))
                        .into_any_element(),
                )
            }
            JobState::Cancelled | JobState::Done => None,
        }
    }

    fn render_pending(
        &self,
        text: &str,
        note: Option<&str>,
        generation: &Generation,
        cx: &Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        kit::card(cx)
            .p_3()
            .gap_2()
            // A text to review is the info tone, never the accent.
            .border_color(look(cx).tokens.info)
            .child(
                h_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_heading()
                            .font_semibold()
                            .child(tr(bardo, Text::ScriptPendingTitle)),
                    )
                    .child(guide::info(
                        bardo,
                        "pending-script-info",
                        tr(bardo, Text::ScriptPendingHint),
                        guide::refs::SCRIPT_REVIEW,
                    )),
            )
            // What it was asked for, to read it against (#854).
            .children(note.map(|note| {
                v_flex()
                    .child(kit::field_note(tr(bardo, Text::ScriptNoteSent), cx))
                    .child(div().text_body().child(SharedString::from(note.to_owned())))
            }))
            .child(
                kit::well(cx)
                    .id("pending-script")
                    .max_h(kit::scaled(260.))
                    .scrolls_y()
                    .text_reading()
                    // Read as the current one is, a sentence to a line.
                    .child(SharedString::from(lined_script(text).text)),
            )
            // What the new script states is read before choosing.
            .children(self.render_pending_claims(cx))
            .children(self.render_pending_dossier_check(cx))
            .children(self.render_pending_script_review(cx))
            .child(
                kit::buttons()
                    .items_center()
                    .child(
                        kit::button(
                            "accept-script",
                            tr(bardo, Text::AcceptScript),
                            kit::Lead::Decision,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| this.review(true, window, cx),
                        )),
                    )
                    .child(
                        kit::button(
                            "reject-script",
                            tr(bardo, Text::RejectScript),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| this.review(false, window, cx),
                        )),
                    ),
            )
            .child(
                self.render_provenance(
                    generation,
                    // A version's adaptation came from the localization template.
                    self.view
                        .as_ref()
                        .map_or(TemplateKind::Script, |view| view.template.body.kind()),
                    PromptShown::Pending,
                    cx,
                ),
            )
            .into_any_element()
    }

    /// Who generated the text, from what, and what it used: behind
    /// "Details", with the prompt one click away.
    fn render_provenance(
        &self,
        generation: &Generation,
        kind: TemplateKind,
        which: PromptShown,
        cx: &Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let tokens = &look(cx).tokens;
        let shown = self.prompt_shown == Some(which);
        let fact = |label: Text, value: String| {
            SharedString::from(format!("{}: {value}", bardo.text(label)))
        };
        let prompt_block = |label: Text, text: &str| {
            v_flex()
                .gap_1()
                .child(div().text_caption().font_semibold().child(tr(bardo, label)))
                .child(
                    kit::well(cx)
                        .text_caption()
                        .child(SharedString::from(text.to_owned())),
                )
        };
        let usage = generation.usage;
        let facts = vec![
            fact(
                Text::ProvenanceProvider,
                bardo
                    .text(Text::ProviderName(generation.provider))
                    .into_owned(),
            ),
            fact(Text::ProvenanceModel, generation.model.clone()),
            fact(
                Text::ProvenanceTemplate,
                format!(
                    "{} {}",
                    bardo.text(Text::TemplateKindName(kind)),
                    bardo.text_with(
                        Text::ProvenanceTemplateVersion,
                        &[("n", &generation.template.number.to_string())],
                    )
                ),
            ),
            fact(
                Text::ProvenanceTokens,
                bardo.text_with(
                    Text::ProvenanceTokensValue,
                    &[
                        ("input", &usage.input_tokens.to_string()),
                        ("output", &usage.output_tokens.to_string()),
                    ],
                ),
            ),
            fact(
                Text::ProvenanceGenerated,
                bardo.exact_time(generation.generated_at),
            ),
        ];
        let (details_id, prompt_id) = match which {
            PromptShown::Source => ("source-details", "toggle-source-prompt"),
            PromptShown::Pending => ("pending-details", "toggle-pending-prompt"),
            PromptShown::ScenePlan => ("scene-plan-details", "toggle-scene-plan-prompt"),
            PromptShown::MusicPrompt => ("music-prompt-details", "toggle-music-prompt"),
            PromptShown::Metadata => ("metadata-details", "toggle-metadata-prompt"),
        };

        v_flex()
            .gap_2()
            .child(
                h_flex()
                    .gap_1()
                    .text_color(tokens.text2)
                    .child(kit::details(details_id, tr(bardo, Text::Details), facts))
                    .child(
                        kit::button(
                            prompt_id,
                            tr(
                                bardo,
                                if shown {
                                    Text::HidePrompt
                                } else {
                                    Text::ShowPrompt
                                },
                            ),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, _, cx| {
                                this.prompt_shown = if this.prompt_shown == Some(which) {
                                    None
                                } else {
                                    Some(which)
                                };
                                cx.notify();
                            },
                        )),
                    ),
            )
            .when(shown, |panel| {
                panel
                    .child(prompt_block(
                        Text::PromptInstructions,
                        &generation.instructions,
                    ))
                    .child(prompt_block(Text::PromptTask, &generation.prompt))
            })
            .into_any_element()
    }
}

/// `m:ss`, as players show time.
fn clock(duration: Duration) -> String {
    bardo_app::clock(duration.as_secs())
}

impl ProjectsScreen {
    /// The narration: generate it, see whether it still matches the
    /// script, play it with the spoken word highlighted, and its record.
    fn render_narration(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let view = self.narration.as_ref()?;
        let narration = view.narration.as_ref();
        let player = narration.map(|narration| self.render_player(narration, cx));
        let marked = player.is_some() && !self.narration_marks(self.bardo.read(cx)).is_empty();
        let job = view
            .job
            .as_ref()
            .and_then(|job| self.render_narration_job(job, cx));
        let record = narration.map(|narration| self.render_narration_record(narration, cx));
        let unseen = self
            .run_ahead
            .update(cx, |panel, cx| panel.unseen_mark(UnseenKind::Narration, cx));
        let capture_import = self.render_capture_import(cx);
        let capture_button = self.render_capture_button(cx);
        let bardo = self.bardo.read(cx);
        let running = self.narration_running();
        let scroll = Some(&self.page_scroll);
        let tagged = |anchor: TourAnchor, element: AnyElement| {
            kit::anchor_in(anchor, element, scroll).into_any_element()
        };
        let check = self
            .render_narration_check(cx)
            .map(|check| tagged(TourAnchor::Control(Control::NarrationCheck), check));
        // The wave stays in sight over the words and the notes, so the next
        // mark is at hand wherever the last one led.
        let heard = player.map(|(controls, words)| {
            // The tour lights the wave with its words.
            use bardo_app::Side;

            use crate::tour::Anchored as _;
            let both = div()
                .absolute()
                .inset_0()
                .top(-kit::scaled(kit::player_height(marked) + 8.))
                .tour_anchor(
                    TourAnchor::Control(Control::NarrationPlayer),
                    Side::Below,
                    scroll,
                );
            let words = div().relative().w_full().child(words).child(both);
            let rest = v_flex().w_full().gap_2().child(words);
            (controls, rest)
        });
        let (heard, check) = match heard {
            Some((controls, rest)) => {
                let rest = rest.children(check);
                (Some(kit::stuck(controls, rest, &self.page_scroll)), None)
            }
            None => (None, check),
        };

        let title_row = h_flex()
            .flex_wrap()
            .gap_2()
            .items_center()
            .child(kit::section_heading(tr(bardo, Text::NarrationTitle)))
            .when(view.stale, |row| {
                row.child(kit::chip(
                    Tone::Warning,
                    tr(bardo, Text::NarrationStaleTag),
                    cx,
                ))
            })
            .children(record)
            .children(unseen);
        // What the state means and what to do, under it (#558).
        let stale = view.stale.then(|| {
            guide::note(
                bardo,
                "narration-stale-more",
                tr(bardo, Text::NarrationStale),
                guide::refs::NARRATION_STALE,
                cx,
            )
        });

        let flag = view.persona.as_ref().and_then(|persona| persona.voice_flag);
        // Why narration can't be generated is a state; how it will be
        // generated is an explanation behind the ⓘ.
        let (blocked, hint) = match (&view.persona, flag) {
            _ if view.script.is_none() => (
                Some((Tone::Info, Text::NarrationNoScript)),
                SharedString::default(),
            ),
            (Some(_), Some(flag)) => (
                Some((Tone::Warning, Text::NarrationVoiceFlagged(flag))),
                SharedString::default(),
            ),
            (Some(persona), None) => (
                None,
                SharedString::from(bardo.text_with(
                    Text::NarrationGenerateHint,
                    &[
                        ("persona", persona.details.name()),
                        ("voice", persona.details.voice().name()),
                        (
                            "provider",
                            voice_provider_name(persona.details.voice().provider()),
                        ),
                        ("n", &view.characters().to_string()),
                    ],
                )),
            ),
            (None, _) => (
                Some((Tone::Info, Text::NarrationNoPersona)),
                SharedString::default(),
            ),
        };
        let can_generate =
            !running && view.script.is_some() && view.persona.is_some() && flag.is_none();
        let generate = kit::paid(
            "generate-narration",
            tr(
                bardo,
                if narration.is_some() {
                    Text::RegenerateNarration
                } else {
                    Text::GenerateNarration
                },
            ),
            // Built even where it is not shown, so it leads only where it is.
            kit::lead_if(
                can_generate && (narration.is_none() || view.stale),
                kit::Lead::NextStep,
            ),
            view.estimate
                .as_ref()
                .and_then(|estimate| self.narration_price(estimate, cx)),
        )
        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
            this.generate_narration(PicturesConsent::Ask, BudgetConsent::Ask, window, cx)
        }));

        // With nobody to read the script, choosing one is what comes next
        // (#940): Bardo brings narrators of its own, so there are some.
        let no_narrator = !running && view.script.is_some() && view.persona.is_none();

        let choosing = self.choosing_recording.is_some()
            || self.recording.is_some()
            || self.capture.choosing.is_some()
            || self.capture.chosen.is_some();
        let can_import = !running && !choosing && view.script.is_some();
        let capture_button = can_import.then_some(capture_button);
        let import = kit::button(
            "import-narration",
            tr(bardo, Text::ImportNarration),
            kit::Rank::Secondary,
        )
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.choose_recording(cx)));
        let chosen = self
            .recording
            .as_ref()
            .filter(|_| self.import_ask.is_none())
            .map(|(recording, estimate)| {
                self.render_chosen_recording(recording, estimate, narration.is_some(), cx)
            });

        let narration_ask = self
            .narration_ask
            .as_ref()
            .map(|ask| self.narration_question(NarrationWay::Generate, ask, cx));
        let import_ask = self
            .import_ask
            .as_ref()
            .map(|ask| self.narration_question(NarrationWay::Recording, ask, cx));
        let bardo = self.bardo.read(cx);
        // What the video's style says about delivery (#383): text to
        // read beside the narrator, applied to nothing.
        let delivery = view.delivery_notes.as_ref().map(|notes| {
            self.drawn.note(|drawn| drawn.delivery = true);
            v_flex()
                .gap_1()
                .child(
                    h_flex().gap_1().items_center().child(
                        div()
                            .text_caption()
                            .text_color(cx.theme().muted_foreground)
                            .child(tr(bardo, Text::StyleUseDeliveryTitle)),
                    ),
                )
                .child(
                    kit::well(cx)
                        .text_caption()
                        .child(SharedString::from(notes.clone())),
                )
        });

        Some(
            v_flex()
                .gap_2()
                .child(tagged(
                    TourAnchor::Control(Control::NarrationStatus),
                    v_flex()
                        .gap_1()
                        .child(title_row)
                        .children(stale)
                        .into_any_element(),
                ))
                .children(
                    self.narration_error
                        .map(|error| self.refused_in_view(error, cx)),
                )
                .children(job)
                .children(heard)
                .children(check)
                .children(delivery)
                .child(
                    v_flex()
                        .gap_1()
                        .children(blocked.map(|(tone, why)| kit::said(tone, why, bardo, cx)))
                        .when(can_generate, |panel| {
                            // An ad's script may state what no claim of
                            // its brief backs: said here, it locks nothing.
                            panel
                                .children(view.claims.map(|claims| {
                                    let (tone, text) = match claims {
                                        NarrationClaims::Unbacked(1) => (
                                            Tone::Warning,
                                            tr(bardo, Text::NarrationClaimsUnbackedOne),
                                        ),
                                        NarrationClaims::Unbacked(n) => (
                                            Tone::Warning,
                                            SharedString::from(bardo.text_with(
                                                Text::NarrationClaimsUnbacked,
                                                &[("n", &n.to_string())],
                                            )),
                                        ),
                                        NarrationClaims::NotChecked => {
                                            (Tone::Info, tr(bardo, Text::NarrationClaimsNotChecked))
                                        }
                                    };
                                    kit::notice(tone, text, cx).text_caption()
                                }))
                                // A video's script may state what its
                                // dossier does not back as told (#438):
                                // said here too, it locks nothing.
                                .children(view.dossier.map(|dossier| {
                                    let (tone, text) = match dossier {
                                        NarrationDossier::Open(1) => (
                                            Tone::Warning,
                                            tr(bardo, Text::NarrationDossierOpenOne),
                                        ),
                                        NarrationDossier::Open(n) => (
                                            Tone::Warning,
                                            SharedString::from(bardo.text_with(
                                                Text::NarrationDossierOpen,
                                                &[("n", &n.to_string())],
                                            )),
                                        ),
                                        NarrationDossier::NotChecked => (
                                            Tone::Info,
                                            tr(bardo, Text::NarrationDossierNotChecked),
                                        ),
                                    };
                                    kit::notice(tone, text, cx).text_caption()
                                }))
                                // What the whole video is paid for on, and
                                // that no check read it (#853): said here,
                                // they lock nothing.
                                .children(
                                    view.length
                                        .as_ref()
                                        .and_then(|length| bardo.script_length_warning(length))
                                        .map(|says| {
                                            kit::notice(Tone::Warning, says, cx).text_caption()
                                        }),
                                )
                                .when(view.states_unread, |panel| {
                                    panel.child(self.states_unread_note(cx))
                                })
                        })
                        // Right over the buttons that make one.
                        .when(narration.is_none(), |panel| {
                            panel.child(kit::empty_state(
                                EmptyState::new(Lucide::Mic, tr(bardo, Text::NarrationEmpty))
                                    .why(tr(bardo, Text::NarrationEmptyWhy)),
                                cx,
                            ))
                        })
                        .child(
                            h_flex()
                                .flex_wrap()
                                .gap_2()
                                .items_center()
                                // Under what says there is none yet.
                                .when(narration.is_none(), |row| row.justify_center())
                                .when(can_generate, |row| {
                                    row.child(
                                        generate
                                            .anchor(
                                                TourAnchor::Control(Control::NarrationGenerate),
                                                scroll,
                                            )
                                            .mark(guide::info(
                                                bardo,
                                                "generate-narration-info",
                                                hint.clone(),
                                                guide::refs::NARRATION_GENERATE,
                                            )),
                                    )
                                })
                                .when(no_narrator, |row| {
                                    let leads = narration.is_none() || view.stale;
                                    row.child(
                                        kit::button(
                                            "choose-narrator",
                                            tr(bardo, Text::NarrationChooseNarrator),
                                            kit::lead_if(leads, kit::Lead::NextStep),
                                        )
                                        .debug_selector(|| "choose-narrator".into())
                                        .on_click(
                                            cx.listener(|this, _: &ClickEvent, window, cx| {
                                                this.choose_narrator(window, cx)
                                            }),
                                        ),
                                    )
                                })
                                .when(can_import, |row| {
                                    row.child(tagged(
                                        TourAnchor::Control(Control::NarrationImport),
                                        h_flex()
                                            .gap_1()
                                            .items_center()
                                            .child(import)
                                            .child(guide::info(
                                                bardo,
                                                "import-narration-info",
                                                tr(bardo, Text::ImportNarrationHint),
                                                guide::refs::NARRATION_IMPORT,
                                            ))
                                            .into_any_element(),
                                    ))
                                })
                                .when_some(capture_button, |row, button| {
                                    row.child(tagged(
                                        TourAnchor::Control(Control::NarrationCapture),
                                        button,
                                    ))
                                }),
                        )
                        // Another narration takes the capture with it.
                        .when(view.capture.is_some(), |panel| {
                            panel.child(
                                div()
                                    .text_caption()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(tr(bardo, Text::CaptureReplacesNote)),
                            )
                        }),
                )
                .when(self.reading_recording, |panel| {
                    panel.child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(Spinner::new().small())
                            .child(div().text_body().child(tr(bardo, Text::RecordingReading))),
                    )
                })
                .children(chosen)
                .children(capture_import)
                .children(narration_ask)
                .children(import_ask)
                .into_any_element(),
        )
    }

    /// No check reads what the script states, with the way to the stage
    /// that would give one something to read.
    fn states_unread_note(&self, cx: &Context<Self>) -> gpui_kit::Div {
        let bardo = self.bardo.read(cx);
        v_flex()
            .child(kit::notice(Tone::Info, tr(bardo, Text::ScriptStatesUnread), cx).text_caption())
            // Under the words of the notice, past its icon.
            .child(
                h_flex().pl(kit::scaled(20.)).child(
                    kit::link(
                        "narration-open-dossier",
                        tr(bardo, Text::ScriptStatesUnreadOpen),
                    )
                    .on_click(cx.listener(
                        |this, _: &ClickEvent, window, cx| {
                            this.show_stage(Stage::Dossier, window, cx)
                        },
                    )),
                ),
            )
    }

    /// A narration being recorded, or why the last one stopped.
    fn render_narration_job(&self, job: &Job, cx: &App) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        match job.state() {
            JobState::Queued | JobState::Running => Some(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(Spinner::new().small())
                    .child(div().text_body().child(tr(
                        bardo,
                        match job.kind() {
                            JobKind::NarrationImport => Text::NarrationAligning,
                            JobKind::Capture => Text::CaptureRunning,
                            _ => Text::NarrationRunning,
                        },
                    )))
                    .child(
                        div()
                            .text_caption()
                            .text_color(theme.muted_foreground)
                            .child(SharedString::from(format!(
                                "{}%",
                                job.progress().permille() / 10
                            ))),
                    )
                    .into_any_element(),
            ),
            JobState::Failed => {
                let failure = job.failure()?;
                Some(
                    v_flex()
                        .gap_1()
                        .child(kit::notice(
                            Tone::Danger,
                            tr(bardo, Text::NarrationStopped),
                            cx,
                        ))
                        .child(kit::failure(
                            "narration-failure-details",
                            tr(bardo, Text::JobFailureKindName(failure.kind)),
                            tr(bardo, Text::Details),
                            failure.detail.clone(),
                        ))
                        .into_any_element(),
                )
            }
            JobState::Cancelled | JobState::Done => None,
        }
    }

    /// Play and pause, the wave with the check's notes on it, the time, and
    /// the narrated words with the one being spoken highlighted; clicking a
    /// word plays from it.
    fn render_player(
        &self,
        narration: &Narration,
        cx: &mut Context<Self>,
    ) -> (AnyElement, AnyElement) {
        self.drawn.note(|drawn| drawn.player = true);
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        let tokens = look(cx).tokens;
        let player = self
            .player
            .as_ref()
            .filter(|player| player.narration().id == narration.id);
        let playing = player.is_some_and(|player| player.is_playing());
        let position = player.map_or(Duration::ZERO, |player| player.position());
        let current = player.and_then(|player| player.current_word());

        let wave = self
            .wave
            .as_ref()
            .filter(|(of, _)| *of == narration.id)
            .and_then(|(_, wave)| wave.clone());
        let heard = kit::Heard {
            playing,
            at: position,
            length: narration.duration,
        };
        let asked = cx.listener(|this, act: &kit::PlayerAct, _, cx| match *act {
            kit::PlayerAct::Toggle => this.toggle_playback(cx),
            kit::PlayerAct::Go(at) => this.go_to(at, cx),
            kit::PlayerAct::Mark(index) => this.play_mark(index, cx),
        });
        let controls = kit::player(
            bardo,
            "narration-player",
            tr(bardo, Text::NarrationTitle),
            heard,
            wave,
            move |act, window, cx| asked(&act, window, cx),
        )
        .marks(self.narration_marks(bardo));

        let text = narration.text.as_str();
        let mut words: Vec<AnyElement> = Vec::with_capacity(narration.words.len());
        let mut previous_end = 0;
        // Which of the elements the word being spoken is.
        let mut spoken_at = None;
        for (index, timing) in narration.words.as_slice().iter().enumerate() {
            // A line break in the script starts a new line here too.
            if index > 0 && text[previous_end..timing.text.start].contains('\n') {
                words.push(div().w_full().h(kit::scaled(6.)).into_any_element());
            }
            previous_end = timing.text.end;
            let spoken = current == Some(index);
            if spoken {
                spoken_at = Some(words.len());
            }
            words.push(
                div()
                    .id(("narration-word", index))
                    .px(kit::scaled(2.))
                    .rounded_sm()
                    .cursor_pointer()
                    .when(spoken, |word| {
                        word.bg(tokens.accent).text_color(tokens.on_accent)
                    })
                    .when(!spoken, |word| word.hover(|word| word.bg(theme.list_hover)))
                    .child(SharedString::from(text[timing.text.clone()].to_owned()))
                    .on_press(
                        As::Button,
                        text[timing.text.clone()].to_owned(),
                        cx.listener(move |this, click: &ClickEvent, _, cx| {
                            // Not for the second of a double click: the
                            // first moved the words.
                            if click.click_count() == 1 {
                                this.play_from(index, cx)
                            }
                        }),
                    )
                    .into_any_element(),
            );
        }

        self.follow_word(spoken_at);

        let words = kit::well(cx)
            .id("narration-words")
            .max_h(kit::scaled(260.))
            .scrolls_y()
            .track_scroll(&self.words_scroll)
            .flex_row()
            .flex_wrap()
            // Each word's own padding is the space between two
            // (#662): a gap on top of it set the text apart from
            // the script it reads.
            .gap_y(kit::scaled(2.))
            .p_2()
            .children(words);
        (controls.into_any_element(), words.into_any_element())
    }

    /// What generated the narration and what it cost, behind "Details".
    fn render_narration_record(&self, narration: &Narration, cx: &App) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let fact = |label: Text, value: String| {
            SharedString::from(format!("{}: {value}", bardo.text(label)))
        };
        let source = &narration.source;
        let mut facts = vec![
            fact(
                Text::ProvenanceProvider,
                bardo
                    .text(Text::ProviderName(source.provider()))
                    .into_owned(),
            ),
            fact(Text::ProvenanceModel, source.model().to_owned()),
        ];
        match source {
            NarrationSource::Generated {
                voice,
                billed_characters,
                ..
            } => {
                facts.push(fact(Text::NarrationVoice, voice.name().to_owned()));
                facts.push(fact(
                    Text::NarrationCost,
                    bardo.text_with(
                        Text::NarrationCostValue,
                        &[("n", &billed_characters.to_string())],
                    ),
                ));
            }
            NarrationSource::Imported { file_name, .. } => {
                facts.push(fact(Text::NarrationRecording, file_name.clone()));
                facts.push(fact(
                    Text::NarrationCost,
                    bardo.text_with(
                        Text::NarrationAudioValue,
                        &[("length", &clock(narration.duration))],
                    ),
                ));
            }
            NarrationSource::Captured {
                file_name, voice, ..
            } => {
                facts.push(fact(Text::NarrationRecording, file_name.clone()));
                facts.push(fact(
                    Text::NarrationVoice,
                    match voice {
                        CaptureVoice::Persona { voice, .. } => voice.name().to_owned(),
                        CaptureVoice::Own => bardo.text(Text::CaptureVoiceOwnShort).into_owned(),
                    },
                ));
                facts.push(fact(
                    Text::NarrationCost,
                    bardo.text_with(
                        Text::NarrationAudioValue,
                        &[("length", &clock(narration.duration))],
                    ),
                ));
            }
        }
        let made = match source {
            NarrationSource::Generated { .. } => Text::ProvenanceGenerated,
            NarrationSource::Imported { .. } => Text::NarrationImported,
            NarrationSource::Captured { .. } => Text::NarrationCaptured,
        };
        facts.push(fact(Text::NarrationDuration, clock(narration.duration)));
        facts.push(fact(made, bardo.exact_time(narration.generated_at)));
        kit::details("narration-details", tr(bardo, Text::Details), facts).into_any_element()
    }

    /// The recording the user chose: its name and length, what aligning it
    /// costs, and whether to go ahead.
    fn render_chosen_recording(
        &self,
        recording: &Recording,
        estimate: &SpendEstimate,
        replaces: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let theme = cx.theme();
        kit::card(cx)
            .gap_2()
            .p_3()
            .child(div().text_body().child(SharedString::from(bardo.text_with(
                Text::RecordingChosen,
                &[
                    ("file", &recording.file_name),
                    ("length", &clock(recording.duration)),
                ],
            ))))
            .when(replaces, |card| {
                card.child(
                    div()
                        .text_caption()
                        .text_color(theme.muted_foreground)
                        .child(tr(bardo, Text::RecordingReplaces)),
                )
            })
            .child(
                kit::buttons().child(
                    kit::paid(
                        "use-recording",
                        tr(bardo, Text::UseRecording),
                        kit::Lead::Decision,
                        self.checked_price(estimate, true, cx),
                    )
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.import_recording(PicturesConsent::Ask, BudgetConsent::Ask, window, cx)
                    }))
                    .beside(
                        kit::button(
                            "cancel-recording",
                            tr(bardo, Text::CancelRecording),
                            kit::Rank::Quiet,
                        )
                        .on_click(
                            cx.listener(|this, _: &ClickEvent, _, cx| this.cancel_recording(cx)),
                        ),
                    ),
                ),
            )
            .into_any_element()
    }
}

/// The caption over a group of the settings bar: "Video", "Production
/// and spend".
fn group_caption(bardo: &Bardo, text: Text, cx: &App) -> AnyElement {
    div()
        .text_caption()
        .font_semibold()
        .text_color(cx.theme().muted_foreground)
        .child(tr(bardo, text).to_uppercase())
        .into_any_element()
}

/// That the network shown is ticked in the list, in its heading.
fn included_chip(bardo: &Bardo, cx: &App) -> gpui_kit::Div {
    kit::chip_with(
        kit::Tone::Info,
        IconName::Check,
        tr(bardo, Text::RenderIncluded),
        cx,
    )
}

fn muted(cx: &App, text: SharedString) -> AnyElement {
    div()
        .text_body()
        .text_color(cx.theme().muted_foreground)
        .child(text)
        .into_any_element()
}

#[cfg(test)]
impl ProjectsScreen {
    /// How many files Render would make.
    pub(crate) fn chosen_to_render_for_tests(&self) -> usize {
        self.chosen_targets().len()
    }

    /// Render as it stands once everything chosen is rendered.
    pub(crate) fn all_rendered_for_tests(&mut self, cx: &mut Context<Self>) {
        self.render_choices.clear();
        if let Some(summary) = self.render_summary.as_mut() {
            summary.job = None;
        }
        if let Some(summary) = self.export_summary.as_mut() {
            // Publish opens once a file is rendered.
            summary.rendered = 1;
        }
        let review = self.render_review.as_mut().expect("the review");
        for target in &mut review.targets {
            target.preselected = false;
            target.last_current = true;
        }
        cx.notify();
    }

    pub(crate) fn tick_for_tests(&mut self, cx: &mut Context<Self>) {
        let review = self.render_review.as_ref().expect("the review");
        let account = (review.targets.iter())
            .find(|target| target.can_render())
            .map(|target| target.account);
        self.toggle_target(account.expect("one to render"), true, cx);
    }

    pub(crate) fn scene_open_for_tests(&self) -> Option<usize> {
        let states = bardo_app::scene_states(self.scenes.as_ref()?, self.stage);
        self.shown_scene_index(&states)
    }

    /// How far the list of scenes is scrolled.
    pub(crate) fn scenes_scrolled_for_tests(&self) -> gpui_kit::Pixels {
        -self.scene_scroll.offset().y
    }

    pub(crate) fn pick_scene_for_tests(&mut self, index: usize, cx: &mut Context<Self>) {
        self.pick_scene(index, cx);
    }

    pub(crate) fn dossier_for_tests(&self) -> Entity<DossierPanel> {
        self.dossier.clone()
    }

    pub(crate) fn page_scroll_for_tests(&self) -> ScrollHandle {
        self.page_scroll.clone()
    }
}

impl Render for ProjectsScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.advance_control(window, cx);
        self.follow_stage_video(window, cx);
        let _writing = self.writing_shown();
        if self.channels.is_empty() && !self.loose {
            let bardo = self.bardo.read(cx);
            let mut parts = ScreenParts::new(Header::place(bardo, Destination::Videos, cx));
            let empty = empties::no_channel(bardo, Destination::Videos, Text::ProjectsNoChannels);
            parts.content.push(empties::page(empty, cx));
            return layout::screen(parts, cx);
        }
        if self.list.shown {
            return self.list_screen(window, cx);
        }
        self.read_field_focus(window, cx);
        self.drawn.clear();
        self.follow_cutouts(window, cx);
        let mut parts = ScreenParts::new(self.header(cx));
        parts.attention = self.run_ahead.update(cx, |panel, cx| panel.attention(cx));
        parts.notices.extend(self.run_ahead.read(cx).refusal(cx));
        // The cap and the budgets speak over every stage (#366, #462),
        // and while the stages load.
        parts.attention.notices.extend(self.cap_warning(cx));
        let spend = self.cap_notices(cx);
        let Some(stages) = self.stages() else {
            parts.attention.notices.extend(self.budgets_warning(cx));
            parts.notices.extend(spend);
            let bardo = self.bardo.read(cx);
            match self.error {
                Some(error) => parts
                    .notices
                    .push(kit::said(Tone::Danger, error, bardo, cx).into_any_element()),
                None if self.project.is_none() => parts.content.push(self.no_videos(cx)),
                None => {}
            }
            if let Some(card) = self.loose_card(window, cx) {
                parts.notices.insert(0, card);
            }
            return layout::screen(parts, cx);
        };
        let current = self.shown_stage(&stages);
        parts.attention.about = SharedString::from(format!(
            "{}-{current:?}",
            self.project.map(|id| id.to_string()).unwrap_or_default()
        ));
        // An archived video says it is read-only (#336), and a loose one
        // that it exports files and is never published (#341).
        let bardo = self.bardo.read(cx);
        if self.project.is_some_and(|id| self.archived.contains(&id)) {
            let unarchive = cx.entity().downgrade();
            parts.attention.notices.push(
                Notice::new(
                    "archived",
                    Tone::Info,
                    tr(bardo, Text::AttentionArchived),
                    tr(bardo, Text::VideoArchivedNotice),
                )
                .leading()
                .action(Action::on(
                    "video-unarchive",
                    tr(bardo, Text::Unarchive),
                    kit::Rank::Secondary,
                    move |_, window, cx| {
                        let _ = unarchive.update(cx, |this, cx| this.unarchive(window, cx));
                    },
                )),
            );
        }
        if self.loose && current == Stage::Publish {
            parts.attention.notices.push(Notice::new(
                "loose",
                Tone::Info,
                tr(bardo, Text::AttentionLoose),
                tr(bardo, Text::LooseExportOnly),
            ));
        }
        // A stage that is a page holds what is read: it keeps its measure,
        // in the middle of a wide screen (#901).
        parts.room = PageRoom::Read;
        match current {
            Stage::Dossier => {
                let page = self.page_scroll.clone();
                parts.tools = (self.dossier).update(cx, |dossier, cx| dossier.toolbar(&page, cx));
                parts.content = vec![self.dossier.clone().into_any_element()];
                parts.scroll = Some(self.page_scroll.clone());
            }
            Stage::Brief => {
                parts.content = self.brief_page(cx);
                parts.foot = self.brief_foot(cx);
                parts.scroll = Some(self.page_scroll.clone());
            }
            Stage::Highlight => {
                parts.scroll = Some(self.page_scroll.clone());
                // Beside its settings, in sight as they change it; with no
                // room for that, at their top, and the way on at the foot.
                let video = self.stage_video(AspectRatio::Vertical, None, cx);
                if layout::inspector_lies_over(cx) {
                    parts.content = self.highlight_page(video, cx);
                    parts.foot = self.highlight_foot(cx);
                } else {
                    parts.content = self.highlight_page(None, cx);
                    parts.inspector = video.map(|video| Inspector::new(vec![video]));
                }
            }
            Stage::Script => {
                self.follow_script(cx);
                self.script_parts(&mut parts, cx);
            }
            Stage::Narration => {
                if self.offers_music {
                    let bardo = self.bardo.read(cx);
                    parts.attention.notices.push(
                        Notice::new(
                            "narration-no-music",
                            Tone::Info,
                            tr(bardo, Text::AttentionNoMusic),
                            tr(bardo, Text::NarrationNoMusic),
                        )
                        .action(self.music_action("narration-music", cx)),
                    );
                }
                self.want_wave(cx);
                parts.content.extend(self.render_narration(cx));
                parts.scroll = Some(self.page_scroll.clone());
            }
            Stage::Capture => {
                parts.content = self.capture_page(cx);
                let shown = kit::show_leader(&self.page_opened, &self.page_scroll);
                parts.content.push(shown.into_any_element());
                parts.scroll = Some(self.page_scroll.clone());
            }
            Stage::Scenes | Stage::Clips => {
                self.open_kept_scene_text(current, window, cx);
                self.prepare_found_slider(current, window, cx);
                self.prepare_composed_form(current, window, cx);
                self.prepare_custom_form(current, window, cx);
                self.prepare_three_d_form(current, window, cx);
                self.refill_scene_chat(window, cx);
                self.scene_parts(current, &mut parts, cx)
            }
            Stage::Render => self.render_parts(&mut parts, cx),
            Stage::Publish => self.export_parts(&mut parts, cx),
            Stage::Edit => {}
        }
        parts
            .attention
            .notices
            .extend(self.unsaved_notices(current, cx));
        // After what the stage itself warns of: the budgets are the same
        // on every stage, so they never take a name on the line from it.
        parts.attention.notices.extend(self.budgets_warning(cx));
        // What the stage on screen says of itself, where its titles and
        // figures had info marks (#555, #558): the dossier's own
        // sentences, or those of the parts this frame drew, then what
        // the figures of the post beside the networks mean.
        match current {
            Stage::Dossier => parts
                .header
                .help
                .explain_all(self.dossier.read(cx).help(cx)),
            stage => parts.header.help.explain_all(self.stage_help(stage, cx)),
        }
        if current == Stage::Publish {
            parts.header.help.explain_all(self.post_help(cx));
        }
        let screen = cx.entity().downgrade();
        let bardo = self.bardo.read(cx);
        let unseen = self.run_ahead.read(cx).unseen();
        let unsaved = self.unsaved_stages(cx);
        parts.stages = Some(
            Stages::new(bardo, &stages, current, move |stage, _, cx| {
                let _ = screen.update(cx, |this, cx| this.pick_stage(stage, cx));
            })
            .unsaved(&unsaved, tr(bardo, Text::ScriptTabUnsaved))
            .unseen(|stage| {
                let count = unseen.at(stage).count();
                (count > 0)
                    .then(|| bardo.text_with(Text::UnseenCount, &[("n", &count.to_string())]))
            }),
        );
        // What happened to the project as a whole leads.
        let said_there = current == Stage::Script && self.saved_unsaid(cx);
        let general: Vec<AnyElement> = self
            .notice
            .filter(|_| !said_there)
            .map(|notice| kit::said(Tone::Success, notice, bardo, cx).into_any_element())
            .into_iter()
            .chain(
                self.error
                    .map(|error| self.refused_in_view(error, cx).into_any_element()),
            )
            .collect();
        parts.notices.splice(0..0, general);
        parts.notices.splice(0..0, spend);
        // The question a click on *Animate* waits for leads: what leads a
        // table scrolls past half the window's height.
        if current == Stage::Clips {
            parts.notices.splice(0..0, self.paid_clips_question(cx));
        }
        if let Some((panel, _)) = &self.removal {
            parts.notices.insert(
                0,
                kit::card(cx)
                    .p_4()
                    .relative()
                    .debug_selector(|| "removal-card".into())
                    .child(kit::answer_mark(0.))
                    .child(panel.clone())
                    .into_any_element(),
            );
        }
        if let Some(card) = self.loose_card(window, cx) {
            parts.notices.insert(0, card);
        }
        let popup = self.settings_popup(cx).or_else(|| {
            let unsaved = self.stages_to_save(cx);
            self.run_ahead.update(cx, |panel, cx| {
                panel.say_unsaved(unsaved);
                panel.dialog(cx)
            })
        });
        let screen = layout::screen(parts, cx);
        match popup {
            Some(popup) => div()
                .relative()
                .size_full()
                .child(screen)
                .child(popup)
                .into_any_element(),
            None => screen,
        }
    }
}
