//! Application state and use cases. The UI talks to Bardo only through this
//! crate, so behavior is tested here instead of through pixels (ADR-0001).

mod about;
mod ad_angles;
mod ad_briefs;
mod ad_publishing;
mod ad_scenes;
mod ads;
mod agent;
mod appearance;
mod attention;
mod attribution;
pub use attention::{AttentionFit, AttentionLine, NoticeWeight, attention_line, fit_attention};
pub use attribution::{PageCheck, PageCheckItem, PageRecheck};
mod backup;
mod blender_room;
mod bridges;
mod caption_translations;
mod captures;
mod channels;
mod chapters;
mod character_scenes;
mod checker;
mod claims_check;
mod claude_plan;
mod claude_route;
mod clips;
mod command_palette;
mod composed_form;
mod composed_plan;
mod composed_scenes;
mod connections;
mod content_review;
mod control_videos;
mod cost_lines;
mod costs;
mod custom_banks;
mod custom_scenes;
mod cut_suggestions;
mod decision_engines;
mod declared_imports;
mod diagnostics;
mod dossier_check;
pub mod dossier_research;
pub mod dossiers;
mod downloads;
mod editor;
mod end_cards;
mod excerpts;
mod export;
mod first_steps;
mod fit;
mod flow;
mod folders;
mod following;
mod footage;
mod formats;
mod found_scenes;
mod gazetteer;
mod google_plan;
mod google_route;
mod graphics;
mod guide;
mod guide_settings;
mod guide_site;
pub mod help;
mod highlight_batches;
mod highlight_pieces;
mod highlight_videos;
mod highlight_voices;
mod highlights;
pub mod i18n;
mod index_leads;
mod item_file;
mod jobs;
mod kept_forms;
mod learned_look;
mod learned_styles;
mod library;
mod localization;
pub mod logging;
mod look_framing;
mod loose;
mod loose_audiences;
mod media_import;
mod media_pool;
mod media_review;
mod miniatures;
mod motion_guides;
mod music_prompts;
mod music_tracks;
mod narrated_parts;
mod narration_import;
mod narrations;
mod navigation;
mod network_accounts;
mod openai_route;
mod originality;
mod overview;
mod pacing;
mod packages;
mod performed_takes;
mod persona_looks;
mod persona_package;
mod personas;
mod pictures;
mod place_catalog;
mod placements;
mod plans;
#[cfg(feature = "qa-plant")]
pub mod plant;
mod pointers;
mod pose_screen;
mod pose_sheets;
mod posting;
mod primary;
mod product_checks;
mod product_concepts;
mod product_cutouts;
mod product_sheets;
mod production;
mod products;
mod project_keys;
mod projects;
mod provider_keys;
mod proxies;
mod publications;
mod qa;
mod readings;
mod recordings;
mod removal;
mod render;
mod research;
mod retention;
mod run_ahead;
mod save_bar;
mod scene_chat;
mod scene_guides;
mod scenes;
mod scheduler;
mod schedules;
mod screen_help;
mod script_length;
mod scripts;
mod selection;
mod settings_file;
mod settings_search;
mod settings_transfer;
mod sharing;
mod sheets;
mod shortcuts;
mod shot_looks;
mod showcase;
mod shown_pictures;
mod soundtracks;
mod source_match;
mod source_videos;
mod speakers;
mod stage_help;
mod stage_videos;
mod stages;
mod still_depths;
mod style_in_use;
mod style_learning;
mod style_screen;
mod style_settings;
mod styles;
mod take_analysis;
mod take_stands;
mod templates;
mod text_choice;
mod themes;
mod three_d;
mod thumbnails;
mod title_pick;
mod touches;
mod tours;
mod updates;
mod uploads;
mod variety;
mod video_models;
mod video_summary;
mod views_chart;
mod voice_samples;
mod waves;
mod way_out;
mod world;
mod youtube_policy;

use std::borrow::Cow;
use std::sync::Arc;
use std::time::SystemTime;

use bardo_domain::{
    Accent, AdRepository, AgentTask, BackupStore, CaptureRepository, ChannelRepository,
    ChapterRepository, ChatPlacement, ClipGenerator, ConnectionSecrets, ConsentReceiver,
    CostRepository, CutSuggestionRepository, DecisionEngine, Density, ExportFiles,
    ExportRepository, ImageGenerator, InsightsReader, InterfaceSize, JobRepository, KeyChecker,
    LocalizationRepository, MarketData, MediaAssetRepository, MusicGenerator,
    MusicPromptRepository, MusicTrackRepository, NarrationRepository, NetworkAccountRepository,
    NetworkConnectionRepository, NetworkSignIn, NicheResearchRepository, OwnerAnalytics, Persona,
    PersonaRepository, ProductRepository, ProfileRepository, ProjectFiles, ProjectRepository,
    PublicationRepository, RUNNER_ALIVE, Redactor, RenderRepository, RepositoryError, RunnerRole,
    ScenePlanRepository, ScenesForm, ScriptRepository, SecretStore, SidebarMode, SpeechAligner,
    SpeechSynthesizer, SpeechTranscriber, StagingRepository, StartScreen, TemplateRepository,
    TextGenerator, ThemeRepository, ThumbnailRepository, TimelineRepository,
    TourProgressRepository, UiLanguage, UiStyle, UiThemePreference, UserProfile, VideoStats,
    VideoUploader, VoiceChanger, VoiceIsolator, VoiceLibrary, VoicePreviews, VoiceSampleStore,
    YouTubeDataStore, Zone, running_since,
};
use bardo_domain::{InstallerRunner, InstallerStore, PlanSignIn, ReleaseFeed, VisionModels};
use bardo_media::{AudioOutput, MediaEngine};
use bardo_storage::{
    DataPaths, Database, LocalBackups, MemoryBackups, MemoryExportFiles, MemoryProjectFiles,
    MemorySecretStore, MemoryVoiceSamples,
};
use bardo_storage::{
    LocalInstallers, MemoryInstallerRunner, MemoryInstallers, ProcessInstallerRunner, models_dir,
    updates_dir,
};

pub use about::{About, LGPL_URL};
pub use ad_angles::{
    AD_ANGLES_PER_RUN, AdAngleDraft, AdAngleError, AdAngleRow, AdAnglesMissing, AdAnglesView,
    AngleClaim, AngleVideo, NewAdProduct,
};
pub use ad_briefs::{BriefClaimRow, BriefError, BriefStanding, BriefView};
pub use ad_publishing::{AdPublishing, PostsCheckView};
pub use ad_scenes::{KindChanged, SceneKinds, ShotImage};
pub use agent::{AgentError, AgentStatus, AgentWork};
pub use appearance::{
    AccentColors, Bars, Columns, EditorPalette, Levels, MiniatureSlots, Palette, REM, Resolved,
    Rgb, Rgba, SMALLEST_TEXT, ShadowLayer, Sizes, SurfaceManner, TextRole, TrackColors, TypeScale,
    UiFont, WindowClass, palette, project_color, resolve, resolve_at, resolve_in,
};
pub use backup::{
    AutomaticBackups, BackupCheck, BackupJob, BackupStartError, BackupView, MediaSizeCheck,
    RESTART_HOLD, RESTORE_HOLD, RestoreBlock, RestoreReview, SetUpAgain, backup_error_text,
    backup_file_name, backup_folder, beside_another_window,
};
pub use bardo_domain;
pub use bardo_domain::now;
pub use bardo_media::blender::Device as DrawingDevice;
/// How each caption style looks, for the editor's style swatches.
pub use bardo_media::ffmpeg::{CaptionLook, VideoFrame, caption_look, highlight_colour};
pub use bardo_media::pose::PoseFrame;
pub use blender_room::{
    BLENDER_URL, BlenderDevice, BlenderDeviceFailed, BlenderRoom, BlenderRunner, BlenderStanding,
    NotReady, blender_fault,
};
pub use bridges::{
    BridgeAsk, BridgeError, BridgeLength, BridgeModel, BridgeOptions, BridgeState, BridgeView,
};
pub use caption_translations::{CaptionsPlan, HighlightCaptions};
pub use captures::{CaptureError, CaptureReader, CaptureVoiceChoice, ChosenCapture, take_source};
pub use channels::ChannelError;
pub use chapters::{ChapterRow, ChaptersError, ChaptersView};
pub use character_scenes::{
    BackdropChoice, CharacterChoice, CharacterChoices, PoseChoice, SheetChoice,
};
pub use checker::CheckerError;
pub use claims_check::{ClaimsCheckView, NarrationClaims, ScriptClaims, UnbackedStatement};
pub use claude_plan::{
    ClaudeCodePick, ClaudePlanCheck, ClaudePlanChecked, ClaudePlanOutcome, ClaudePlanStatus,
    ClaudeRouteError, PlanLimitLine,
};
pub use claude_route::ClaudePlanStartCheck;
pub use clips::{ClipsAsked, ClipsSent, ClipsView, FollowOnView, PaidClips, SceneClipView};
pub use command_palette::{
    COMMAND_GUIDE_HITS, COMMAND_PROJECTS_AT_REST, COMMAND_VIDEOS_AT_REST, CommandGround,
    CommandGroup, CommandList, CommandRow, CommandSection, CommandTarget, ScreenCommand,
    StageOffered,
};
pub use composed_form::{
    CharacterDraft, ComposedDraft, CueSlot, DraftErrors, DraftField, DraftItem, EntrySlot,
    FieldProblem, FormProblem, KeptDraft,
};
pub use composed_scenes::{ComposedPreview, ComposedScenesView, EntryChoice, PreviewFrame};
pub use connections::{
    AccountChoice, AppCredentialsStatus, CONSENT_TIMEOUT, ConnectAttempt, ConnectResult,
    ConnectionCheck, ConnectionError, ConnectionRenewal, ConnectionState, Disconnected,
    Disconnection, TokenConnect, TokenConnectResult, TokenConnected, YouTubeUpkeep,
};
pub use content_review::{
    DossierReview, EntryFindingView, EntryReviewView, FindingView, Hearing, MadeReview,
    MadeReviews, NarrationCheck, PostTextsBatch, PostTextsReview, ReviewSwitchView, ReviewView,
    ScriptReview, ScriptReviews,
};
pub use control_videos::{
    ControlPlayer, ControlStatus, ControlVideoView, SetChoice, SetPicture, SetScene,
};
pub use cost_lines::{BudgetStanding, CostAmount, CostLine, CostParts, Crossing};
pub use costs::{
    BudgetConsent, CapReached, CostError, CostsView, PlanSpend, ProjectKeySpend, ProjectSpendRow,
    ProviderEstimate, ProviderSpend, RateRow, SpendEstimate, SpendRow, SpendSummary,
};
pub use custom_banks::{
    CustomBankAdded, CustomBankError, CustomBankMaker, CustomBankSetting, description_problem,
};
pub use custom_scenes::{
    BrowserStanding, BrowserTested, ChangeSent, ChangeWent, CodeKind, CustomHold, CustomHolds,
    CustomOrder, CustomSceneError, CustomSceneView, CustomScenesView, FilmRoom, PageFilmer,
    SceneWriterOption, SceneWritingView, WritingEstimate, WritingsView,
};
pub use cut_suggestions::{
    CHUNK_LIMITS, CutSuggestionError, SuggestionState, SuggestionView, SuggestionsView,
};
pub use declared_imports::{
    CreditItem, DeclaredImport, DeclaredImportError, DeclaredItem, DossierMedia, OwnFootage,
    PICTURE_SIDE_MAX, declaration_message,
};
pub use diagnostics::{
    DiagnosticsError, DiagnosticsExport, DisplayInfo, GpuInfo, diagnostics_file_name,
    diagnostics_folder,
};
pub use dossier_check::{DossierCheckView, DossierFlagView, NarrationDossier, ScriptDossierCheck};
pub use dossier_research::DossierRun;
pub use dossiers::{
    DossierError, DossierStanding, DossierView, EntryAction, EntryActions, start_refusal,
};
pub use editor::{
    BinRecording, BinScene, ClipDepth, ClipMedia, ClipPerformance, ClipProblem, ClipShows,
    ClipView, ComposedInCut, EditAction, Editor, EditorError, EditorView, NarrationTrack,
    PREVIEW_LANDSCAPE, PREVIEW_PORTRAIT, SceneWaits, ShotInHand, SlowedClip, TwoInHand,
    WindowInHand, WordMark, media_framing, preview_size,
};
pub use end_cards::{CardDraft, EndCardView, card_field_errors};
pub use excerpts::{
    CoveredExcerpts, EditorExcerpts, ExcerptReview, ExcerptRow, ExcerptsNotice, KeptRecord,
    MarkedExcerpt, OffExcerpt, RecordError,
};
pub use export::{
    ExportBlock, ExportError, ExportSummary, ExportTarget, ExportView, LicenceClaim, PostLack,
    export_job_networks,
};
pub use first_steps::{FirstAi, FirstStep, FirstStepState, FirstSteps};
pub use fit::{
    FORM_TWO_FROM, HeaderFit, LaneHeights, StageForm, StageNeeds, TITLE_AT_LEAST, ToolbarFit,
    ToolbarForm, ToolbarNeeds, cards_in_row, fit_header, fit_lanes, fit_strip, fit_tabs,
    fit_toolbar, fit_toolbar_lines, fit_tools, form_columns, form_rows, gallery_card,
    stage_names_fit, strip_shows, title_floor,
};
pub use flow::flow_lines;
pub use folders::{
    BaseFolder, FOLDER_CHECK_EVERY, FOLDER_READ_LIMIT, FolderDesk, FolderNamer, LocateError,
    MOVE_HOLD, NewFolderError,
};
pub use following::FollowingState;
pub use footage::{FootageError, FootageLook, FootageMap, FootageReading};
pub use found_scenes::FoundMedia;
pub use gazetteer::{Place, PlaceKind, search as search_places};
pub use google_plan::{
    GOOGLE_MODELS, GooglePlanCheck, GooglePlanChecked, GooglePlanNotSaved, GooglePlanOutcome,
    GooglePlanStatus, GoogleRouteError, GoogleRouteView,
};
pub use graphics::{GraphicsError, OwnGraphics, VideoGraphicsView, graphics_sample};
pub use guide::{
    Guide, GuideExcerpt, GuideGroup, GuideHit, GuideLink, GuidePage, GuidePageError, GuidePlace,
    GuideSection, SetupSteps, SetupTarget, with_pictures,
};
pub use guide_site::{SiteFile, SiteOptions, guide_site};
pub use help::{
    AnswerAction, AnswerKind, AskCursor, AskGround, AskOffer, AskPanelView, AskPick, AskRow,
    AskRows, AskState, BarEdge, EarlierTurn, FollowUp, Following, HelpAnswer, HelpAnswerError,
    HelpAskError, HelpAsked, HelpCall, HelpDeleteError, HelpEstimate, HelpPage, HelpPointer,
    HelpReply, HelpSent, HelpStep, HelpTurn, LibraryFacts, NetworkFact, PendingState, PendingTurn,
    ProjectFacts, SentPlace, Situation, SourceView, StepView, SwitcherState, TurnView, VideoFacts,
    check_answer, folded_bar_edge,
};
pub use highlight_batches::{BatchPlan, BatchReview, MadeState, MadeVideo, Played, ResultPlayer};
pub use highlight_pieces::{PieceCutter, PieceError, PieceOrder};
pub use highlight_videos::{
    HighlightStage, HighlightStanding, MakingPlan, MakingState, making_failure,
};
pub use highlight_voices::{HighlightVoice, MadeVoice, Speaker, VoicePlan};
pub use highlights::{
    FindRequest, FindingPlan, FindingState, HighlightDetail, HighlightError, HighlightsView,
    finding_failure, highlight_length, keeps_answers,
};
pub use i18n::{Catalog, Text, clock, text_provider_name};
pub use item_file::ItemFileError;
pub use jobs::{
    ClaudeRouteOffer, JobActionError, JobContext, JobEnd, JobGroups, JobHandler, JobSettings,
    TestJob, job_failure,
};
pub use kept_forms::{KeptBasis, KeptForm};
pub use learned_look::LookUse;
pub use learned_styles::{LearnedStyleError, LearnedStyleUse, PendingReview};
pub use library::{LibraryUse, MainSave, SaveBlock, usable_in};
pub use localization::{
    LocalizationError, MadeVersion, VersionBlock, VersionScenes, VersionSource, VersionTarget,
    VersionsView,
};
pub use loose::{LooseError, LooseVideoDraft};
pub use loose_audiences::LooseAudienceError;
pub use media_import::{MediaImport, MediaImportError};
pub use media_pool::{
    BankSetting, BankSettingError, BankTest, CandidatePreview, Download, MediaPool, MediaPoolError,
    PoolItem, Standing, TEST_TERM, TestFound, TestResult, ThumbnailFetch,
};
pub use media_review::{LOOK_LINE_MAX, MediaReviewError, MediaReviewPlan};
pub use miniatures::{MiniatureBook, MiniatureSlot, MiniatureWorker, Pictured};
pub use motion_guides::{GuideOrder, GuideOrderError};
pub use music_prompts::{MusicPromptError, MusicPromptView};
pub use music_tracks::{
    GeneratedTrack, MusicMark, MusicOffer, MusicTrackError, MusicTrackPlayer, MusicTracksView,
    MusicUnavailable,
};
pub use narrated_parts::{PartChange, PartDraft, PartPlan, PartStep, PartView, PartsView};
pub use narration_import::{MAX_RECORDING_BYTES, Recording};
pub use narrations::{
    NarrationError, NarrationPlayer, NarrationView, PicturesAtStake, PicturesConsent,
    voice_provider_name,
};
pub use navigation::{Destination, LibraryTab, NavEntry, NavSection, SettingsSection, SettingsTab};
pub use network_accounts::NetworkAccountError;
pub use openai_route::ChatGptPlanWriter;
pub use originality::ReuseNotice;
pub use overview::{
    IdeasWaiting, NavCounts, NextAction, NextStep, OverviewView, Posts, StepEstimates, StepKind,
    StepRank, VideoInProgress, VideoListed, VideoPosted, VideoProgress, VideoStanding, next_step,
};
pub use pacing::{PacingBasis, PacingNotice};
pub use packages::{
    FolderOpened, OpenFolderError, PackageChoice, PackageOffer, PackageProblem, package_text,
};
pub use performed_takes::{
    PerformedBlock, PerformedStep, PerformedTakeView, PerformedView, REFUSED as TAKE_REFUSED,
    look_print,
};
pub use persona_looks::{LookError, LookView};
pub use persona_package::PackageError;
pub use personas::{
    PersonaError, PersonaExport, VoiceGroup, VoiceList, VoiceListing, VoiceStatus,
    persona_package_folder,
};
pub use pictures::{PictureCatalog, PictureModelError, PictureOption};
pub use place_catalog::{CatalogPlace, PlaceAnchor, PlaceBlock, PlaceNeed, PlaceState};
pub use placements::{
    AD_FILE, PlacementClip, PlacementError, PlacementReview, PlacementShape,
    placement_job_left_out, placement_job_shapes,
};
pub use plans::{
    CHATGPT_PLAN_ROUTE_ON, OpenAiRouteError, OpenAiRouteView, PlanCheck, PlanCheckResult,
    PlanConnect, PlanConnectResult, PlanConsent, PlanError, PlanRevoke, PlanState, PlanStatus,
};
pub use pointers::{
    OfferKind, PointerError, PointerMove, PointerOffer, PointerTarget, PointerView,
};
pub use pose_screen::{
    PoseCard, PoseDrawnWith, PoseFaces, PoseMark, PosePlace, PoseScreen, PoseTalk, PoseView,
    PoseWork, TALK, TALK_STEP, nearest_mouth,
};
pub use pose_sheets::{PoseDrawError, PoseStep};
pub use posting::{
    MadePost, NetworkLimit, PlannedHighlight, PlannedPost, PostBlock, PostReview, PostingAccount,
    PostingChecks, PostingChoices, PostingDraft, PostingFound, PostingOffer, PostingReview,
    PostingTally, PostingVideo, planned_posts,
};
pub use primary::{ByHand, EntriesLead, Lead, Leads, NoFile, PostStep, Rank, ResearchLead};
pub use product_concepts::{ConceptError, ConceptView};
pub use product_cutouts::{
    CUTOUT_DOWNLOAD_PERMILLE, CutoutError, CutoutGround, CutoutLook, CutoutPictures, CutoutStep,
    CutoutView,
};
pub use product_sheets::{SheetError, SheetRun, SheetView};
pub use production::{ModeEstimate, ProductionView};
pub use products::ProductError;
pub use project_keys::ProjectKeyStatus;
pub use projects::{MoveBlock, ProjectError, ProjectFilter};
pub use provider_keys::{KeyState, KeyTest, KeyTestResult, ProviderKeyError, ProviderKeyStatus};
pub use publications::{
    ChannelMetricsView, ChannelPost, MetricsError, MetricsStatus, OwnerAccess, PostOrder,
    PublicationError, PublishedPost,
};
pub use qa::{start_qa, takes_consent};
pub use readings::{
    ReadingError, ReadingPlan, ReadingStatus, SourceReadingState, SourceTranscript, Untold,
    reading_failure, sound_name,
};
pub use recordings::take_moment;
pub use removal::{ArchivedProject, DeletePreview, DeletedName, Deletion, Removable, RemovalError};
pub use render::{
    CheckFound, RenderChecks, RenderError, RenderReview, RenderSummary, RenderTarget,
    render_job_files,
};
pub use research::{NicheResearchView, NicheResult, NicheRow, ResearchError};
pub use retention::{CutRetention, DropView, PostedRetention};
pub use run_ahead::{
    ExtraLack, PostWhy, RunAheadError, RunCheck, RunChecks, RunEstimate, RunExtra, RunForm,
    RunFound, RunNow, RunOrder, RunPostRow, RunRefusal, RunView, UnseenItem, UnseenList,
};
pub use save_bar::{BarSaid, SaveBar};
pub use scene_chat::{AppliedState, ChatAvailability, ChatLine, SceneChatError, SceneChatView};
pub use scene_guides::{
    GuideOffer, GuideUnavailable, SceneGuideError, SceneGuideView, ShotFixView,
};
pub use scenes::{ReplanLoss, SceneError, ScenesView};
pub use scheduler::{MissedPost, MissedPostError};
pub use schedules::{ScheduleError, ScheduleResult, ScheduleUpdate};
pub use screen_help::{DossierHelp, DossierPage, DossierShown, MetricsHelp, PerformanceHelp};
pub use script_length::{ScriptLength, ScriptPace};
pub use scripts::{ScriptError, ScriptView};
pub use selection::{Step, step_selection};
pub use settings_file::{
    EXTENSION as SETTINGS_FILE_EXTENSION, MIN_PASSWORD_CHARS, PasswordError, SettingsFileError,
    SettingsFileInfo, SettingsPassword,
};
pub use settings_search::{SettingsHit, SettingsOption};
pub use settings_transfer::{
    ImportOutcome, ItemEffect, ItemProblem, OpenedFile, SettingsChoice, SettingsExport,
    SettingsGroup, SettingsItem, SettingsOffer, SettingsOpen, SettingsTransferError,
    inspect_settings_file, settings_file_name,
};
pub use sharing::{ItemSharing, PictureFollowing, SharingError};
pub use sheets::{SHEET_THEMED_PLACES, Sheet};
pub use shortcuts::{SHORTCUTS, Shortcut, ShortcutGroup};
pub use showcase::{Bar, BarsSeen, HeaderTitle, Shot, ShotReady, ShotSize, ShowcasePlace};
pub use soundtracks::{
    SOUNDTRACK_PROMPT_LIMIT, SoundtrackError, SoundtrackImport, SoundtrackPlayer,
};
pub use source_match::SourceMatch;
pub use source_videos::{
    Located, SourceField, SourceVideoError, SourceVideoForm, SourceVideoRow, SourceWorker,
    lookup_message, origin_text,
};
pub use stage_help::{CaptureShown, PublishShown, RenderShown, StageHelp, StagePage};
pub use stage_videos::{Film, FilmOf, StageVideo};
pub use stages::{
    SceneState, Stage, StageNote, StageState, StageStatus, highlight_stages, opening_stage,
    project_stages, scene_states, waiting_scene,
};
pub use style_in_use::{DefaultStyleView, StyleUseError, VideoStyleView};
pub use style_learning::boards::{BoardView, MomentLink, StillView};
pub use style_learning::{
    LearningError, LearningTarget, LearningView, ReferencePlan, ReferenceVideoState,
    ReferenceVideoView, ToAnalyse, excerpt_start,
};
pub use style_screen::{
    LearnBlock, LearnForm, NewStyleStep, StyleHelp, StyleItemAction, StyleShown, StyleTab,
    StylesView, learned_part_holds, oldest_waiting, waiting_fields,
};
pub use style_settings::{
    SettingValue, SuggestionRow, Suggestions, motion_pattern_name, setting_label, suggested_value,
};
pub use take_analysis::{AnalysisStatus, TakeAnalysisView};
pub use take_stands::{TakePart, TakeStand, TestStand, making_held};
pub use templates::{TemplateError, TemplateInUse, default_template};
pub use text_choice::{
    AiChoice, AiChoiceError, OtherProviders, TextResearcher, TextWriter, Writing, main_models,
    model_name, naming, naming_who_failed, working_with, writing_with,
};
pub use themes::{LineStyle, NicheStanding, SUGGESTIONS_PER_RUN, ThemeError, ThemesView};
pub use three_d::{
    LabelDraft, MapDraft, MapDrawn, MapPreview, ModelDraft, ModelFileDraft, ModelImport,
    ModelImportError, NameDraft, PlaceDraft, RouteDraft, ThreeDCue, ThreeDDraft, ThreeDField,
    ThreeDHold, ThreeDHolds, ThreeDNotDrawn, ThreeDProblems, ThreeDSceneError, ThreeDSceneView,
    ThreeDScenesView, ThreeDValue, ThreeDWork, WaterDraft, place_on_map, point_on_map,
};
pub use thumbnails::{
    BackgroundChoice, ThumbnailComposer, ThumbnailEdit, ThumbnailError, ThumbnailView,
};
pub use touches::{HighlightHome, MarkError};
pub use tours::{
    CLIPS, Control, GuideRef, NARRATION, PERFORMANCE, PERSONAS, PRODUCTS, PROJECTS, RESEARCH,
    SCENES, SCRIPT, ScreenTour, Side, Spot, TEMPLATES, THEMES, Tour, TourAnchor, TourError,
    TourMove, TourPlace, TourStep, TourStepView, WELCOME, WhenMissing,
};
pub use updates::{
    AvailableUpdate, CHECK_EVERY, InstallBlock, Installation, UpdateCheck, UpdateCheckResult,
    UpdateError, UpdateFound, UpdateInstall, UpdateLastCheck, UpdateView, current_version,
    install_block_text, this_data_home,
};
pub use uploads::{
    AdUploadChoices, DraftNote, SpecProblem, UploadBlock, UploadChoices, UploadReview,
    UploadReviewError, UploadState, upload_state,
};
pub use variety::{VarietyNotice, VarietyPlace};
pub use video_models::{
    CheckerOption, ClipOption, ModelFrom, TextOption, VideoModelsError, VideoModelsView,
};
pub use video_summary::VideoSummary;
pub use views_chart::{CHART_FROM, ChartPoint, ChartStep, ViewsChart, ViewsReading};
pub use voice_samples::{SampleAudio, SamplePlayer, VoiceSample, VoiceSampleError, VoiceSampling};
pub use waves::{Wave, WaveMaker};
pub use way_out::WayOut;
pub use world::{PictureView, SavedToWorld, WhoAppears, WorldError, WorldItemCard};
pub use youtube_policy::{
    GOOGLE_PERMISSIONS_URL, GOOGLE_PRIVACY_URL, PRIVACY_PAGE, YOUTUBE_TERMS_URL, privacy_policy_url,
};

use crate::clips::ClipHandler;
use crate::connections::ConnectionBook;
use crate::costs::CostBook;
use crate::cut_suggestions::CutSuggestionHandler;
use crate::export::{ExportHandler, MetadataHandler};
use crate::jobs::JobQueue;
use crate::music_prompts::MusicPromptHandler;
use crate::music_tracks::MusicHandler;
use crate::narration_import::NarrationImportHandler;
use crate::narrations::NarrationHandler;
use crate::provider_keys::ProviderKeys;
pub use crate::proxies::MediaTrouble;
use crate::proxies::ProxyHandler;
use crate::publications::MetricsSyncHandler;
use crate::render::RenderHandler;
use crate::research::NicheResearchHandler;
use crate::scenes::SceneHandler;
use crate::scripts::ScriptHandler;
use crate::themes::ThemeHandler;
use crate::tours::TourBook;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

/// The storage ports the app runs on. Each slice that adds a repository adds
/// a field here; tests swap any of them for a fake.
pub struct Repositories {
    pub profiles: Box<dyn ProfileRepository>,
    pub channels: Arc<dyn ChannelRepository>,
    /// The profile's projects, which own its channels.
    pub projects: Arc<dyn ProjectRepository>,
    /// Shared with the job queue's worker threads.
    pub jobs: Arc<dyn JobRepository>,
    /// Niche research results and seeds. Shared with the job queue.
    pub research: Arc<dyn NicheResearchRepository>,
    /// Themes and the video projects they start. Shared with the job queue.
    pub themes: Arc<dyn ThemeRepository>,
    /// Template versions. Shared with the job queue.
    pub templates: Arc<dyn TemplateRepository>,
    /// Scripts and their generations. Shared with the job queue.
    pub scripts: Arc<dyn ScriptRepository>,
    /// The persona library.
    pub personas: Arc<dyn PersonaRepository>,
    /// The products to advertise, with their images and logos.
    pub products: Arc<dyn ProductRepository>,
    /// Ad angles and the briefs of ad projects. Shared with the job
    /// queue.
    pub ads: Arc<dyn AdRepository>,
    /// Each ad's end card design (#281). Shared with the job queue.
    pub end_cards: Arc<dyn bardo_domain::EndCardRepository>,
    /// Each ad's export for ads (#283). Shared with the job queue.
    pub ad_exports: Arc<dyn bardo_domain::AdExportRepository>,
    /// Narrations and their word timings. Shared with the job queue.
    pub narrations: Arc<dyn NarrationRepository>,
    /// Each project's capture and its takes. Shared with the job queue.
    pub captures: Arc<dyn CaptureRepository>,
    /// Files take models read, staged in the user's own storage until
    /// they are deleted. Shared with the job queue.
    pub staging: Arc<dyn StagingRepository>,
    /// Scene plans, their prompts and images. Shared with the job queue.
    pub scene_plans: Arc<dyn ScenePlanRepository>,
    /// Each scene's chat (#368). Shared with the job queue.
    pub scene_chats: Arc<dyn bardo_domain::SceneChatRepository>,
    /// The cuts made in the editor.
    pub timelines: Arc<dyn TimelineRepository>,
    /// Each project's imported media.
    pub media_assets: Arc<dyn MediaAssetRepository>,
    /// Licence records, declared imports and derived links (#439).
    pub media_rights: Arc<dyn bardo_domain::MediaRightsRepository>,
    /// Each dossier's media pool and the media banks' switches (#440).
    /// Shared with the job queue.
    pub media_pool: Arc<dyn bardo_domain::MediaPoolRepository>,
    /// A profile's custom media banks (#443). Shared with the job queue.
    pub custom_banks: Arc<dyn bardo_domain::CustomBankRepository>,
    /// The candidates' thumbnails, kept on this computer for a week.
    /// Shared with the job queue.
    pub pool_thumbnails: Arc<dyn bardo_domain::PoolThumbnails>,
    /// The miniatures of videos and scenes (#400), a cache on this
    /// computer. Shared with background threads.
    pub miniatures: Arc<dyn bardo_domain::Miniatures>,
    /// The media banks' keys. Never the database (ADR-0001). Shared with
    /// the job queue.
    pub bank_keys: Arc<dyn bardo_domain::BankKeys>,
    /// The AI bridges waiting on their cuts (#363). Shared with the job
    /// queue.
    pub bridges: Arc<dyn bardo_domain::BridgeRepository>,
    /// Each project's music prompt. Shared with the job queue.
    pub music_prompts: Arc<dyn MusicPromptRepository>,
    /// Each project's generated music. Shared with the job queue.
    pub music_tracks: Arc<dyn MusicTrackRepository>,
    /// Each project's YouTube thumbnail and drawn backgrounds. Shared with
    /// the job queue.
    pub thumbnails: Arc<dyn ThumbnailRepository>,
    /// Each project's YouTube chapters. Shared with the job queue.
    pub chapters: Arc<dyn ChapterRepository>,
    /// Each channel's network accounts.
    pub network_accounts: Arc<dyn NetworkAccountRepository>,
    /// Each network account's connection state. Never its tokens.
    pub connections: Arc<dyn NetworkConnectionRepository>,
    /// Each project's rendered files. Shared with the job queue.
    pub renders: Arc<dyn RenderRepository>,
    /// Each project's metadata and exports. Shared with the job queue.
    pub exports: Arc<dyn ExportRepository>,
    /// Where export packages are written. Shared with the job queue.
    pub export_files: Arc<dyn ExportFiles>,
    /// Posts made by hand and their metrics. Shared with the job queue.
    pub publications: Arc<dyn PublicationRepository>,
    /// Each project's AI cut suggestions. Shared with the job queue.
    pub cut_suggestions: Arc<dyn CutSuggestionRepository>,
    /// What each localized version was made from. Shared with the job
    /// queue.
    pub localizations: Arc<dyn LocalizationRepository>,
    /// What generations cost, the user's rates and budgets. Shared with
    /// the job queue.
    pub costs: Arc<dyn CostRepository>,
    /// Each video project's media folder. Shared with the job queue.
    pub files: Arc<dyn ProjectFiles>,
    /// The base folder, each project's folder and where each video's media
    /// is (ADR-0047 item 3).
    pub folders: Arc<dyn bardo_domain::FolderRepository>,
    /// Project folders on disk: made, recognized and moved.
    pub project_folders: Arc<dyn bardo_domain::ProjectFolders>,
    /// Archived videos, and what was deleted (issue #336).
    pub removals: Arc<dyn bardo_domain::RemovalRepository>,
    /// The Recycle Bin, where a deleted folder goes.
    pub trash: Arc<dyn bardo_domain::Trash>,
    /// The folders of this computer that decide where media goes.
    pub places: bardo_domain::FolderPlaces,
    /// The world's characters, their pictures and who appears in each
    /// video (issue #337). Shared with the job queue.
    pub world: Arc<dyn bardo_domain::WorldRepository>,
    /// The World's pictures composed scenes show, and what went out with
    /// them (#825).
    pub shown_pictures: Arc<dyn bardo_domain::ShownPictureRepository>,
    /// What projects share of their library items, and the linked copies
    /// that follow them (#340).
    pub sharing: Arc<dyn bardo_domain::SharingRepository>,
    /// The learned styles (#382).
    pub styles: Arc<dyn bardo_domain::LearnedStyleRepository>,
    /// The reference videos learned styles were learned from (#384).
    pub reference_videos: Arc<dyn bardo_domain::ReferenceVideoRepository>,
    /// The source videos highlights are taken from (#705).
    pub source_videos: Arc<dyn bardo_domain::SourceVideoRepository>,
    /// What is read of their files (#706). Shared with the job queue.
    pub readings: Arc<dyn bardo_domain::ReadingRepository>,
    /// The files of the footage videos hold (#477).
    pub footage: Arc<dyn bardo_domain::FootageRepository>,
    pub highlights: Arc<dyn bardo_domain::HighlightRepository>,
    /// What the videos that are highlights are cut from (#708).
    pub highlight_pieces: Arc<dyn bardo_domain::HighlightPieceRepository>,
    /// Excerpts for commentary (#479). Shared with the job queue.
    pub commentary_excerpts: Arc<dyn bardo_domain::CommentaryExcerptRepository>,
    /// What a narrator says around a highlight (#715).
    pub narrated_parts: Arc<dyn bardo_domain::NarratedPartRepository>,
    pub caption_translations: Arc<dyn bardo_domain::CaptionTranslationRepository>,
    pub highlight_videos: Arc<dyn bardo_domain::HighlightVideoRepository>,
    /// Batches of highlights and their options (#711).
    pub highlight_makings: Arc<dyn bardo_domain::HighlightMakingRepository>,
    /// Runs ahead, their steps and what they left unseen (#506).
    pub runs_ahead: Arc<dyn bardo_domain::RunAheadRepository>,
    /// Music kept to lay under highlights (#714).
    pub soundtracks: Arc<dyn bardo_domain::SoundtrackRepository>,
    /// The words highlights leave out and cover, and each channel's mark
    /// (#713).
    pub word_lists: Arc<dyn bardo_domain::WordListRepository>,
    pub channel_marks: Arc<dyn bardo_domain::ChannelMarkRepository>,
    /// Each video's dossier (#435). Shared with the job queue.
    pub dossiers: Arc<dyn bardo_domain::DossierRepository>,
    /// The AI reviews of what was made (#789). Shared with the job queue.
    pub reviews: Arc<dyn bardo_domain::ContentReviewRepository>,
    /// The files staged at a provider and not yet seen removed (#384).
    pub provider_files: Arc<dyn bardo_domain::ProviderFileRepository>,
    /// Ask Bardo's saved questions (#421). Shared with the job queue.
    pub help: Arc<dyn bardo_domain::HelpRepository>,
    /// The world's picture files. Shared with the job queue.
    pub world_files: Arc<dyn bardo_domain::WorldFiles>,
    /// Project packages written, read and brought in (#342). Shared with
    /// the job queue.
    pub packages: Arc<dyn bardo_domain::ProjectPackages>,
    /// Voice samples heard on the Personas screen, kept on this machine.
    pub voice_samples: Arc<dyn VoiceSampleStore>,
    /// Provider keys. Never the database (ADR-0001). Shared with jobs that
    /// call providers.
    pub secrets: Arc<dyn SecretStore>,
    /// Which projects keep their own keys (#343); the keys are in
    /// `secrets`. Shared with jobs that call providers.
    pub project_keys: Arc<dyn bardo_domain::ProjectKeyRepository>,
    /// Network app credentials and OAuth tokens. Never the database
    /// (ADR-0008).
    pub connection_secrets: Arc<dyn ConnectionSecrets>,
    /// How far the profile got in each guided tour.
    pub tours: Box<dyn TourProgressRepository>,
    /// Where the background agent is registered with the system (Task
    /// Scheduler on Windows).
    pub agent_task: Arc<dyn AgentTask>,
    /// Backups of the database and the project folders, and restores.
    /// Shared with the job queue.
    pub backups: Arc<dyn BackupStore>,
    /// Downloaded updates' installers. Shared with the job queue.
    pub installers: Arc<dyn InstallerStore>,
    /// The cutout model (#300), downloaded on first use. Shared with the
    /// job queue.
    pub models: Arc<dyn InstallerStore>,
    /// Starts an update's installer.
    pub installer_runner: Arc<dyn InstallerRunner>,
    /// Deletes stored YouTube data (ADR-0012). Shared with background
    /// work.
    pub youtube_data: Arc<dyn YouTubeDataStore>,
}

impl Repositories {
    /// Every data port served by one SQLite database, keys by `secrets`,
    /// app credentials and tokens by `connection_secrets`, media banks'
    /// keys by `bank_keys`, media by `files`,
    /// export packages by `export_files`, voice samples by `voice_samples`
    /// and backups by the folders at `paths`.
    /// Bardo's storage on this computer: each video's media where the
    /// database says (its project's folder), else in the old projects
    /// folder of `paths`.
    pub fn local(
        db: Database,
        secrets: Box<dyn SecretStore>,
        connection_secrets: Box<dyn ConnectionSecrets>,
        bank_keys: Box<dyn bardo_domain::BankKeys>,
        export_files: Box<dyn ExportFiles>,
        voice_samples: Box<dyn VoiceSampleStore>,
        paths: DataPaths,
    ) -> Self {
        let db = Arc::new(db);
        let local = paths.local.clone();
        let places =
            bardo_storage::folder_places(bardo_storage::data_home(), paths.projects.clone());
        let files: Arc<dyn ProjectFiles> =
            Arc::new(bardo_storage::LocalProjectFiles::with_folders(
                paths.projects.clone(),
                Arc::clone(&db) as _,
            ));
        Self {
            export_files: Arc::from(export_files),
            voice_samples: Arc::from(voice_samples),
            connection_secrets: Arc::from(connection_secrets),
            agent_task: Arc::from(bardo_storage::platform_agent_task()),
            installers: Arc::new(LocalInstallers::new(updates_dir(&paths.local))),
            models: Arc::new(LocalInstallers::new(models_dir(&paths.local))),
            installer_runner: Arc::new(ProcessInstallerRunner),
            project_folders: Arc::new(bardo_storage::LocalProjectFolders::new()),
            trash: Arc::new(bardo_storage::SystemTrash),
            backups: Arc::new(LocalBackups::with_places(
                Arc::clone(&db),
                paths,
                places.clone(),
            )),
            places,
            world_files: Arc::new(bardo_storage::LocalWorldFiles),
            pool_thumbnails: Arc::new(bardo_storage::LocalPoolThumbnails::new(
                bardo_storage::pool_thumbnails_dir(&local),
            )),
            miniatures: Arc::new(bardo_storage::LocalMiniatures::new(
                bardo_storage::miniatures_dir(&local),
            )),
            bank_keys: Arc::from(bank_keys),
            ..Self::shared_with_files(db, Arc::from(secrets), files)
        }
    }

    /// `local` over a database and secret store the caller keeps a handle
    /// to (tests read them directly), with project files in memory.
    pub fn shared(db: Arc<Database>, secrets: Arc<dyn SecretStore>) -> Self {
        Self::shared_with_files(db, secrets, Arc::new(MemoryProjectFiles::default()))
    }

    /// `shared` with the project files the caller chose, and export
    /// packages, voice samples, app credentials, tokens, backups and
    /// update installers in memory.
    pub fn shared_with_files(
        db: Arc<Database>,
        secrets: Arc<dyn SecretStore>,
        files: Arc<dyn ProjectFiles>,
    ) -> Self {
        Self {
            profiles: Box::new(Arc::clone(&db)),
            channels: Arc::clone(&db) as _,
            projects: Arc::clone(&db) as _,
            jobs: Arc::clone(&db) as Arc<dyn JobRepository>,
            themes: Arc::clone(&db) as _,
            templates: Arc::clone(&db) as _,
            scripts: Arc::clone(&db) as _,
            personas: Arc::clone(&db) as _,
            products: Arc::clone(&db) as _,
            ads: Arc::clone(&db) as _,
            end_cards: Arc::clone(&db) as _,
            ad_exports: Arc::clone(&db) as _,
            narrations: Arc::clone(&db) as _,
            captures: Arc::clone(&db) as _,
            staging: Arc::clone(&db) as _,
            scene_plans: Arc::clone(&db) as _,
            scene_chats: Arc::clone(&db) as _,
            timelines: Arc::clone(&db) as _,
            media_assets: Arc::clone(&db) as _,
            media_rights: Arc::clone(&db) as _,
            media_pool: Arc::clone(&db) as _,
            custom_banks: Arc::clone(&db) as _,
            pool_thumbnails: Arc::new(bardo_storage::MemoryPoolThumbnails::default()),
            miniatures: Arc::new(bardo_storage::MemoryMiniatures::default()),
            bank_keys: Arc::new(MemorySecretStore::default()),
            bridges: Arc::clone(&db) as _,
            music_prompts: Arc::clone(&db) as _,
            music_tracks: Arc::clone(&db) as _,
            thumbnails: Arc::clone(&db) as _,
            chapters: Arc::clone(&db) as _,
            network_accounts: Arc::clone(&db) as _,
            connections: Arc::clone(&db) as _,
            renders: Arc::clone(&db) as _,
            exports: Arc::clone(&db) as _,
            export_files: Arc::new(MemoryExportFiles::default()),
            publications: Arc::clone(&db) as _,
            cut_suggestions: Arc::clone(&db) as _,
            localizations: Arc::clone(&db) as _,
            costs: Arc::clone(&db) as _,
            tours: Box::new(Arc::clone(&db)),
            youtube_data: Arc::clone(&db) as _,
            folders: Arc::clone(&db) as _,
            project_folders: bardo_storage::MemoryProjectFolders::for_database(&db),
            removals: Arc::clone(&db) as _,
            trash: Arc::new(bardo_storage::MemoryTrash::default()),
            world: Arc::clone(&db) as _,
            shown_pictures: Arc::clone(&db) as _,
            sharing: Arc::clone(&db) as _,
            styles: Arc::clone(&db) as _,
            reference_videos: Arc::clone(&db) as _,
            source_videos: Arc::clone(&db) as _,
            readings: Arc::clone(&db) as _,
            footage: Arc::clone(&db) as _,
            highlights: Arc::clone(&db) as _,
            highlight_pieces: Arc::clone(&db) as _,
            commentary_excerpts: Arc::clone(&db) as _,
            narrated_parts: Arc::clone(&db) as _,
            caption_translations: Arc::clone(&db) as _,
            highlight_videos: Arc::clone(&db) as _,
            highlight_makings: Arc::clone(&db) as _,
            runs_ahead: Arc::clone(&db) as _,
            soundtracks: Arc::clone(&db) as _,
            word_lists: Arc::clone(&db) as _,
            channel_marks: Arc::clone(&db) as _,
            dossiers: Arc::clone(&db) as _,
            reviews: Arc::clone(&db) as _,
            provider_files: Arc::clone(&db) as _,
            help: Arc::clone(&db) as _,
            packages: Arc::new(bardo_storage::LocalPackages::new(Arc::clone(&db))),
            world_files: Arc::new(bardo_storage::MemoryWorldFiles::default()),
            project_keys: Arc::clone(&db) as _,
            research: db,
            files,
            places: test_places(),
            voice_samples: Arc::new(MemoryVoiceSamples::default()),
            secrets,
            connection_secrets: Arc::new(MemorySecretStore::default()),
            agent_task: Arc::new(bardo_storage::MemoryAgentTask::default()),
            backups: Arc::new(MemoryBackups::default()),
            installers: Arc::new(MemoryInstallers::default()),
            models: Arc::new(MemoryInstallers::default()),
            installer_runner: Arc::new(MemoryInstallerRunner::default()),
        }
    }
}

/// Folders for tests: nothing on this computer's disks is touched, as the
/// project folders are in memory.
pub fn test_places() -> bardo_domain::FolderPlaces {
    use std::path::PathBuf;
    bardo_domain::FolderPlaces {
        documents: Some(PathBuf::from("/test/Documents")),
        home: PathBuf::from("/test"),
        synced: Vec::new(),
        data_home: "Bardo".into(),
        old_media: PathBuf::from("/test/AppData/Bardo/projects"),
    }
}

/// The external services the app calls. Each slice that adds a provider
/// adapter adds a field here; tests swap any of them for a fake.
pub struct Providers {
    pub key_checker: Arc<dyn KeyChecker>,
    /// Niche research (YouTube Data API).
    pub market_data: Arc<dyn MarketData>,
    /// Public statistics of the user's posts (YouTube Data API).
    pub video_stats: Arc<dyn VideoStats>,
    /// Generative text (Claude).
    pub text: Arc<dyn TextGenerator>,
    /// Research on the web (Claude, with the provider's own search and
    /// fetch tools).
    pub researcher: Arc<dyn bardo_domain::WebResearcher>,
    /// Text and research by the providers other than Claude, for the user
    /// to choose (#570, ADR-0061).
    pub others: OtherProviders,
    /// Reads a reference video's pictures and sound (Gemini): every link,
    /// and files unless the user picked OpenAI.
    pub analyst: Arc<dyn bardo_domain::VideoAnalyst>,
    /// Reads a reference video's file on the computer with OpenAI's
    /// GPT-6.3 Astra when the user picks it (#588).
    pub openai_analyst: Arc<dyn bardo_domain::VideoAnalyst>,
    /// Typed decisions, one adapter per engine the user can pick in
    /// Settings (JEV for now). Never empty.
    pub decisions: Vec<Arc<dyn DecisionEngine>>,
    /// The voices the user can pick, one library per provider that holds
    /// voices (#575): the user's ElevenLabs voices, then Gemini's named
    /// voices.
    pub voices: Vec<Arc<dyn VoiceLibrary>>,
    /// Narration and voice samples with ElevenLabs voices.
    pub speech: Arc<dyn SpeechSynthesizer>,
    /// Gemini's voices reading without timings (#575): the app composes
    /// them with the media engine and Gemini Transcribe into narration.
    pub reader: Arc<dyn bardo_domain::VoiceReader>,
    /// The voices' stock previews (ElevenLabs).
    pub previews: Arc<dyn VoicePreviews>,
    /// Word timings of narration the user recorded (ElevenLabs forced
    /// alignment).
    pub aligner: Arc<dyn SpeechAligner>,
    /// The words of a capture's sound, to check it follows the script:
    /// one adapter per provider the user can pick in Settings ›
    /// Transcription (#574), ElevenLabs speech-to-text (the default) first,
    /// then Gemini Transcribe.
    pub transcribers: Vec<Arc<dyn SpeechTranscriber>>,
    /// A capture's speech in the persona's voice (ElevenLabs Voice
    /// Changer).
    pub voice_changer: Arc<dyn VoiceChanger>,
    /// A capture's speech in the user's own voice, cleaned (ElevenLabs
    /// Voice Isolator).
    pub voice_isolator: Arc<dyn VoiceIsolator>,
    /// A highlight said again in another language (ElevenLabs dubbing).
    pub dubber: Arc<dyn bardo_domain::Dubber>,
    /// Pictures: every picture provider's models as one catalog (#573),
    /// Google's Nano Banana models first (the default), then OpenAI's.
    pub images: Arc<dyn ImageGenerator>,
    /// The video's music, one adapter per provider the music step offers
    /// (#574): ElevenLabs Music (the default) first, then Lyria.
    pub music: Vec<Arc<dyn MusicGenerator>>,
    /// Scene clips, one adapter per video provider (Higgsfield, Kling,
    /// Google through the Gemini API, the Higgsfield plan, then BytePlus
    /// ModelArk).
    pub clips: Vec<Arc<dyn ClipGenerator>>,
    /// Performed takes, one adapter per provider with take models
    /// (Higgsfield, BytePlus ModelArk).
    pub takes: Vec<Arc<dyn bardo_domain::TakeGenerator>>,
    /// The local audio device, for playback.
    pub audio: Arc<dyn AudioOutput>,
    /// The bundled ffmpeg: proxies, waveforms and the editor's preview.
    pub media: Arc<dyn MediaEngine>,
    /// Sign-in per network that has one (ADR-0008): YouTube for now.
    pub sign_ins: Vec<Arc<dyn NetworkSignIn>>,
    /// Sign-in per plan Bardo spends instead of a key (ADR-0028): the
    /// Higgsfield plan. The same adapter makes its clips.
    pub plans: Vec<Arc<dyn PlanSignIn>>,
    /// The user's own Claude Code, for the Claude plan (ADR-0060).
    pub claude_code: Arc<dyn bardo_domain::ClaudeCode>,
    /// The user's own Antigravity command line, for the Google AI plan
    /// (#577, ADR-0061).
    pub antigravity: Arc<dyn bardo_domain::Antigravity>,
    /// Where the browser comes back after consent: a loopback listener.
    pub consent: Arc<dyn ConsentReceiver>,
    /// Upload per network that has one (ADR-0008): YouTube and Instagram
    /// Reels for now.
    pub uploaders: Vec<Arc<dyn VideoUploader>>,
    /// Owner metrics per network that has them (#79): YouTube Analytics
    /// for now.
    pub analytics: Vec<Arc<dyn OwnerAnalytics>>,
    /// Posts' numbers read through the connected account, per network
    /// that has them (#85): Instagram insights and TikTok's video query.
    pub post_insights: Vec<Arc<dyn InsightsReader>>,
    /// Bardo's own releases, for updates (GitHub Releases).
    pub releases: Arc<dyn ReleaseFeed>,
    /// The face mesh, depth and person mask models that analyze a
    /// capture's takes on the computer (ONNX Runtime).
    pub vision: Arc<dyn VisionModels>,
    /// Cuts a product out of its photo on the computer (#300).
    pub cutter: Arc<dyn bardo_domain::ProductCutter>,
    /// Films custom scenes with the browser the computer has (#741).
    pub filming: FilmRoom,
    /// The user's Blender, which draws 3D scenes (#734).
    pub blender: BlenderRoom,
    /// The elevation tiles the ground of a relief map is made from (#735).
    pub elevation: Arc<dyn bardo_banks::ElevationTiles>,
    /// Says who made the video at a pasted link (#705): the networks'
    /// oEmbed answers.
    pub credit_lookup: Arc<dyn bardo_domain::CreditLookup>,
    /// The built-in media banks (#440), each through the one fetcher.
    pub banks: Vec<Arc<dyn bardo_domain::MediaBank>>,
    /// Makes a custom bank's adapter from its description (#443).
    pub custom_banks: CustomBankMaker,
}

/// The plans Bardo signs in to, in settings order: the Higgsfield plan,
/// and the ChatGPT plan only in a build that turns its route on
/// (`CHATGPT_PLAN_ROUTE_ON`, #571). Off, no ChatGPT plan adapter exists, so
/// nothing can reach OpenAI's sign-in.
fn plan_sign_ins(
    higgsfield_plan: Arc<dyn PlanSignIn>,
    chatgpt_plan_on: bool,
) -> Vec<Arc<dyn PlanSignIn>> {
    let mut plans = vec![higgsfield_plan];
    if chatgpt_plan_on {
        plans.push(Arc::new(bardo_ai::ChatGptPlan::new()));
    }
    plans
}

impl Providers {
    /// The real providers, over HTTPS.
    pub fn live() -> Self {
        let higgsfield_plan = Arc::new(bardo_ai::HiggsfieldPlan::new());
        let fetcher = bardo_banks::Fetcher::https();
        let bank_cache = bardo_storage::data_home()
            .local()
            .ok()
            .map(|local| bardo_storage::bank_cache_dir(&local));
        Self {
            key_checker: Arc::new(bardo_ai::HttpKeyChecker::new()),
            market_data: Arc::new(bardo_ai::YouTubeMarketData::new()),
            video_stats: Arc::new(bardo_ai::YouTubeStats::new()),
            text: Arc::new(bardo_ai::ClaudeTextGenerator::new()),
            researcher: Arc::new(bardo_ai::ClaudeWebResearcher::new()),
            others: OtherProviders::live(),
            analyst: Arc::new(bardo_ai::GeminiVideoAnalyst::new()),
            openai_analyst: Arc::new(bardo_ai::OpenAiVideoAnalyst::new(Arc::new(
                bardo_media::BundledFfmpeg::new(),
            ))),
            decisions: vec![Arc::new(bardo_ai::JevDecisionEngine::new())],
            voices: vec![
                Arc::new(bardo_ai::ElevenLabsVoices::new()),
                Arc::new(bardo_ai::GeminiVoices::new()),
            ],
            speech: Arc::new(bardo_ai::ElevenLabsSpeech::new()),
            reader: Arc::new(bardo_ai::GeminiSpeech::new()),
            previews: Arc::new(bardo_ai::ElevenLabsPreviews::new()),
            aligner: Arc::new(bardo_ai::ElevenLabsAlignment::new()),
            transcribers: vec![
                Arc::new(bardo_ai::ElevenLabsTranscription::new()),
                Arc::new(bardo_ai::GeminiTranscription::new()),
            ],
            voice_changer: Arc::new(bardo_ai::ElevenLabsVoiceChanger::new()),
            voice_isolator: Arc::new(bardo_ai::ElevenLabsVoiceIsolator::new()),
            dubber: Arc::new(bardo_ai::ElevenLabsDubbing::new()),
            images: Arc::new(pictures::PictureCatalog::live()),
            music: vec![
                Arc::new(bardo_ai::ElevenLabsMusic::new()),
                Arc::new(bardo_ai::LyriaMusic::new()),
            ],
            clips: vec![
                Arc::new(bardo_ai::HiggsfieldClips::new()),
                Arc::new(bardo_ai::KlingClips::new()),
                Arc::new(bardo_ai::GoogleClips::new()),
                Arc::clone(&higgsfield_plan) as _,
                // Last, and never moved first by its key (`clip_models`):
                // a BytePlus key saved for performed takes never makes its
                // models a channel's default (#679).
                Arc::new(bardo_ai::BytePlusClips::new()),
            ],
            takes: vec![
                Arc::new(bardo_ai::HiggsfieldTakes::new()),
                Arc::new(bardo_ai::BytePlusTakes::new()),
                Arc::new(bardo_ai::KlingTakes::new()),
            ],
            audio: Arc::new(bardo_media::DeviceAudio::default()),
            media: Arc::new(bardo_media::BundledFfmpeg::new()),
            sign_ins: vec![
                Arc::new(bardo_publish::YouTubeSignIn::new()),
                Arc::new(bardo_publish::TikTokSignIn::new()),
                Arc::new(bardo_publish::InstagramSignIn::new()),
                Arc::new(bardo_publish::XSignIn::new()),
            ],
            plans: plan_sign_ins(higgsfield_plan, CHATGPT_PLAN_ROUTE_ON),
            claude_code: Arc::new(bardo_ai::LocalClaudeCode::new(
                bardo_storage::data_home()
                    .local()
                    .map(|local| local.join("claude-plan"))
                    .unwrap_or_else(|_| std::env::temp_dir().join("bardo-claude-plan")),
            )),
            antigravity: Arc::new(bardo_ai::LocalAntigravity::new(
                bardo_storage::data_home()
                    .local()
                    .map(|local| local.join("google-plan"))
                    .unwrap_or_else(|_| std::env::temp_dir().join("bardo-google-plan")),
                bardo_ai::LocalAntigravity::home(),
            )),
            consent: Arc::new(bardo_publish::LoopbackReceiver),
            uploaders: vec![
                Arc::new(bardo_publish::YouTubeUploader::new()),
                Arc::new(bardo_publish::InstagramUploader::new()),
                Arc::new(bardo_publish::TikTokUploader::new()),
                Arc::new(bardo_publish::XUploader::new()),
            ],
            analytics: vec![Arc::new(bardo_publish::YouTubeAnalytics::new())],
            post_insights: vec![
                Arc::new(bardo_publish::InstagramInsights::new()),
                Arc::new(bardo_publish::TikTokInsights::new()),
            ],
            releases: Arc::new(live_releases()),
            vision: Arc::new(bardo_vision::OnnxVision::installed()),
            cutter: Arc::new(bardo_vision::OnnxCutter::new()),
            filming: FilmRoom::live(),
            blender: BlenderRoom::live(),
            elevation: Arc::new(bardo_banks::TerrainTiles::new(&fetcher)),
            credit_lookup: Arc::new(bardo_banks::OEmbed::https()),
            banks: bardo_banks::built_in(&fetcher, bank_cache.clone()),
            custom_banks: Arc::new(move |id, description| {
                Arc::new(bardo_banks::Described::new(
                    &fetcher,
                    id,
                    description,
                    bank_cache.clone(),
                ))
            }),
        }
    }
}

/// GitHub's releases. A debug build reads `BARDO_RELEASES_API` for another
/// API address: a local server, over plain HTTP, that answers with a test
/// release.
fn live_releases() -> bardo_ai::GitHubReleases {
    if cfg!(debug_assertions)
        && let Ok(api) = std::env::var("BARDO_RELEASES_API")
    {
        let timeout = bardo_ai::GitHubReleases::TIMEOUT;
        return bardo_ai::GitHubReleases::with_transports(
            bardo_ai::http::Outgoing::without_proxy(timeout),
            bardo_ai::http::Outgoing::for_downloads(
                timeout,
                bardo_ai::GitHubReleases::DOWNLOAD_TIMEOUT,
            ),
        )
        .at(api);
    }
    bardo_ai::GitHubReleases::new()
}

/// The running app for the local user profile.
pub struct Bardo {
    profiles: Box<dyn ProfileRepository>,
    channels: Arc<dyn ChannelRepository>,
    projects: Arc<dyn ProjectRepository>,
    research: Arc<dyn NicheResearchRepository>,
    themes: Arc<dyn ThemeRepository>,
    templates: Arc<dyn TemplateRepository>,
    scripts: Arc<dyn ScriptRepository>,
    personas: Arc<dyn PersonaRepository>,
    /// The learned styles (#382).
    styles: Arc<dyn bardo_domain::LearnedStyleRepository>,
    reference_videos: Arc<dyn bardo_domain::ReferenceVideoRepository>,
    /// The source videos (#705), and who says who made one.
    source_videos: Arc<dyn bardo_domain::SourceVideoRepository>,
    credit_lookup: Arc<dyn bardo_domain::CreditLookup>,
    /// What is read of the source videos' files (#706), and who hears
    /// them.
    readings: Arc<dyn bardo_domain::ReadingRepository>,
    footage: Arc<dyn bardo_domain::FootageRepository>,
    highlights: Arc<dyn bardo_domain::HighlightRepository>,
    highlight_pieces: Arc<dyn bardo_domain::HighlightPieceRepository>,
    commentary_excerpts: Arc<dyn bardo_domain::CommentaryExcerptRepository>,
    narrated_parts: Arc<dyn bardo_domain::NarratedPartRepository>,
    caption_translations: Arc<dyn bardo_domain::CaptionTranslationRepository>,
    highlight_videos: Arc<dyn bardo_domain::HighlightVideoRepository>,
    highlight_makings: Arc<dyn bardo_domain::HighlightMakingRepository>,
    runs_ahead: Arc<dyn bardo_domain::RunAheadRepository>,
    /// Music kept to lay under highlights (#714).
    soundtracks: Arc<dyn bardo_domain::SoundtrackRepository>,
    word_lists: Arc<dyn bardo_domain::WordListRepository>,
    channel_marks: Arc<dyn bardo_domain::ChannelMarkRepository>,
    transcribers: Vec<Arc<dyn SpeechTranscriber>>,
    /// Each video's dossier (#435).
    dossiers: Arc<dyn bardo_domain::DossierRepository>,
    /// The AI reviews of what was made (#789).
    reviews: Arc<dyn bardo_domain::ContentReviewRepository>,
    provider_files: Arc<dyn bardo_domain::ProviderFileRepository>,
    /// Ask Bardo's saved questions (#421).
    help: Arc<dyn bardo_domain::HelpRepository>,
    products: Arc<dyn ProductRepository>,
    /// Reads a product picture's pixels as it comes in (#320).
    composer: Arc<dyn bardo_domain::ShotComposer>,
    /// Cuts products out of their photos (#300), and where its model is
    /// kept.
    cutter: Arc<dyn bardo_domain::ProductCutter>,
    /// What custom scenes are read from and filmed with (#741).
    custom: crate::custom_scenes::CustomStage,
    /// The user's Blender (#734).
    blender: BlenderRoom,
    /// What the jobs of 3D scenes work with (#735).
    three_d: crate::three_d::ThreeDStage,
    /// The jobs looked at for what they left to film.
    filming_watch: crate::custom_scenes::FilmingWatch,
    models: Arc<dyn InstallerStore>,
    /// Whether an analysis or a cut has a local model loaded.
    local_models: product_cutouts::LocalModels,
    ads: Arc<dyn AdRepository>,
    end_cards: Arc<dyn bardo_domain::EndCardRepository>,
    ad_exports: Arc<dyn bardo_domain::AdExportRepository>,
    narrations: Arc<dyn NarrationRepository>,
    captures: Arc<dyn CaptureRepository>,
    staging: Arc<dyn StagingRepository>,
    scene_plans: Arc<dyn ScenePlanRepository>,
    scene_chats: Arc<dyn bardo_domain::SceneChatRepository>,
    timelines: Arc<dyn TimelineRepository>,
    media_assets: Arc<dyn MediaAssetRepository>,
    media_rights: Arc<dyn bardo_domain::MediaRightsRepository>,
    /// Each dossier's media pool and the banks' switches (#440).
    media_pool: Arc<dyn bardo_domain::MediaPoolRepository>,
    pool_thumbnails: Arc<dyn bardo_domain::PoolThumbnails>,
    /// The cache of miniatures (#400).
    miniatures: Arc<dyn bardo_domain::Miniatures>,
    bank_keys: Arc<dyn bardo_domain::BankKeys>,
    /// The media banks, built-in and custom (#443).
    banks: crate::custom_banks::BankBook,
    bridges: Arc<dyn bardo_domain::BridgeRepository>,
    music_prompts: Arc<dyn MusicPromptRepository>,
    music_tracks: Arc<dyn MusicTrackRepository>,
    thumbnails: Arc<dyn ThumbnailRepository>,
    chapters: Arc<dyn ChapterRepository>,
    network_accounts: Arc<dyn NetworkAccountRepository>,
    renders: Arc<dyn RenderRepository>,
    exports: Arc<dyn ExportRepository>,
    export_files: Arc<dyn ExportFiles>,
    publications: Arc<dyn PublicationRepository>,
    cut_suggestions: Arc<dyn CutSuggestionRepository>,
    localizations: Arc<dyn LocalizationRepository>,
    cost_book: CostBook,
    files: Arc<dyn ProjectFiles>,
    voice_samples: Arc<dyn VoiceSampleStore>,
    audio: Arc<dyn AudioOutput>,
    /// Who reads with each provider's voices (#575).
    speech: speakers::Speakers,
    music: Vec<Arc<dyn MusicGenerator>>,
    previews: Arc<dyn VoicePreviews>,
    samples_in_flight: Arc<voice_samples::SamplesInFlight>,
    media: Arc<dyn MediaEngine>,
    researcher: Arc<dyn bardo_domain::WebResearcher>,
    analyst: Arc<dyn bardo_domain::VideoAnalyst>,
    openai_analyst: Arc<dyn bardo_domain::VideoAnalyst>,
    market_data: Arc<dyn MarketData>,
    voices: Vec<Arc<dyn VoiceLibrary>>,
    clips: Vec<Arc<dyn ClipGenerator>>,
    takes: Vec<Arc<dyn bardo_domain::TakeGenerator>>,
    decision_engines: decision_engines::DecisionEngines,
    uploaders: Vec<Arc<dyn VideoUploader>>,
    /// What the network's specs (a Reel's, TikTok's) found in each
    /// render, by render and size.
    spec_checks: std::sync::Mutex<
        std::collections::HashMap<(bardo_domain::RenderId, u64), Vec<uploads::SpecProblem>>,
    >,
    /// The cut a run ahead waits to have checked before it renders it.
    run_checking: std::sync::Mutex<run_ahead::RunChecking>,
    /// The last voice listing of this session, for the voice picker.
    voice_list: Option<VoiceList>,
    voice_keys: u32,
    jobs: JobQueue,
    provider_keys: ProviderKeys,
    connection_book: ConnectionBook,
    plan_book: plans::PlanBook,
    /// The user's Claude Code (ADR-0060), and its card in this session.
    claude_code: Arc<dyn bardo_domain::ClaudeCode>,
    claude_plan: claude_plan::ClaudePlanCard,
    /// The user's Antigravity command line (#577), and its card in this
    /// session.
    antigravity: Arc<dyn bardo_domain::Antigravity>,
    google_plan: google_plan::GooglePlanCard,
    /// Which way Claude text goes, shared with the jobs (#548).
    claude_route: claude_route::ClaudeRouteHandle,
    /// The picture model in force, shared with the jobs (#573).
    pictures: pictures::PictureChoice,
    /// What each video is made with (#607).
    video_choices: video_models::ModelsOfVideos,
    tours: TourBook,
    profile: UserProfile,
    catalog: Catalog,
    /// The user guide in the interface language.
    guide: Guide,
    /// The system's time zone, which publish times are typed and shown in.
    /// Read once at start: a zone changed while Bardo runs applies after a
    /// restart.
    zone: Zone,
    /// Which process this is: Bardo's window or the background agent.
    role: RunnerRole,
    /// Where the background agent is registered with the system.
    agent_task: Arc<dyn AgentTask>,
    /// The program the agent's task runs: this one.
    agent_program: std::path::PathBuf,
    backups: Arc<dyn BackupStore>,
    /// Set once a restore is unpacked: Bardo restarts to apply it.
    restart_needed: Arc<std::sync::atomic::AtomicBool>,
    /// Checks for, downloads and installs newer releases.
    updates: updates::UpdateBook,
    /// Bringing settings in from a file, offered over the screens.
    settings_offer: Option<settings_transfer::SettingsOffer>,
    /// The base folder, project folders and the media move.
    folder_book: folders::FolderBook,
    /// The world's characters and their pictures (issue #337).
    world_book: world::WorldBook,
    /// The video whose settings popup is open over its screen (#366).
    video_settings_open: Option<bardo_domain::VideoProjectId>,
    /// The motion guide renderers on this computer (#622, #624): the same
    /// ones the guide job draws with.
    guide_renderers: crate::motion_guides::GuideRenderers,
}

impl Bardo {
    /// Loads the local profile, creating it on first start (no login), gives
    /// a profile without personas the default ones, and starts the job
    /// queue, resuming jobs the last session left running.
    /// `system_locale` (e.g. `pt-BR`) picks the language of a new profile.
    pub fn start(
        repositories: Repositories,
        providers: Providers,
        system_locale: Option<&str>,
    ) -> Result<Self, AppError> {
        Self::start_with(
            repositories,
            providers,
            system_locale,
            JobSettings::default(),
        )
    }

    /// `start` with explicit job queue settings.
    pub fn start_with(
        repositories: Repositories,
        providers: Providers,
        system_locale: Option<&str>,
        job_settings: JobSettings,
    ) -> Result<Self, AppError> {
        Self::open(
            repositories,
            providers,
            system_locale,
            job_settings,
            RunnerRole::App,
        )
    }

    /// Opens Bardo as `role`. The background agent (`agent`) opens the
    /// profile the app made and runs only scheduled uploads.
    fn open(
        repositories: Repositories,
        mut providers: Providers,
        system_locale: Option<&str>,
        job_settings: JobSettings,
        role: RunnerRole,
    ) -> Result<Self, AppError> {
        let Repositories {
            profiles,
            channels,
            projects,
            jobs,
            research,
            themes,
            templates,
            scripts,
            personas,
            styles,
            reference_videos,
            source_videos,
            readings,
            footage,
            highlights,
            highlight_pieces,
            commentary_excerpts,
            narrated_parts,
            caption_translations,
            highlight_videos,
            highlight_makings,
            runs_ahead,
            soundtracks,
            word_lists,
            channel_marks,
            dossiers,
            reviews,
            provider_files,
            help,
            products,
            ads,
            end_cards,
            ad_exports,
            narrations,
            captures,
            staging,
            scene_plans,
            scene_chats,
            timelines,
            media_assets,
            media_rights,
            media_pool,
            custom_banks,
            pool_thumbnails,
            miniatures,
            bank_keys,
            bridges,
            music_prompts,
            music_tracks,
            thumbnails,
            chapters,
            network_accounts,
            connections,
            renders,
            exports,
            export_files,
            publications,
            cut_suggestions,
            localizations,
            costs,
            files,
            folders,
            project_folders,
            removals,
            trash,
            places,
            world,
            shown_pictures,
            sharing,
            world_files,
            packages,
            voice_samples,
            secrets,
            connection_secrets,
            tours,
            agent_task,
            backups,
            installers,
            models,
            installer_runner,
            youtube_data,
            project_keys,
        } = repositories;
        // Handlers read keys through the ring: a job's own project's key
        // when it has one, else the app's (#343). Settings keep the store.
        let store = secrets;
        // Which way Claude text goes (#548): set from the profile below.
        let claude_route = claude_route::ClaudeRouteHandle::default();
        let secrets: Arc<dyn SecretStore> = Arc::new(crate::project_keys::KeyRing::new(
            Arc::clone(&store),
            Arc::clone(&project_keys),
            claude_route.clone(),
        ));
        let (profile, first_start) = match profiles.load_default()? {
            Some(profile) => (profile, false),
            None => {
                let profile = UserProfile::new(language_for_locale(system_locale));
                profiles.save(&profile)?;
                (profile, true)
            }
        };
        // Read before any handler: a scene job asks it whether a folder is
        // there before letting a file go (#348).
        let folder_book = folders::FolderBook::new(
            profile.id,
            Arc::clone(&folders),
            project_folders,
            places.clone(),
            Arc::clone(&projects),
            Arc::clone(&channels),
            removals,
            trash,
            packages,
        );
        let claude_card = claude_plan::ClaudePlanCard::new(providers.claude_code.as_ref());
        let google_card = google_plan::GooglePlanCard::new(providers.antigravity.as_ref());
        claude_route.set_first(profile.claude_route);
        claude_route.set_switches(profile.claude_switches);
        // The OpenAI route (#572): read only while the ChatGPT plan is
        // offered; without it OpenAI's text uses the key.
        claude_route.set_openai_first(profile.openai_route);
        claude_route.set_openai_switches(profile.openai_switches);
        claude_route.set_plan_on_its_own(profile.chatgpt_plan_on_its_own);
        // The Google route (#578): the plan writes only with the terms
        // ticked, through the program in use.
        claude_route.google.set_first(profile.google_route);
        claude_route.google.set_switches(profile.google_switches);
        claude_route
            .google
            .set_terms(profile.google_plan_terms_at.is_some());
        claude_route.google.set_program(
            profile
                .antigravity_path
                .clone()
                .or_else(|| google_card.first_found()),
        );
        claude_route.set_program(
            profile
                .claude_code_path
                .clone()
                .or_else(|| claude_card.first_found()),
        );
        // Every feature writes through the route; research on the web
        // stays on the key whatever the route (#550, ADR-0060 §1).
        claude_route.choice.set(text_choice::AiChoice::of(&profile));
        providers.text = Arc::new(claude_route::RoutedText {
            api: Arc::clone(&providers.text),
            claude: Arc::clone(&providers.claude_code),
            agy: Arc::clone(&providers.antigravity),
            route: claude_route.clone(),
            others: providers.others.clone(),
            keys: Arc::clone(&secrets),
            owner: profile.id,
        });
        providers.researcher = Arc::new(claude_route::KeyOnlyResearch {
            api: Arc::clone(&providers.researcher),
            route: claude_route.clone(),
            others: providers.others.clone(),
            keys: Arc::clone(&secrets),
            owner: profile.id,
        });
        if role == RunnerRole::App && personas.list(profile.id)?.is_empty() {
            personas.insert_all(&Persona::defaults(profile.id))?;
        }
        // When this session opened: a due time before it passed while Bardo
        // was closed. The other process (the app or the agent) still up
        // counts as open since it started.
        let now = bardo_domain::now();
        let others = jobs.runners(now.checked_sub(RUNNER_ALIVE).unwrap_or(now))?;
        let opened_at = running_since(now, &others);
        let mut catalog = Catalog::load(profile.ui_language);
        catalog.set_who_works(profile.text_provider, profile.research_provider);
        let guide = Guide::load(profile.ui_language);
        let tours = TourBook::load(profile.id, tours);
        let redactor = Redactor::new();
        // The media banks' keys are masked from the first log line on too.
        for bank in bardo_domain::BankCode::ALL {
            if let Ok(Some(key)) = bank_keys.bank_key(profile.id, bank) {
                redactor.add_parts(&[key.expose()]);
            }
        }
        let bank_book = crate::custom_banks::BankBook::new(
            profile.id,
            providers.banks.clone(),
            custom_banks,
            Arc::clone(&providers.custom_banks),
        );
        let cost_book = CostBook {
            owner: profile.id,
            costs,
            themes: Arc::clone(&themes),
            in_flight: Arc::default(),
            spent: Arc::default(),
            route: claude_route.clone(),
        };
        // What a switch to the key passes first (#549). Its book has a
        // route of its own, so the route does not hold itself.
        claude_route.set_key_may_pay({
            let book = CostBook {
                route: claude_route::ClaudeRouteHandle::default(),
                ..cost_book.clone()
            };
            Arc::new(move |provider, model, request| book.key_may_pay(provider, model, request))
        });
        let research_handler = NicheResearchHandler {
            owner: profile.id,
            research: Arc::clone(&research),
            market_data: Arc::clone(&providers.market_data),
            secrets: Arc::clone(&secrets),
        };
        let decision_engines = decision_engines::DecisionEngines::new(providers.decisions);
        let theme_handler = ThemeHandler {
            owner: profile.id,
            themes: Arc::clone(&themes),
            text: Arc::clone(&providers.text),
            engines: decision_engines.clone(),
            secrets: Arc::clone(&secrets),
            costs: cost_book.clone(),
        };
        let ad_angle_handler = crate::ad_angles::AdAngleHandler {
            owner: profile.id,
            ads: Arc::clone(&ads),
            products: Arc::clone(&products),
            channels: Arc::clone(&channels),
            text: Arc::clone(&providers.text),
            engines: decision_engines.clone(),
            secrets: Arc::clone(&secrets),
            costs: cost_book.clone(),
        };
        let script_handler = ScriptHandler {
            owner: profile.id,
            scripts: Arc::clone(&scripts),
            ads: Arc::clone(&ads),
            dossiers: Arc::clone(&dossiers),
            reviews: Arc::clone(&reviews),
            exports: Arc::clone(&exports),
            text: Arc::clone(&providers.text),
            secrets: Arc::clone(&secrets),
            costs: cost_book.clone(),
        };
        let video_choices = video_models::ModelsOfVideos {
            choice: claude_route.choice.clone(),
            themes: Arc::clone(&themes),
            channels: Arc::clone(&channels),
        };
        let review_handler = content_review::ReviewHandler {
            owner: profile.id,
            reviews: Arc::clone(&reviews),
            scripts: Arc::clone(&scripts),
            plans: Arc::clone(&scene_plans),
            bridges: Arc::clone(&bridges),
            media: Arc::clone(&providers.media),
            files: Arc::clone(&files),
            folders: Arc::clone(&folder_book.watch),
            dossiers: Arc::clone(&dossiers),
            runs_ahead: Arc::clone(&runs_ahead),
            narrations: Arc::clone(&narrations),
            transcribers: providers.transcribers.clone(),
            exports: Arc::clone(&exports),
            models: video_choices.clone(),
            text: Arc::clone(&providers.text),
            secrets: Arc::clone(&secrets),
            costs: cost_book.clone(),
        };
        let localization_handler = crate::localization::LocalizationHandler {
            owner: profile.id,
            themes: Arc::clone(&themes),
            channels: Arc::clone(&channels),
            scripts: Arc::clone(&scripts),
            narrations: Arc::clone(&narrations),
            plans: Arc::clone(&scene_plans),
            timelines: Arc::clone(&timelines),
            media: Arc::clone(&media_assets),
            rights: Arc::clone(&media_rights),
            excerpts: Arc::clone(&commentary_excerpts),
            pool: Arc::clone(&media_pool),
            tracks: Arc::clone(&music_tracks),
            localizations: Arc::clone(&localizations),
            styles: Arc::clone(&styles),
            dossiers: Arc::clone(&dossiers),
            runs_ahead: Arc::clone(&runs_ahead),
            reviews: Arc::clone(&reviews),
            files: Arc::clone(&files),
            text: Arc::clone(&providers.text),
            secrets: Arc::clone(&secrets),
            costs: cost_book.clone(),
        };
        // Google's voices need Gemini Transcribe to time them.
        let narrators: Vec<Arc<dyn SpeechSynthesizer>> = vec![Arc::clone(&providers.speech)];
        let heard = providers
            .transcribers
            .iter()
            .find(|transcriber| transcriber.provider() == providers.reader.provider())
            .map(|transcriber| {
                Arc::new(speakers::GoogleNarration {
                    reader: Arc::clone(&providers.reader),
                    media: Arc::clone(&providers.media),
                    transcriber: Some(Arc::clone(transcriber)),
                })
            });
        let samplers: Vec<Arc<dyn SpeechSynthesizer>> = vec![
            Arc::clone(&providers.speech),
            Arc::new(speakers::GoogleNarration {
                reader: Arc::clone(&providers.reader),
                media: Arc::clone(&providers.media),
                transcriber: None,
            }),
        ];
        let speakers = speakers::Speakers::new(narrators, heard, samplers);
        let narration_handler = NarrationHandler {
            owner: profile.id,
            narrations: Arc::clone(&narrations),
            captures: Arc::clone(&captures),
            staging: Arc::clone(&staging),
            files: Arc::clone(&files),
            speech: speakers.clone(),
            secrets: Arc::clone(&secrets),
            costs: cost_book.clone(),
        };
        let import_handler = NarrationImportHandler {
            owner: profile.id,
            narrations: Arc::clone(&narrations),
            captures: Arc::clone(&captures),
            staging: Arc::clone(&staging),
            files: Arc::clone(&files),
            aligner: Arc::clone(&providers.aligner),
            secrets: Arc::clone(&secrets),
            costs: cost_book.clone(),
        };
        let capture_handler = crate::captures::CaptureHandler {
            owner: profile.id,
            captures: Arc::clone(&captures),
            narrations: Arc::clone(&narrations),
            files: Arc::clone(&files),
            media: Arc::clone(&providers.media),
            transcribers: providers.transcribers.clone(),
            voice_changer: Arc::clone(&providers.voice_changer),
            voice_isolator: Arc::clone(&providers.voice_isolator),
            aligner: Arc::clone(&providers.aligner),
            secrets: Arc::clone(&secrets),
            costs: cost_book.clone(),
            jobs: Arc::clone(&jobs),
        };
        let reading_handler = Arc::new(crate::readings::ReadingHandler {
            owner: profile.id,
            sources: Arc::clone(&source_videos),
            footage: Arc::clone(&footage),
            assets: Arc::clone(&media_assets),
            files: Arc::clone(&files),
            readings: Arc::clone(&readings),
            media: Arc::clone(&providers.media),
            transcribers: providers.transcribers.clone(),
            secrets: Arc::clone(&secrets),
            costs: cost_book.clone(),
        });
        let making_handler = crate::highlight_videos::MakingHandler {
            owner: profile.id,
            sources: Arc::clone(&source_videos),
            readings: Arc::clone(&reading_handler),
            videos: Arc::clone(&highlight_videos),
            highlights: Arc::clone(&highlights),
            soundtracks: crate::soundtracks::SoundtrackCopier {
                soundtracks: Arc::clone(&soundtracks),
                files: Arc::clone(&files),
                assets: Arc::clone(&media_assets),
                tracks: Arc::clone(&music_tracks),
            },
            cutter: crate::highlight_pieces::PieceCutter {
                media: Arc::clone(&providers.media),
                files: Arc::clone(&files),
                pieces: Arc::clone(&highlight_pieces),
            },
            faces: crate::following::FaceSearch {
                media: Arc::clone(&providers.media),
                files: Arc::clone(&files),
                pieces: Arc::clone(&highlight_pieces),
                vision: Arc::clone(&providers.vision),
            },
        };
        let voice_handler = crate::highlight_voices::VoiceHandler {
            owner: profile.id,
            media: Arc::clone(&providers.media),
            files: Arc::clone(&files),
            pieces: Arc::clone(&highlight_pieces),
            changer: Arc::clone(&providers.voice_changer),
            isolator: Arc::clone(&providers.voice_isolator),
            dubber: Arc::clone(&providers.dubber),
            secrets: Arc::clone(&secrets),
            costs: cost_book.clone(),
        };
        let translation_handler = crate::caption_translations::TranslationHandler {
            owner: profile.id,
            translations: Arc::clone(&caption_translations),
            text: Arc::clone(&providers.text),
            secrets: Arc::clone(&secrets),
            costs: cost_book.clone(),
        };
        let part_handler = crate::narrated_parts::PartHandler {
            owner: profile.id,
            parts: Arc::clone(&narrated_parts),
            files: Arc::clone(&files),
            text: Arc::clone(&providers.text),
            speech: speakers.clone(),
            secrets: Arc::clone(&secrets),
            costs: cost_book.clone(),
        };
        let soundtrack_handler = crate::soundtracks::SoundtrackHandler {
            owner: profile.id,
            soundtracks: Arc::clone(&soundtracks),
            music: providers.music.clone(),
            secrets: Arc::clone(&secrets),
            costs: cost_book.clone(),
        };
        let staged_in_use = crate::style_learning::StagedInUse::default();
        let finding_handler = crate::highlights::FindingHandler {
            owner: profile.id,
            sources: Arc::clone(&source_videos),
            readings: Arc::clone(&readings),
            highlights: Arc::clone(&highlights),
            text: Arc::clone(&providers.text),
            engines: decision_engines.clone(),
            secrets: Arc::clone(&secrets),
            costs: cost_book.clone(),
            media: Arc::clone(&providers.media),
            analyst: Arc::clone(&providers.analyst),
            provider_files: Arc::clone(&provider_files),
            in_use: Arc::clone(&staged_in_use),
        };
        let local_models = product_cutouts::LocalModels::default();
        let analysis_handler = crate::take_analysis::TakeAnalysisHandler {
            owner: profile.id,
            captures: Arc::clone(&captures),
            files: Arc::clone(&files),
            media: Arc::clone(&providers.media),
            vision: Arc::clone(&providers.vision),
            jobs: Arc::clone(&jobs),
            depth_slot: std::sync::Mutex::default(),
            local_models: local_models.clone(),
        };
        let control_handler = crate::control_videos::ControlVideoHandler {
            captures: Arc::clone(&captures),
            files: Arc::clone(&files),
            media: Arc::clone(&providers.media),
            at_work: Default::default(),
        };
        let take_prompt_handler = crate::performed_takes::TakePromptHandler {
            owner: profile.id,
            captures: Arc::clone(&captures),
            files: Arc::clone(&files),
            media: Arc::clone(&providers.media),
            text: Arc::clone(&providers.text),
            secrets: Arc::clone(&secrets),
            costs: cost_book.clone(),
        };
        let performed_handler = crate::performed_takes::PerformedTakeHandler {
            owner: profile.id,
            captures: Arc::clone(&captures),
            projects: Arc::clone(&themes),
            channels: Arc::clone(&channels),
            personas: Arc::clone(&personas),
            files: Arc::clone(&files),
            media: Arc::clone(&providers.media),
            staging: Arc::clone(&staging),
            jobs: Arc::clone(&jobs),
            generators: providers.takes.clone(),
            secrets: Arc::clone(&secrets),
            costs: cost_book.clone(),
        };
        let staging_handler = crate::performed_takes::StagingCleanupHandler {
            owner: profile.id,
            staging: Arc::clone(&staging),
            generators: providers.takes.clone(),
            secrets: Arc::clone(&secrets),
            projects: Arc::clone(&themes),
            channels: Arc::clone(&channels),
            provider_files: Arc::clone(&provider_files),
            analyst: Arc::clone(&providers.analyst),
            staged_in_use: Arc::clone(&staged_in_use),
        };
        let framing_handler = crate::look_framing::LookFramingHandler {
            personas: Arc::clone(&personas),
            media: Arc::clone(&providers.media),
            vision: Arc::clone(&providers.vision),
        };
        let world_book = world::WorldBook {
            world,
            shown: shown_pictures,
            voice: Arc::default(),
            sharing,
            files: world_files,
            projects: Arc::clone(&projects),
            channels: Arc::clone(&channels),
            themes: Arc::clone(&themes),
            styles: Arc::clone(&styles),
            folders: Arc::clone(&folders),
            places: places.clone(),
            owner: profile.id,
            desk: Arc::default(),
        };
        let learning_handler = crate::style_learning::StyleLearningHandler {
            owner: profile.id,
            styles: Arc::clone(&styles),
            videos: Arc::clone(&reference_videos),
            provider_files: Arc::clone(&provider_files),
            analyst: Arc::clone(&providers.analyst),
            openai_analyst: Arc::clone(&providers.openai_analyst),
            text: Arc::clone(&providers.text),
            media: Arc::clone(&providers.media),
            secrets: Arc::clone(&secrets),
            costs: cost_book.clone(),
            in_use: staged_in_use,
            world: world_book.clone(),
        };
        let pictures = pictures::PictureChoice {
            images: Arc::clone(&providers.images),
            choice: claude_route.choice.clone(),
            themes: Arc::clone(&themes),
            channels: Arc::clone(&channels),
        };
        let world_picture_handler = world::WorldPictureHandler {
            owner: profile.id,
            book: world_book.clone(),
            pictures: pictures.clone(),
            secrets: Arc::clone(&secrets),
            costs: cost_book.clone(),
        };
        let pose_sheet_handler = pose_sheets::PoseSheetHandler {
            owner: profile.id,
            book: world_book.clone(),
            pictures: pictures.clone(),
            secrets: Arc::clone(&secrets),
            costs: cost_book.clone(),
        };
        let composer: Arc<dyn bardo_domain::ShotComposer> = Arc::new(bardo_media::ProductShots);
        let scene_handler = SceneHandler {
            owner: profile.id,
            themes: Arc::clone(&themes),
            channels: Arc::clone(&channels),
            media_pool: Arc::clone(&media_pool),
            media_assets: Arc::clone(&media_assets),
            media_rights: Arc::clone(&media_rights),
            dossiers: Arc::clone(&dossiers),
            world: world_book.clone(),
            plans: Arc::clone(&scene_plans),
            narrations: Arc::clone(&narrations),
            files: Arc::clone(&files),
            text: Arc::clone(&providers.text),
            pictures: pictures.clone(),
            media: Arc::clone(&providers.media),
            secrets: Arc::clone(&secrets),
            costs: cost_book.clone(),
            products: Arc::clone(&products),
            composer: Arc::clone(&composer),
            ads: Arc::clone(&ads),
            end_cards: Arc::clone(&end_cards),
            folders: Arc::clone(&folder_book.watch),
        };
        let plan_book = plans::PlanBook::load(
            profile.id,
            Arc::clone(&connection_secrets),
            providers.plans,
            Arc::clone(&providers.consent),
            redactor.clone(),
        );
        // OpenAI's text on the ChatGPT plan (#572), in a build that offers
        // the plan: its writer and the sign-in it writes with.
        if let Some(writer) = &providers.others.chatgpt_plan
            && plan_book
                .sessions()
                .offers(bardo_domain::Provider::ChatGptPlan)
        {
            let _ = claude_route.chatgpt.set(openai_route::ChatGptRoute {
                writer: Arc::clone(writer),
                sessions: plan_book.sessions().clone(),
            });
        }
        let clip_handler = ClipHandler {
            owner: profile.id,
            dossiers: Arc::clone(&dossiers),
            plans: Arc::clone(&scene_plans),
            narrations: Arc::clone(&narrations),
            files: Arc::clone(&files),
            generators: providers.clips.clone(),
            secrets: Arc::clone(&secrets),
            plan_sessions: plan_book.sessions().clone(),
            costs: cost_book.clone(),
            jobs: Arc::clone(&jobs),
            media: Arc::clone(&providers.media),
            media_assets: Arc::clone(&media_assets),
            media_rights: Arc::clone(&media_rights),
            media_pool: Arc::clone(&media_pool),
        };
        let bridge_handler = crate::bridges::BridgeHandler {
            owner: profile.id,
            dossiers: Arc::clone(&dossiers),
            bridges: Arc::clone(&bridges),
            files: Arc::clone(&files),
            media: Arc::clone(&providers.media),
            generators: providers.clips.clone(),
            secrets: Arc::clone(&secrets),
            plan_sessions: plan_book.sessions().clone(),
            costs: cost_book.clone(),
            media_assets: Arc::clone(&media_assets),
            media_rights: Arc::clone(&media_rights),
            media_pool: Arc::clone(&media_pool),
            plans: Arc::clone(&scene_plans),
        };
        let proxy_handler = ProxyHandler {
            files: Arc::clone(&files),
            media: Arc::clone(&providers.media),
            captures: Arc::clone(&captures),
        };
        let depth_maker = still_depths::DepthMaker {
            files: Arc::clone(&files),
            media: Arc::clone(&providers.media),
            vision: Arc::clone(&providers.vision),
            local_models: local_models.clone(),
            turn: Arc::default(),
        };
        let render_handler = RenderHandler {
            depths: depth_maker.clone(),
            owner: profile.id,
            renders: Arc::clone(&renders),
            files: Arc::clone(&files),
            media: Arc::clone(&providers.media),
        };
        let music_prompt_handler = MusicPromptHandler {
            owner: profile.id,
            prompts: Arc::clone(&music_prompts),
            text: Arc::clone(&providers.text),
            secrets: Arc::clone(&secrets),
            costs: cost_book.clone(),
        };
        let music_handler = MusicHandler {
            owner: profile.id,
            tracks: Arc::clone(&music_tracks),
            files: Arc::clone(&files),
            music: providers.music.clone(),
            secrets: Arc::clone(&secrets),
            costs: cost_book.clone(),
        };
        let thumbnail_handler = crate::thumbnails::ThumbnailHandler {
            owner: profile.id,
            dossiers: Arc::clone(&dossiers),
            thumbnails: Arc::clone(&thumbnails),
            files: Arc::clone(&files),
            text: Arc::clone(&providers.text),
            pictures: pictures.clone(),
            secrets: Arc::clone(&secrets),
            costs: cost_book.clone(),
        };
        let look_handler = crate::persona_looks::PersonaLookHandler {
            owner: profile.id,
            personas: Arc::clone(&personas),
            text: Arc::clone(&providers.text),
            pictures: pictures.clone(),
            media: Arc::clone(&providers.media),
            secrets: Arc::clone(&secrets),
            costs: cost_book.clone(),
        };
        let sheet_handler = crate::product_sheets::ProductSheetHandler {
            owner: profile.id,
            products: Arc::clone(&products),
            researcher: Arc::clone(&providers.researcher),
            text: Arc::clone(&providers.text),
            media: Arc::clone(&providers.media),
            secrets: Arc::clone(&secrets),
            costs: cost_book.clone(),
        };
        let scene_chat_handler = crate::scene_chat::SceneChatHandler {
            owner: profile.id,
            plans: Arc::clone(&scene_plans),
            chats: Arc::clone(&scene_chats),
            files: Arc::clone(&files),
            media: Arc::clone(&providers.media),
            text: Arc::clone(&providers.text),
            secrets: Arc::clone(&secrets),
            costs: cost_book.clone(),
        };
        let help_handler = crate::help::HelpQuestionHandler {
            owner: profile.id,
            help: Arc::clone(&help),
            text: Arc::clone(&providers.text),
            secrets: Arc::clone(&secrets),
            costs: cost_book.clone(),
        };
        let dossier_research_handler = crate::dossier_research::DossierResearchHandler {
            owner: profile.id,
            dossiers: Arc::clone(&dossiers),
            themes: Arc::clone(&themes),
            channels: Arc::clone(&channels),
            researcher: Arc::clone(&providers.researcher),
            indexes: providers.others.indexes.clone(),
            text: Arc::clone(&providers.text),
            secrets: Arc::clone(&secrets),
            costs: cost_book.clone(),
        };
        let cutout_handler = product_cutouts::ProductCutoutHandler {
            owner: profile.id,
            products: Arc::clone(&products),
            composer: Arc::clone(&composer),
            cutter: Arc::clone(&providers.cutter),
            models: Arc::clone(&models),
            feed: Arc::clone(&providers.releases),
            local_models: local_models.clone(),
            slot: std::sync::Mutex::default(),
        };
        let concept_handler = crate::product_concepts::ProductConceptHandler {
            owner: profile.id,
            products: Arc::clone(&products),
            composer: Arc::clone(&composer),
            text: Arc::clone(&providers.text),
            pictures: pictures.clone(),
            media: Arc::clone(&providers.media),
            secrets: Arc::clone(&secrets),
            costs: cost_book.clone(),
        };
        let chapters_handler = crate::chapters::ChaptersHandler {
            owner: profile.id,
            chapters: Arc::clone(&chapters),
            narrations: Arc::clone(&narrations),
            text: Arc::clone(&providers.text),
            secrets: Arc::clone(&secrets),
            costs: cost_book.clone(),
        };
        let metadata_handler = MetadataHandler {
            owner: profile.id,
            exports: Arc::clone(&exports),
            ads: Arc::clone(&ads),
            engines: decision_engines.clone(),
            text: Arc::clone(&providers.text),
            secrets: Arc::clone(&secrets),
            costs: cost_book.clone(),
        };
        let placement_handler = crate::placements::PlacementHandler {
            depths: depth_maker.clone(),
            scenes: scene_handler.clone(),
            ad_exports: Arc::clone(&ad_exports),
            export_files: Arc::clone(&export_files),
        };
        let export_handler = ExportHandler {
            owner: profile.id,
            exports: Arc::clone(&exports),
            renders: Arc::clone(&renders),
            files: Arc::clone(&files),
            export_files: Arc::clone(&export_files),
        };
        let connection_book = ConnectionBook::load(
            profile.id,
            connection_secrets,
            connections,
            providers.sign_ins,
            providers.consent,
            redactor.clone(),
            youtube_data,
        );
        let metrics_handler = MetricsSyncHandler {
            owner: profile.id,
            publications: Arc::clone(&publications),
            stats: Arc::clone(&providers.video_stats),
            secrets: Arc::clone(&secrets),
            accounts: Arc::clone(&network_accounts),
            connections: connection_book.connections().clone(),
            uploaders: providers.uploaders.clone(),
            analytics: providers.analytics,
            post_insights: providers.post_insights,
        };
        let cut_handler = CutSuggestionHandler {
            owner: profile.id,
            suggestions: Arc::clone(&cut_suggestions),
            narrations: Arc::clone(&narrations),
            engines: decision_engines.clone(),
            secrets: Arc::clone(&secrets),
            costs: cost_book.clone(),
        };
        let provider_keys = ProviderKeys::load(
            store,
            providers.key_checker,
            redactor.clone(),
            profile.id,
            project_keys,
        );
        let upload_handler = crate::uploads::UploadHandler {
            publications: Arc::clone(&publications),
            accounts: Arc::clone(&network_accounts),
            renders: Arc::clone(&renders),
            files: Arc::clone(&files),
            connections: connection_book.connections().clone(),
            uploaders: providers.uploaders.clone(),
            jobs: Arc::clone(&jobs),
            opened_at,
            costs: cost_book.clone(),
        };
        // Scheduled posts whose time passed while Bardo was closed wait for
        // the user; their jobs must not start first.
        crate::scheduler::mark_missed(&*publications, &*jobs, profile.id, opened_at)?;
        // A restore the last session left under way is not run again on
        // its own.
        crate::backup::end_cut_short_restores(&*jobs, profile.id, role)?;
        let restart_needed = Arc::default();
        let backup_handler = crate::backup::BackupHandler {
            backups: Arc::clone(&backups),
        };
        let restore_handler = crate::backup::RestoreHandler {
            backups: Arc::clone(&backups),
            jobs: Arc::clone(&jobs),
            session: uuid::Uuid::new_v4().to_string(),
            tick: job_settings.tick,
            restart_needed: Arc::clone(&restart_needed),
        };
        let move_media_handler = Self::move_media_handler(
            profile.id,
            &folder_book,
            Arc::clone(&projects),
            Arc::clone(&jobs),
            job_settings.tick,
        );
        let pack_media_handler = Self::pack_media_handler(&folder_book, Arc::clone(&projects));
        let (project_export_handler, project_import_handler) =
            Self::package_handlers(profile.id, &folder_book, Arc::clone(&projects));
        let guide_renderers = crate::motion_guides::GuideRenderers::built_in();
        let program = std::env::current_exe().unwrap_or_default();
        let custom = crate::custom_scenes::CustomStage {
            owner: profile.id,
            themes: Arc::clone(&themes),
            channels: Arc::clone(&channels),
            dossiers: Arc::clone(&dossiers),
            plans: Arc::clone(&scene_plans),
            narrations: Arc::clone(&narrations),
            files: Arc::clone(&files),
            media: Arc::clone(&providers.media),
            room: providers.filming.clone(),
        };
        let blender = providers.blender.clone();
        let three_d = crate::three_d::ThreeDStage {
            themes: Arc::clone(&themes),
            channels: Arc::clone(&channels),
            plans: Arc::clone(&scene_plans),
            narrations: Arc::clone(&narrations),
            files: Arc::clone(&files),
            media: Arc::clone(&providers.media),
            room: blender.clone(),
            tiles: Arc::clone(&providers.elevation),
            saving: Arc::default(),
            blender: Arc::default(),
        };
        let scene_writings = crate::custom_scenes::WritingHandler {
            kind: crate::custom_scenes::CodeKind::Page,
            stage: custom.clone(),
            three_d: three_d.clone(),
            text: Arc::clone(&providers.text),
            secrets: Arc::clone(&secrets),
            costs: cost_book.clone(),
        };
        let three_d_writings = crate::custom_scenes::WritingHandler {
            kind: crate::custom_scenes::CodeKind::Script,
            ..scene_writings.clone()
        };
        let runner = match role {
            RunnerRole::App => crate::jobs::Runner::app(),
            RunnerRole::Agent => crate::agent::runner(Arc::clone(&publications), &others),
        };
        let jobs = JobQueue::start_gated(
            jobs,
            profile.id,
            runner,
            crate::costs::paid_calls_sent_once(
                crate::jobs::built_in_handlers(crate::jobs::BuiltInHandlers {
                    research: research_handler,
                    themes: theme_handler,
                    scripts: script_handler,
                    reviews: review_handler,
                    localizations: localization_handler,
                    narrations: narration_handler,
                    imports: import_handler,
                    captures: capture_handler,
                    analyses: analysis_handler,
                    controls: control_handler,
                    take_prompts: take_prompt_handler,
                    performed: performed_handler,
                    staging: staging_handler,
                    framing: framing_handler,
                    still_depths: still_depths::StillDepthHandler { maker: depth_maker },
                    scenes: scene_handler,
                    clips: clip_handler,
                    bridges: bridge_handler,
                    proxies: proxy_handler,
                    music_prompts: music_prompt_handler,
                    music: music_handler,
                    thumbnails: thumbnail_handler,
                    looks: look_handler,
                    sheets: sheet_handler,
                    learnings: learning_handler,
                    concepts: concept_handler,
                    cutouts: cutout_handler,
                    scene_chats: scene_chat_handler,
                    help: help_handler,
                    dossier_research: dossier_research_handler,
                    ad_angles: ad_angle_handler,
                    chapters: chapters_handler,
                    renders: render_handler,
                    metadata: metadata_handler,
                    exports: export_handler,
                    placements: placement_handler,
                    metrics: metrics_handler,
                    cuts: cut_handler,
                    uploads: upload_handler,
                    backups: backup_handler,
                    restores: restore_handler,
                    updates: crate::updates::UpdateDownloadHandler {
                        feed: Arc::clone(&providers.releases),
                        installers: Arc::clone(&installers),
                    },
                    move_media: move_media_handler,
                    pack_media: pack_media_handler,
                    world_pictures: world_picture_handler,
                    pose_sheets: pose_sheet_handler,
                    project_exports: project_export_handler,
                    project_imports: project_import_handler,
                    media_search: crate::media_pool::MediaSearchHandler {
                        owner: profile.id,
                        themes: Arc::clone(&themes),
                        pool: Arc::clone(&media_pool),
                        thumbnails: Arc::clone(&pool_thumbnails),
                        keys: Arc::clone(&bank_keys),
                        banks: bank_book.clone(),
                    },
                    media_download: crate::media_pool::MediaDownloadHandler {
                        owner: profile.id,
                        pool: Arc::clone(&media_pool),
                        assets: Arc::clone(&media_assets),
                        rights: Arc::clone(&media_rights),
                        files: Arc::clone(&files),
                        media: Arc::clone(&providers.media),
                        keys: Arc::clone(&bank_keys),
                        banks: bank_book.clone(),
                        downloads: std::env::temp_dir().join("Bardo").join("downloads"),
                    },
                    motion_guides: crate::motion_guides::MotionGuideHandler {
                        files: Arc::clone(&files),
                        media: Arc::clone(&providers.media),
                        renderers: guide_renderers.clone(),
                    },
                    scene_guides: crate::scene_guides::SceneGuideHandler {
                        owner: profile.id,
                        plans: Arc::clone(&scene_plans),
                        files: Arc::clone(&files),
                        text: Arc::clone(&providers.text),
                        secrets: Arc::clone(&secrets),
                        costs: cost_book.clone(),
                        drawer: crate::motion_guides::MotionGuideHandler {
                            files: Arc::clone(&files),
                            media: Arc::clone(&providers.media),
                            renderers: guide_renderers.clone(),
                        },
                    },
                    scene_writings,
                    three_d_writings,
                    filmings: crate::custom_scenes::FilmingHandler {
                        stage: custom.clone(),
                    },
                    three_d_drawings: crate::three_d::DrawingHandler {
                        stage: three_d.clone(),
                    },
                    three_d_setups: crate::three_d::SetupHandler {
                        stage: three_d.clone(),
                    },
                    three_d_names: crate::three_d::NamesHandler {
                        stage: three_d.clone(),
                    },
                    media_review: crate::media_review::MediaReviewHandler {
                        owner: profile.id,
                        themes: Arc::clone(&themes),
                        pool: Arc::clone(&media_pool),
                        thumbnails: Arc::clone(&pool_thumbnails),
                        banks: bank_book.clone(),
                        text: Arc::clone(&providers.text),
                        secrets: Arc::clone(&secrets),
                        costs: cost_book.clone(),
                    },
                    readings: reading_handler,
                    highlights: finding_handler,
                    makings: making_handler,
                    voices: voice_handler,
                    narrated_parts: part_handler,
                    caption_translations: translation_handler,
                    soundtracks: soundtrack_handler,
                }),
                &cost_book,
                &video_choices,
            ),
            job_settings,
            redactor,
            Some(Arc::clone(&folder_book.watch) as _),
        )?;
        folder_book.watch.on_change(Box::new(jobs.waker()));
        let filming_watch = crate::custom_scenes::FilmingWatch::opened_on(&jobs.jobs());
        Ok(Self {
            custom,
            three_d,
            blender,
            filming_watch,
            profiles,
            channels,
            projects,
            research,
            themes,
            templates,
            scripts,
            personas,
            styles,
            reference_videos,
            source_videos,
            readings,
            footage,
            highlights,
            highlight_pieces,
            commentary_excerpts,
            narrated_parts,
            caption_translations,
            highlight_videos,
            highlight_makings,
            runs_ahead,
            soundtracks,
            word_lists,
            channel_marks,
            dossiers,
            reviews,
            provider_files,
            help: Arc::clone(&help),
            products,
            composer,
            cutter: providers.cutter,
            models,
            local_models,
            ads,
            end_cards,
            ad_exports,
            narrations,
            captures,
            staging,
            scene_plans,
            scene_chats,
            timelines,
            media_assets,
            media_rights,
            media_pool,
            pool_thumbnails,
            miniatures,
            bank_keys,
            banks: bank_book,
            bridges,
            music_prompts,
            music_tracks,
            thumbnails,
            chapters,
            network_accounts,
            renders,
            exports,
            export_files,
            publications,
            cut_suggestions,
            localizations,
            cost_book,
            files,
            voice_samples,
            audio: providers.audio,
            transcribers: providers.transcribers,
            speech: speakers,
            music: providers.music,
            previews: providers.previews,
            samples_in_flight: Arc::default(),
            media: providers.media,
            researcher: providers.researcher,
            analyst: providers.analyst,
            openai_analyst: providers.openai_analyst,
            credit_lookup: providers.credit_lookup,
            market_data: providers.market_data,
            voices: providers.voices,
            clips: providers.clips,
            takes: providers.takes,
            decision_engines,
            uploaders: providers.uploaders,
            spec_checks: std::sync::Mutex::default(),
            run_checking: std::sync::Mutex::default(),
            voice_list: None,
            voice_keys: 0,
            jobs,
            provider_keys,
            connection_book,
            plan_book,
            claude_plan: claude_card,
            google_plan: google_card,
            antigravity: providers.antigravity,
            claude_route,
            pictures,
            video_choices,
            claude_code: providers.claude_code,
            tours,
            profile,
            catalog,
            guide,
            zone: Zone::new(jiff::tz::TimeZone::system()),
            role,
            agent_task,
            agent_program: program.clone(),
            backups,
            restart_needed,
            updates: updates::UpdateBook::new(
                providers.releases,
                installers,
                installer_runner,
                Installation::here(&program),
            ),
            // A new copy may want another copy's settings.
            settings_offer: (first_start && role == RunnerRole::App)
                .then(settings_transfer::SettingsOffer::default),
            folder_book,
            world_book,
            video_settings_open: None,
            guide_renderers,
        })
        .inspect(|bardo| {
            if bardo.role == RunnerRole::App {
                // The app opens on a project, after the upgrade too.
                let _ = bardo.open_some_project();
                let _ = bardo.prepare_folders();
            }
            bardo.mark_restored_connections();
            bardo.prune_installers();
            bardo.prune_models();
            if bardo.role == RunnerRole::App {
                crate::style_learning::remove_left_copies(bardo_domain::now());
                bardo.queue_staging_cleanup();
                bardo.world_book.sweep_shown();
            }
        })
    }

    /// Masks every key the app knows. Hand it to the log (`logging::init`)
    /// and to anything else that writes text out of the app.
    pub fn redactor(&self) -> Redactor {
        self.provider_keys.redactor().clone()
    }

    pub fn profile(&self) -> &UserProfile {
        &self.profile
    }

    pub fn ui_language(&self) -> UiLanguage {
        self.profile.ui_language
    }

    /// Switches the interface language and remembers it. On failure the
    /// current language stays.
    pub fn set_ui_language(&mut self, language: UiLanguage) -> Result<(), AppError> {
        if language == self.profile.ui_language {
            return Ok(());
        }
        let updated = UserProfile {
            ui_language: language,
            ..self.profile.clone()
        };
        self.profiles.save(&updated)?;
        self.profile = updated;
        self.catalog = Catalog::load(language);
        self.catalog
            .set_who_works(self.profile.text_provider, self.profile.research_provider);
        self.guide = Guide::load(language);
        Ok(())
    }

    /// The user guide in the interface language.
    pub fn guide(&self) -> &Guide {
        &self.guide
    }

    /// How the profile picks its interface theme.
    pub fn ui_theme(&self) -> UiThemePreference {
        self.profile.ui_theme
    }

    /// Changes how the interface theme is picked and remembers it. On
    /// failure the current preference stays.
    pub fn set_ui_theme(&mut self, preference: UiThemePreference) -> Result<(), AppError> {
        if preference == self.profile.ui_theme {
            return Ok(());
        }
        let updated = UserProfile {
            ui_theme: preference,
            ..self.profile.clone()
        };
        self.profiles.save(&updated)?;
        self.profile = updated;
        Ok(())
    }

    /// The interface style the profile's screens are arranged and shaped
    /// in.
    pub fn ui_style(&self) -> UiStyle {
        self.profile.ui_style
    }

    /// Changes the interface style and remembers it. On failure the
    /// current style stays.
    pub fn set_ui_style(&mut self, style: UiStyle) -> Result<(), AppError> {
        if style == self.profile.ui_style {
            return Ok(());
        }
        let updated = UserProfile {
            ui_style: style,
            ..self.profile.clone()
        };
        self.profiles.save(&updated)?;
        self.profile = updated;
        Ok(())
    }

    /// How the profile wants a video's scenes shown, as chosen: the
    /// interface style's own way, or one form in every style.
    pub fn scenes_view(&self) -> bardo_domain::ScenesView {
        self.profile.scenes_view
    }

    /// The form a video's scenes take on the Scenes and Clips stages: the
    /// chosen one, or the interface style's own.
    pub fn scenes_form(&self) -> ScenesForm {
        self.profile.scenes_view.form(self.profile.ui_style)
    }

    /// Changes how scenes are shown, for every video, and remembers it. On
    /// failure the current view stays.
    pub fn set_scenes_view(&mut self, view: bardo_domain::ScenesView) -> Result<(), AppError> {
        if view == self.profile.scenes_view {
            return Ok(());
        }
        let updated = UserProfile {
            scenes_view: view,
            ..self.profile.clone()
        };
        self.profiles.save(&updated)?;
        self.profile = updated;
        Ok(())
    }

    /// The accent the profile chose. What shows also depends on the theme
    /// and on the open project ([`resolve_in`]).
    pub fn ui_accent(&self) -> Accent {
        self.profile.ui_accent
    }

    /// Changes the accent and remembers it. On failure the current one
    /// stays.
    pub fn set_ui_accent(&mut self, accent: Accent) -> Result<(), AppError> {
        if accent == self.profile.ui_accent {
            return Ok(());
        }
        let updated = UserProfile {
            ui_accent: accent,
            ..self.profile.clone()
        };
        self.profiles.save(&updated)?;
        self.profile = updated;
        Ok(())
    }

    /// How much fits on screen.
    pub fn ui_density(&self) -> Density {
        self.profile.ui_density
    }

    /// Changes the density and remembers it. On failure the current one
    /// stays.
    pub fn set_ui_density(&mut self, density: Density) -> Result<(), AppError> {
        if density == self.profile.ui_density {
            return Ok(());
        }
        let updated = UserProfile {
            ui_density: density,
            ..self.profile.clone()
        };
        self.profiles.save(&updated)?;
        self.profile = updated;
        Ok(())
    }

    /// How large type and spacing are drawn, together: the profile's
    /// choice. A window too small for a size above 100% draws a smaller
    /// one (`InterfaceSize::shown_in`) and the choice stays.
    pub fn ui_size(&self) -> InterfaceSize {
        self.profile.ui_size
    }

    /// Changes the interface size and remembers it. On failure the
    /// current one stays.
    pub fn set_ui_size(&mut self, size: InterfaceSize) -> Result<(), AppError> {
        if size == self.profile.ui_size {
            return Ok(());
        }
        let updated = UserProfile {
            ui_size: size,
            ..self.profile.clone()
        };
        self.profiles.save(&updated)?;
        self.profile = updated;
        Ok(())
    }

    /// Whether the navigation shows whole, collapsed, or by the window.
    pub fn ui_sidebar(&self) -> SidebarMode {
        self.profile.ui_sidebar
    }

    /// Changes how the navigation shows and remembers it. On failure the
    /// current choice stays.
    pub fn set_ui_sidebar(&mut self, sidebar: SidebarMode) -> Result<(), AppError> {
        if sidebar == self.profile.ui_sidebar {
            return Ok(());
        }
        let updated = UserProfile {
            ui_sidebar: sidebar,
            ..self.profile.clone()
        };
        self.profiles.save(&updated)?;
        self.profile = updated;
        Ok(())
    }

    /// What Bardo opens on.
    pub fn start_screen(&self) -> StartScreen {
        self.profile.start_screen
    }

    /// Changes what Bardo opens on and remembers it. On failure the
    /// current choice stays.
    pub fn set_start_screen(&mut self, start: StartScreen) -> Result<(), AppError> {
        if start == self.profile.start_screen {
            return Ok(());
        }
        let updated = UserProfile {
            start_screen: start,
            ..self.profile.clone()
        };
        self.profiles.save(&updated)?;
        self.profile = updated;
        Ok(())
    }

    /// Where the scene chat opens (#371), as chosen; a narrow window shows
    /// it beside the scene whatever the choice
    /// ([`ChatPlacement::shown`]).
    pub fn chat_placement(&self) -> ChatPlacement {
        self.profile.chat_placement
    }

    /// Changes where the scene chat opens and remembers it. On failure the
    /// current placement stays.
    pub fn set_chat_placement(&mut self, placement: ChatPlacement) -> Result<(), AppError> {
        if placement == self.profile.chat_placement {
            return Ok(());
        }
        let updated = UserProfile {
            chat_placement: placement,
            ..self.profile.clone()
        };
        self.profiles.save(&updated)?;
        self.profile = updated;
        Ok(())
    }

    /// Which model answers Ask Bardo (#421): the quick one unless the
    /// user chose the main one.
    pub fn help_model(&self) -> bardo_domain::HelpModel {
        self.profile.help_model
    }

    /// Changes which model answers Ask Bardo and remembers it. On failure
    /// the current model stays.
    pub fn set_help_model(&mut self, model: bardo_domain::HelpModel) -> Result<(), AppError> {
        if model == self.profile.help_model {
            return Ok(());
        }
        let updated = UserProfile {
            help_model: model,
            ..self.profile.clone()
        };
        self.profiles.save(&updated)?;
        self.profile = updated;
        Ok(())
    }

    /// How far a dossier research goes unless a channel or a run picks
    /// another (#436): Full until the user changes it.
    pub fn research_depth(&self) -> bardo_domain::ResearchDepth {
        self.profile.research_depth
    }

    /// Changes the default research depth and remembers it. On failure
    /// the current depth stays.
    pub fn set_research_depth(
        &mut self,
        depth: bardo_domain::ResearchDepth,
    ) -> Result<(), AppError> {
        if depth == self.profile.research_depth {
            return Ok(());
        }
        let updated = UserProfile {
            research_depth: depth,
            ..self.profile.clone()
        };
        self.profiles.save(&updated)?;
        self.profile = updated;
        Ok(())
    }

    pub fn text(&self, text: Text) -> Cow<'_, str> {
        self.catalog.get(text)
    }

    /// `text` with its `{name}` placeholders filled in.
    pub fn text_with(&self, text: Text, args: &[(&str, &str)]) -> String {
        self.catalog.format(text, args)
    }

    /// A count in the interface language's short form (`48K`, `48 mil`).
    pub fn compact_count(&self, n: u64) -> String {
        self.catalog.compact(n)
    }

    /// A level to the tenth of a decibel, e.g. `−6.0 dB`, `+1,5 dB`.
    pub fn decibels(&self, level: bardo_domain::Decibels) -> String {
        self.catalog.decibels(level)
    }

    /// A length to the tenth of a second, in the interface's language.
    pub fn seconds(&self, length: std::time::Duration) -> String {
        self.catalog.seconds(length)
    }

    /// A 0–100 score as a fraction, e.g. `0.82`, `0,82`.
    pub fn score(&self, score: bardo_domain::Score) -> String {
        self.catalog.score(score)
    }

    /// A share as a percentage to the tenth, e.g. `71.6%`, `71,6%`.
    pub fn percent(&self, share: bardo_domain::Share) -> String {
        self.catalog.percent(share)
    }

    /// Minutes watched, e.g. `45 min`, `1.2K h`.
    pub fn watch_time(&self, minutes: u64) -> String {
        self.catalog.watch_time(minutes)
    }

    /// A length on a clock, e.g. `0:34`, `1:02:09`.
    pub fn clock(&self, seconds: u64) -> String {
        self.catalog.clock(seconds)
    }

    /// An amount to the cent, e.g. `$1,234.56`, `US$ 0,05`.
    pub fn money(&self, amount: bardo_domain::Money) -> String {
        self.catalog.money(amount)
    }

    /// A budget or a cap inside a sentence: as [`Self::money`], and in full
    /// when it is under a cent.
    pub fn limit(&self, amount: bardo_domain::Money) -> String {
        self.catalog.limit(amount)
    }

    /// A price with the digits it needs, e.g. `$0.042`.
    pub fn price(&self, amount: bardo_domain::Money) -> String {
        self.catalog.price(amount)
    }

    /// An amount as a field holds it, e.g. `12.50`, `12,50`.
    pub fn amount_typed(&self, amount: bardo_domain::Money) -> String {
        self.catalog.amount_typed(amount)
    }

    /// A plan's credits, e.g. `1,250`, `982,5`.
    pub fn credits(&self, credits: bardo_domain::Credits) -> String {
        self.catalog.credits(credits)
    }

    /// A plan's name as its provider gives it (`plus`), capitalized for
    /// display: `Plus`.
    pub fn plan_name(&self, plan: &str) -> String {
        let mut chars = plan.chars();
        chars
            .next()
            .map(|first| first.to_uppercase().chain(chars).collect())
            .unwrap_or_default()
    }

    /// A month and its year, e.g. `October 2026`.
    pub fn month_name(&self, month: bardo_domain::Month) -> String {
        self.catalog.month(month)
    }

    /// How long ago `at` was, e.g. `3 h ago`, or its day when that is over
    /// a week. Where it is drawn, [`Bardo::exact_time`] is its tooltip.
    pub fn time_ago(&self, at: SystemTime) -> String {
        self.catalog.age(at, bardo_domain::now(), &self.zone)
    }

    /// When `at` was, on this computer's clock: `Sun, October 4, 2026,
    /// 6:00 PM`.
    pub fn exact_time(&self, at: SystemTime) -> String {
        self.catalog
            .date_time_here(&bardo_domain::local_time(at, &self.zone))
    }
}

/// What a job that did `missing` fewer of `total` says first, in English as
/// every failure's details: "The clip was not made.", "2 of 3 images were
/// not drawn."
fn fallen_short(missing: usize, total: u64, one: &str, done: &str) -> String {
    match (missing, total) {
        (1, 1) => format!("The {one} was not {done}."),
        (1, _) => format!("1 of {total} {one}s was not {done}."),
        _ => format!("{missing} of {total} {one}s were not {done}."),
    }
}

/// Portuguese system locales (`pt-BR`, `pt_BR`, `pt`) start in pt-BR;
/// everything else starts in en-US.
fn language_for_locale(locale: Option<&str>) -> UiLanguage {
    match locale {
        Some(tag) if tag.get(..2).is_some_and(|p| p.eq_ignore_ascii_case("pt")) => UiLanguage::PtBr,
        _ => UiLanguage::EnUs,
    }
}

/// Test doubles shared by the use case tests.
#[cfg(test)]
pub(crate) mod testing {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, SystemTime};

    use bardo_domain::{
        Alignment, Answer, ApiKey, CharTiming, ClipDurations, ClipGenerator, ClipHandle, ClipImage,
        ClipModel, ClipModelRef, ClipRequest, ClipStatus, ClipSubmission, ComposedMusic,
        Confidence, DecisionEngine, Decisions, GeneratedClip, GeneratedImage, GeneratedText,
        ImageFormat, ImageGenerator, ImageRequest, KeyCheck, KeyCheckOutcome, KeyChecker, Market,
        MarketData, MarketSample, Metered, Money, MusicGenerator, MusicRequest, Niche, Provider,
        ProviderFailure, Question, Questions, ScoreAnswer, Speech, SpeechRequest,
        SpeechSynthesizer, StagedFile, StagedImage, Stop, TakeDone, TakeGenerator, TakeInput,
        TakeMode, TakeModel, TakeRequest, TakeStatus, TakeTier, TextGenerator, TextRequest,
        TokenUsage, UploadSample, Voice, VoiceLibrary, YesNoAnswer,
    };

    use crate::Providers;

    /// Answers every check with `answer`, and remembers which keys it was
    /// asked about.
    #[derive(Default)]
    pub(crate) struct FakeKeyChecker {
        pub(crate) answer: Mutex<Option<KeyCheck>>,
        pub(crate) asked: Mutex<Vec<(Provider, String)>>,
    }

    impl KeyChecker for FakeKeyChecker {
        fn check(&self, provider: Provider, key: &ApiKey) -> KeyCheck {
            self.asked
                .lock()
                .unwrap()
                .push((provider, key.expose().to_owned()));
            self.answer
                .lock()
                .unwrap()
                .clone()
                .unwrap_or(KeyCheck::new(KeyCheckOutcome::Valid, None))
        }
    }

    /// Holds a fake provider's answers back while a test looks at the job
    /// that waits for them: a pause in their place can be over before the
    /// test looks.
    #[derive(Default)]
    pub(crate) struct Gate(Mutex<Option<usize>>);

    impl Gate {
        /// Holds answers back from now on, until `let_go`.
        pub(crate) fn hold(&self) {
            self.hold_after(0);
        }

        /// Lets `answers` more through, then holds.
        pub(crate) fn hold_after(&self, answers: usize) {
            *self.0.lock().unwrap() = Some(answers);
        }

        pub(crate) fn let_go(&self) {
            *self.0.lock().unwrap() = None;
        }

        /// Where the fake waits before it answers.
        pub(crate) fn pass(&self) {
            loop {
                match &mut *self.0.lock().unwrap() {
                    None => return,
                    Some(0) => {}
                    Some(left) => {
                        *left -= 1;
                        return;
                    }
                }
                std::thread::sleep(Duration::from_millis(2));
            }
        }
    }

    /// One market data call, as the fake saw it.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub(crate) struct MarketCall {
        pub(crate) niche: String,
        pub(crate) market: Market,
        pub(crate) format: Option<bardo_domain::VideoFormat>,
        pub(crate) key: String,
        pub(crate) since: SystemTime,
    }

    /// Counts every call. Answers with the sample set for the niche's
    /// label, a default one-upload sample otherwise, or `failure` when set.
    #[derive(Default)]
    pub(crate) struct FakeMarketData {
        pub(crate) calls: Mutex<Vec<MarketCall>>,
        pub(crate) samples: Mutex<HashMap<String, MarketSample>>,
        pub(crate) failure: Mutex<Option<ProviderFailure>>,
        /// Holds its answers, to look at a job mid-run.
        pub(crate) gate: Gate,
    }

    impl FakeMarketData {
        pub(crate) fn calls(&self) -> Vec<MarketCall> {
            self.calls.lock().unwrap().clone()
        }

        /// A sample whose uploads all have `views`, uploaded a day ago.
        pub(crate) fn set_views(&self, label: &str, views: u64) {
            let sample = MarketSample {
                upload_volume: 500,
                uploads: vec![UploadSample {
                    channel_id: "UCfake".into(),
                    published_at: SystemTime::now() - Duration::from_secs(86_400),
                    views,
                    channel_subscribers: Some(5_000),
                }],
            };
            self.samples
                .lock()
                .unwrap()
                .insert(label.to_owned(), sample);
        }
    }

    impl MarketData for FakeMarketData {
        fn recent_uploads(
            &self,
            key: &ApiKey,
            niche: &Niche,
            market: Market,
            format: Option<bardo_domain::VideoFormat>,
            since: SystemTime,
        ) -> Result<MarketSample, ProviderFailure> {
            self.calls.lock().unwrap().push(MarketCall {
                niche: niche.label().to_owned(),
                market,
                format,
                key: key.expose().to_owned(),
                since,
            });
            self.gate.pass();
            if let Some(failure) = self.failure.lock().unwrap().clone() {
                return Err(failure);
            }
            if let Some(sample) = self.samples.lock().unwrap().get(niche.label()) {
                return Ok(sample.clone());
            }
            Ok(MarketSample {
                upload_volume: 100,
                uploads: vec![UploadSample {
                    channel_id: "UCfake".into(),
                    published_at: SystemTime::now() - Duration::from_secs(86_400),
                    views: 1_000,
                    channel_subscribers: Some(5_000),
                }],
            })
        }

        fn searches_per_niche(&self) -> u32 {
            1
        }
    }

    /// Answers each request with the next queued text, or with ideas named
    /// "Idea 1".."Idea 10" once the queue is empty; `failure` wins when set.
    #[derive(Default)]
    pub(crate) struct FakeTextGenerator {
        pub(crate) requests: Mutex<Vec<TextRequest>>,
        pub(crate) answers: Mutex<Vec<String>>,
        /// What each claims check is answered with, in order; one that
        /// finds nothing to state once the queue is empty. Apart from
        /// `answers`, so a test that writes an ad's script need not answer
        /// its check.
        pub(crate) checks: Mutex<Vec<String>>,
        /// What a claims check fails with, when set.
        pub(crate) check_failure: Mutex<Option<ProviderFailure>>,
        /// What each dossier check is answered with, in order (#438); one
        /// that finds nothing to state once the queue is empty. Apart from
        /// `answers`, so a test that writes a script with a dossier need
        /// not answer its check.
        pub(crate) dossier_checks: Mutex<Vec<String>>,
        /// What a dossier check fails with, when set.
        pub(crate) dossier_check_failure: Mutex<Option<ProviderFailure>>,
        /// What each AI review is answered with, in order (#790); one with
        /// nothing to point out once the queue is empty.
        pub(crate) reviews: Mutex<Vec<String>>,
        /// What an AI review fails with, when set.
        pub(crate) review_failure: Mutex<Option<ProviderFailure>>,
        /// What each writing of a learned style is answered with, in
        /// order (#385); one that writes a calm explainer once the queue
        /// is empty. Apart from `answers`, so a test that learns a style
        /// need not answer its writing.
        pub(crate) writings: Mutex<Vec<String>>,
        pub(crate) failure: Mutex<Option<ProviderFailure>>,
        /// Reported with every answer.
        pub(crate) usage: Mutex<TokenUsage>,
        /// How long each call takes, to catch a job mid-run.
        pub(crate) delay: Mutex<Duration>,
        /// Answers although it was told to stop: the answer that arrives
        /// whole just as its job is stopped.
        pub(crate) deaf: Mutex<bool>,
        /// While set, an answer on its way is held back, for a test to
        /// act while the request is out; with `deaf`, the answer then
        /// arrives whole whatever the stop said meanwhile.
        pub(crate) held: std::sync::atomic::AtomicBool,
        /// Answers given up midway because their stop asked.
        pub(crate) given_up: std::sync::atomic::AtomicU32,
        /// Requests nobody could have stopped (`Stop::never`): a job hands
        /// over its own stop, so a request made by one is never among
        /// these.
        pub(crate) unstoppable: std::sync::atomic::AtomicU32,
        /// The next call hangs until `release`, as when Bardo closes while
        /// the provider works, and then answers nothing: the process that
        /// sent it is gone.
        pub(crate) hang: std::sync::atomic::AtomicBool,
        /// A call is hanging.
        pub(crate) hanging: std::sync::atomic::AtomicBool,
        /// Lets a hanging call end.
        pub(crate) release: std::sync::atomic::AtomicBool,
        /// The key each request was sent with, in order.
        pub(crate) keys: Mutex<Vec<String>>,
        /// What each call fails with, in order, before `answers` are
        /// taken: `None` lets that call answer.
        pub(crate) failures: Mutex<Vec<Option<ProviderFailure>>>,
        /// The provider and main model it answers as, when it stands for
        /// another text provider than Claude (#570).
        pub(crate) answers_as: Mutex<Option<(bardo_domain::Provider, &'static str)>>,
    }

    impl FakeTextGenerator {
        /// A generator that answers as `provider`'s `main` model.
        pub(crate) fn answering_as(provider: bardo_domain::Provider, main: &'static str) -> Self {
            let fake = Self::default();
            *fake.answers_as.lock().unwrap() = Some((provider, main));
            fake
        }

        pub(crate) fn requests(&self) -> Vec<TextRequest> {
            self.requests.lock().unwrap().clone()
        }

        /// Holds answers back from now on, until `let_go`.
        pub(crate) fn hold(&self) {
            self.held.store(true, std::sync::atomic::Ordering::SeqCst);
        }

        pub(crate) fn let_go(&self) {
            self.held.store(false, std::sync::atomic::Ordering::SeqCst);
        }

        /// How many requests came with a stop nobody can ask.
        pub(crate) fn unstoppable(&self) -> u32 {
            self.unstoppable.load(std::sync::atomic::Ordering::SeqCst)
        }

        /// Queues a claims check's answer: each statement with the number
        /// of its sentence and of the claim that backs it (0 for none).
        pub(crate) fn check_with(&self, statements: &[(i64, &str, i64)]) {
            let statements: Vec<_> = statements
                .iter()
                .map(|(sentence, says, claim)| {
                    serde_json::json!({"sentence": sentence, "says": says, "claim": claim})
                })
                .collect();
            self.checks
                .lock()
                .unwrap()
                .push(serde_json::json!({ "statements": statements }).to_string());
        }

        /// The requests that were claims checks.
        pub(crate) fn check_requests(&self) -> Vec<TextRequest> {
            self.requests().into_iter().filter(Self::is_check).collect()
        }

        /// Queues a dossier check's answer: each statement with the number
        /// of its sentence, what it says, how it is framed and the number
        /// of the entry that backs it (0 for none).
        pub(crate) fn dossier_check_with(&self, statements: &[(i64, &str, &str, i64)]) {
            let statements: Vec<_> = statements
                .iter()
                .map(|(sentence, says, framed, entry)| {
                    serde_json::json!({
                        "sentence": sentence,
                        "says": says,
                        "framed": framed,
                        "entry": entry,
                    })
                })
                .collect();
            self.dossier_checks
                .lock()
                .unwrap()
                .push(serde_json::json!({ "statements": statements }).to_string());
        }

        /// The requests that were dossier checks.
        pub(crate) fn dossier_check_requests(&self) -> Vec<TextRequest> {
            self.requests()
                .into_iter()
                .filter(Self::is_dossier_check)
                .collect()
        }

        /// The requests that were AI reviews.
        pub(crate) fn review_requests(&self) -> Vec<TextRequest> {
            self.requests()
                .into_iter()
                .filter(Self::is_review)
                .collect()
        }

        fn is_review(request: &TextRequest) -> bool {
            crate::content_review::is_review(request)
        }

        fn is_dossier_check(request: &TextRequest) -> bool {
            request.instructions == crate::dossier_check::CHECK_INSTRUCTIONS
        }

        /// A learned style's writing that describes a calm explainer.
        pub(crate) fn usual_writing() -> serde_json::Value {
            serde_json::json!({
                "render_line": "Flat paper cut-outs under soft daylight, a warm muted palette.",
                "visual": "Wide shots that settle into close-ups of hands at work.",
                "pacing": "Scenes of four to six seconds; slower at the end.",
                "script": "Opens on a question and answers it in three steps.",
                "music": "Soft piano under the voice, rising at the end.",
                "narration": "Calm, with a pause before each answer.",
                "themes": "Everyday science and how small things work.",
                "suggested_settings": {
                    "format": "short",
                    "caption_style": "clean",
                    "caption_highlight": "yellow",
                    "transition": "crossfade",
                    "motion": "varied",
                    "motion_strength": "subtle",
                },
            })
        }

        fn is_check(request: &TextRequest) -> bool {
            request.instructions == crate::claims_check::CHECK_INSTRUCTIONS
                || request.instructions == crate::claims_check::POSTS_CHECK_INSTRUCTIONS
        }

        /// Queues an answer proposing these titles, each with an angle.
        pub(crate) fn answer_with(&self, titles: &[&str]) {
            self.answers.lock().unwrap().push(ideas_json(titles));
        }
    }

    pub(crate) fn ideas_json(titles: &[&str]) -> String {
        let themes: Vec<_> = titles
            .iter()
            .map(|title| serde_json::json!({"title": title, "angle": format!("Why {title} matters.")}))
            .collect();
        serde_json::json!({ "themes": themes }).to_string()
    }

    impl TextGenerator for FakeTextGenerator {
        fn generate_until(
            &self,
            key: &ApiKey,
            request: &TextRequest,
            stop: &Stop,
        ) -> Result<GeneratedText, ProviderFailure> {
            self.keys.lock().unwrap().push(key.expose().to_owned());
            // As the adapter: nothing is sent once the stop asked, and an
            // answer on its way is given up where it is.
            if stop.asked() {
                return Err(ProviderFailure::new(
                    bardo_domain::ProviderFailureKind::Unreachable,
                    "given up before the request was sent",
                ));
            }
            if !stop.may_ask() {
                self.unstoppable
                    .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
            self.requests.lock().unwrap().push(request.clone());
            let delay = *self.delay.lock().unwrap();
            let deaf = *self.deaf.lock().unwrap();
            let until = std::time::Instant::now() + delay;
            loop {
                let held = self.held.load(std::sync::atomic::Ordering::SeqCst);
                let left = until.saturating_duration_since(std::time::Instant::now());
                if left.is_zero() && !held {
                    break;
                }
                let left = if held { Duration::from_millis(5) } else { left };
                if !deaf && stop.asked() {
                    self.given_up
                        .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    return Err(ProviderFailure::new(
                        bardo_domain::ProviderFailureKind::AnswerLost,
                        "the answer stopped midway, and Claude bills what it wrote of it (given up while Claude was writing it)",
                    ));
                }
                std::thread::sleep(left.min(Duration::from_millis(5)));
            }
            if self.hang.swap(false, std::sync::atomic::Ordering::SeqCst) {
                self.hanging
                    .store(true, std::sync::atomic::Ordering::SeqCst);
                while !self.release.load(std::sync::atomic::Ordering::SeqCst) {
                    // A call that hangs is given up like any other once
                    // its stop asks.
                    if !deaf && stop.asked() {
                        self.hanging
                            .store(false, std::sync::atomic::Ordering::SeqCst);
                        self.given_up
                            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        return Err(ProviderFailure::new(
                            bardo_domain::ProviderFailureKind::AnswerLost,
                            "the answer stopped midway, and Claude bills what it wrote of it (given up while Claude was writing it)",
                        ));
                    }
                    std::thread::sleep(Duration::from_millis(2));
                }
                self.hanging
                    .store(false, std::sync::atomic::Ordering::SeqCst);
                return Err(ProviderFailure::new(
                    bardo_domain::ProviderFailureKind::AnswerLost,
                    "the app that sent it closed",
                ));
            }
            if let Some(failure) = self.failure.lock().unwrap().clone() {
                return Err(failure);
            }
            {
                let mut failures = self.failures.lock().unwrap();
                if !failures.is_empty()
                    && let Some(failure) = failures.remove(0)
                {
                    return Err(failure);
                }
            }
            let check = Self::is_check(request);
            if check && let Some(failure) = self.check_failure.lock().unwrap().clone() {
                return Err(failure);
            }
            let dossier_check = Self::is_dossier_check(request);
            if dossier_check
                && let Some(failure) = self.dossier_check_failure.lock().unwrap().clone()
            {
                return Err(failure);
            }
            let review = Self::is_review(request);
            if review && let Some(failure) = self.review_failure.lock().unwrap().clone() {
                return Err(failure);
            }
            let writing =
                request.instructions == crate::style_learning::writing::WRITING_INSTRUCTIONS;
            let mut answers = self.answers.lock().unwrap();
            let text = if writing {
                let mut writings = self.writings.lock().unwrap();
                if writings.is_empty() {
                    Self::usual_writing().to_string()
                } else {
                    writings.remove(0)
                }
            } else if review {
                let mut reviews = self.reviews.lock().unwrap();
                if reviews.is_empty() {
                    crate::content_review::nothing_to_say(request)
                } else {
                    reviews.remove(0)
                }
            } else if dossier_check {
                let mut checks = self.dossier_checks.lock().unwrap();
                if checks.is_empty() {
                    r#"{"statements":[]}"#.to_owned()
                } else {
                    checks.remove(0)
                }
            } else if check {
                let mut checks = self.checks.lock().unwrap();
                if checks.is_empty() {
                    r#"{"statements":[]}"#.to_owned()
                } else {
                    checks.remove(0)
                }
            } else if answers.is_empty() {
                let titles: Vec<String> = (1..=10).map(|n| format!("Idea {n}")).collect();
                ideas_json(&titles.iter().map(String::as_str).collect::<Vec<_>>())
            } else {
                answers.remove(0)
            };
            if let Some((provider, main)) = *self.answers_as.lock().unwrap() {
                return Ok(GeneratedText {
                    text,
                    model: main.into(),
                    usage: *self.usage.lock().unwrap(),
                    provider,
                });
            }
            Ok(GeneratedText {
                text,
                // The quick model answers as itself, so its calls are
                // priced at its rates.
                model: match request.model {
                    bardo_domain::TextModel::Main => "claude-fake".into(),
                    bardo_domain::TextModel::Quick => bardo_ai::claude::QUICK_MODEL.into(),
                },
                usage: *self.usage.lock().unwrap(),
                provider: bardo_domain::Provider::Claude,
            })
        }
    }

    /// For the tests of a text job that is cancelled as its answer
    /// arrives: the job reads cancelled at once, while its handler is
    /// still in the request.
    pub(crate) mod arriving {
        use std::time::{Duration, Instant};

        use bardo_domain::{Job, JobId, JobState};

        use super::FakeTextGenerator;
        use crate::jobs::JobActionError;
        use crate::{Bardo, Text};

        /// How long a wait may take before the test fails. Generous: a
        /// loaded CI runner can stall the worker threads for over ten
        /// seconds, and a passing test never waits this long.
        const STALLED: Duration = Duration::from_secs(60);

        pub(crate) fn wait_until(what: &str, done: impl Fn() -> bool) {
            let deadline = Instant::now() + STALLED;
            while !done() {
                assert!(Instant::now() < deadline, "never: {what}");
                std::thread::sleep(Duration::from_millis(2));
            }
        }

        fn job(app: &Bardo, id: JobId) -> Job {
            app.jobs()
                .into_iter()
                .find(|job| job.id() == id)
                .expect("the job is there")
        }

        /// A fake provider whose paid answer a test can hold on its way.
        pub(crate) trait Answering {
            /// Holds answers back from now on, and answers whole whatever
            /// a stop says meanwhile.
            fn hold_deaf(&self);
            /// How many requests it was asked so far.
            fn asked(&self) -> usize;
            /// Lets the held answer arrive.
            fn let_go(&self);
            /// Listens to stops again.
            fn hear_again(&self);
        }

        impl Answering for FakeTextGenerator {
            fn hold_deaf(&self) {
                *self.deaf.lock().unwrap() = true;
                self.hold();
            }

            fn asked(&self) -> usize {
                self.requests().len()
            }

            fn let_go(&self) {
                FakeTextGenerator::let_go(self);
            }

            fn hear_again(&self) {
                *self.deaf.lock().unwrap() = false;
            }
        }

        /// Starts a job with `start` and cancels it once its request to
        /// Claude left. The answer queued for it is on its way whole, and
        /// arrives when the test lets it ([`lands`]), whatever the cancel
        /// said meanwhile: until then the job reads cancelled while its
        /// handler is still at work.
        pub(crate) fn cancelled(
            app: &Bardo,
            text: &FakeTextGenerator,
            start: impl FnOnce() -> JobId,
        ) -> JobId {
            cancelled_at(app, text, start)
        }

        /// [`cancelled`] for a request to another provider.
        pub(crate) fn cancelled_at(
            app: &Bardo,
            provider: &dyn Answering,
            start: impl FnOnce() -> JobId,
        ) -> JobId {
            provider.hold_deaf();
            let asked = provider.asked();
            let id = start();
            wait_until("the request left", || provider.asked() > asked);
            app.cancel_job(id).unwrap();
            assert_eq!(job(app, id).state(), JobState::Cancelled);
            assert!(app.job_runs_here(id), "the handler has not returned yet");
            id
        }

        /// Lets the answer of a job [`cancelled`] arrive, and waits until
        /// its handler returned. From here on Claude answers at once.
        pub(crate) fn lands(app: &Bardo, text: &FakeTextGenerator, id: JobId) {
            lands_at(app, text, id);
        }

        /// [`lands`] for a request to another provider.
        pub(crate) fn lands_at(app: &Bardo, provider: &dyn Answering, id: JobId) {
            provider.let_go();
            wait_until("the handler returned", || !app.job_runs_here(id));
            provider.hear_again();
            assert_eq!(job(app, id).state(), JobState::Cancelled);
        }

        /// Jobs refuses to run the job again: another job is at work on
        /// the same thing, or its own cancelled run has yet to return.
        pub(crate) fn retry_refused(app: &Bardo, id: JobId) {
            let held = app.retry_job(id).unwrap_err();
            assert!(matches!(held, JobActionError::SameWork), "{held:?}");
            assert_eq!(held.message(), Text::JobSameWork);
        }

        /// Waits until the job is over and its handler has returned.
        pub(crate) fn ended(app: &Bardo, id: JobId) -> Job {
            wait_until("the job ended", || {
                !job(app, id).state().is_active() && !app.job_runs_here(id)
            });
            job(app, id)
        }

        /// Runs the job again from Jobs and waits until it is over.
        pub(crate) fn retried(app: &Bardo, id: JobId) -> Job {
            app.retry_job(id).unwrap();
            ended(app, id)
        }
    }

    /// Answers every score question from what its instructions mention:
    /// the level set in `levels` for the first matching needle, the middle
    /// level otherwise, always with `confidence`.
    pub(crate) struct FakeDecisionEngine {
        pub(crate) calls: Mutex<Vec<(String, Questions)>>,
        pub(crate) levels: Mutex<Vec<(String, f64)>>,
        /// Yes/no questions whose instructions contain the text get that
        /// probability of yes; 0.2 otherwise.
        pub(crate) yes: Mutex<Vec<(String, f64)>>,
        /// A choice goes to the option whose key or description contains
        /// this; to the first one with none.
        pub(crate) choice: Mutex<String>,
        pub(crate) confidence: Mutex<f64>,
        pub(crate) failure: Mutex<Option<ProviderFailure>>,
        /// How long each call takes, to catch a job mid-run.
        pub(crate) delay: Mutex<Duration>,
        /// Holds its answers, to look at a job mid-run.
        pub(crate) gate: Gate,
    }

    impl Default for FakeDecisionEngine {
        fn default() -> Self {
            Self {
                calls: Mutex::default(),
                levels: Mutex::default(),
                yes: Mutex::default(),
                choice: Mutex::default(),
                confidence: Mutex::new(0.8),
                failure: Mutex::default(),
                delay: Mutex::default(),
                gate: Gate::default(),
            }
        }
    }

    impl FakeDecisionEngine {
        pub(crate) fn calls(&self) -> Vec<(String, Questions)> {
            self.calls.lock().unwrap().clone()
        }

        /// Questions whose instructions contain `needle` get `level`.
        pub(crate) fn set_level(&self, needle: &str, level: f64) {
            self.levels.lock().unwrap().push((needle.to_owned(), level));
        }

        /// Yes/no questions whose instructions contain `needle` get
        /// `probability` of yes.
        pub(crate) fn set_yes(&self, needle: &str, probability: f64) {
            self.yes
                .lock()
                .unwrap()
                .push((needle.to_owned(), probability));
        }
    }

    impl DecisionEngine for FakeDecisionEngine {
        fn id(&self) -> bardo_domain::DecisionEngineId {
            bardo_domain::DecisionEngineId::Jev
        }

        fn decide(
            &self,
            _key: &ApiKey,
            state: &str,
            questions: &Questions,
        ) -> Result<Decisions, ProviderFailure> {
            self.calls
                .lock()
                .unwrap()
                .push((state.to_owned(), questions.clone()));
            let delay = *self.delay.lock().unwrap();
            std::thread::sleep(delay);
            self.gate.pass();
            if let Some(failure) = self.failure.lock().unwrap().clone() {
                return Err(failure);
            }
            let levels = self.levels.lock().unwrap();
            let yes = self.yes.lock().unwrap();
            let confidence = Confidence::new(*self.confidence.lock().unwrap());
            let mut answers = HashMap::new();
            for (id, question) in questions.iter() {
                let answer = match question {
                    Question::Score {
                        instructions,
                        levels: names,
                    } => {
                        let level = levels
                            .iter()
                            .find(|(needle, _)| instructions.contains(needle.as_str()))
                            .map_or((names.len() - 1) as f64 / 2.0, |(_, level)| *level);
                        Answer::Score(ScoreAnswer {
                            level,
                            probabilities: vec![0.0; names.len()],
                            confidence,
                        })
                    }
                    Question::YesNo { instructions, .. } => Answer::YesNo(YesNoAnswer::new(
                        yes.iter()
                            .find(|(needle, _)| instructions.contains(needle.as_str()))
                            .map_or(0.2, |(_, probability)| *probability),
                    )),
                    Question::Choice { options, .. } => {
                        let wanted = self.choice.lock().unwrap();
                        let (choice, _) = options
                            .iter()
                            .find(|(key, about)| {
                                key.contains(wanted.as_str())
                                    || about
                                        .as_ref()
                                        .is_some_and(|about| about.contains(wanted.as_str()))
                            })
                            .unwrap_or(&options[0]);
                        Answer::Choice(bardo_domain::ChoiceAnswer {
                            choice: choice.clone(),
                            probabilities: HashMap::from([(choice.clone(), 1.0)]),
                            confidence,
                        })
                    }
                };
                answers.insert(id.to_owned(), answer);
            }
            Ok(Decisions {
                answers,
                model: "jev-fake".into(),
                usage: TokenUsage {
                    input_tokens: 1_500,
                    output_tokens: 30,
                    cached_input_tokens: 0,
                },
            })
        }
    }

    /// Answers every listing with `voices`, or `failure` when set; counts
    /// the calls.
    #[derive(Default)]
    pub(crate) struct FakeVoiceLibrary {
        pub(crate) voices: Mutex<Vec<Voice>>,
        pub(crate) failure: Mutex<Option<ProviderFailure>>,
        pub(crate) calls: Mutex<Vec<String>>,
        /// Lists Gemini's voices in place of ElevenLabs' (#575).
        pub(crate) google: bool,
    }

    impl FakeVoiceLibrary {
        /// Gemini's voices' stand-in, with `voices` listed.
        pub(crate) fn google(voices: Vec<Voice>) -> Self {
            Self {
                voices: Mutex::new(voices),
                google: true,
                ..Self::default()
            }
        }

        /// `elevenlabs` and an empty Gemini library after it, as the app
        /// lists them.
        pub(crate) fn with_google(elevenlabs: Arc<FakeVoiceLibrary>) -> Vec<Arc<dyn VoiceLibrary>> {
            vec![elevenlabs as _, Arc::new(Self::google(Vec::new())) as _]
        }

        /// A stand-in for each voice provider, ElevenLabs first.
        pub(crate) fn both() -> Vec<Arc<dyn VoiceLibrary>> {
            Self::with_google(Arc::default())
        }
    }

    /// Reads every request as a short WAV, `failure` winning when set;
    /// keeps the requests (#575).
    #[derive(Default)]
    pub(crate) struct FakeReader {
        pub(crate) requests: Mutex<Vec<SpeechRequest>>,
        pub(crate) failure: Mutex<Option<ProviderFailure>>,
    }

    /// The fake reader's usage per request.
    pub(crate) const READ_USAGE: Metered = Metered {
        input_tokens: 20,
        output_tokens: 100,
        image_tokens: 0,
        characters: 0,
        video_seconds: 0,
        audio_seconds: 0,
        posts: 0,
        searches: 0,
        cache_write_tokens: 0,
        cache_read_tokens: 0,
        tracks: 0,
    };

    impl bardo_domain::VoiceReader for FakeReader {
        fn provider(&self) -> Provider {
            Provider::Gemini
        }

        fn max_chars(&self) -> usize {
            bardo_ai::gemini_speech::MAX_SPEECH_CHARS
        }

        fn read(
            &self,
            _key: &ApiKey,
            request: &SpeechRequest,
        ) -> Result<bardo_domain::ReadSpeech, ProviderFailure> {
            self.requests.lock().unwrap().push(request.clone());
            if let Some(failure) = self.failure.lock().unwrap().clone() {
                return Err(failure);
            }
            Ok(bardo_domain::ReadSpeech {
                audio: b"RIFF\x24\x00\x00\x00WAVEfmt fake".to_vec(),
                model: bardo_ai::gemini_speech::MODEL.into(),
                usage: READ_USAGE,
            })
        }
    }

    impl VoiceLibrary for FakeVoiceLibrary {
        fn provider(&self) -> Provider {
            if self.google {
                Provider::Gemini
            } else {
                Provider::ElevenLabs
            }
        }

        fn voices(&self, key: &ApiKey) -> Result<Vec<Voice>, ProviderFailure> {
            self.calls.lock().unwrap().push(key.expose().to_owned());
            if let Some(failure) = self.failure.lock().unwrap().clone() {
                return Err(failure);
            }
            Ok(self.voices.lock().unwrap().clone())
        }
    }

    /// Has no preview to give; tests of previews bring their own fake.
    pub(crate) struct NoPreviews;

    impl bardo_domain::VoicePreviews for NoPreviews {
        fn download(&self, _url: &str) -> Result<Vec<u8>, ProviderFailure> {
            Err(ProviderFailure::new(
                bardo_domain::ProviderFailureKind::Unreachable,
                "no previews in tests",
            ))
        }
    }

    /// One second of MP3 audio, the unit of every fake part.
    pub(crate) const PART_AUDIO: &[u8] =
        include_bytes!("../../media/tests/fixtures/tone-1s-raw.mp3");

    /// Reads every request as `length` (one second by default) of tone, its
    /// characters timed evenly across it; `failure` wins when set. Keeps the
    /// requests.
    pub(crate) struct FakeSpeech {
        pub(crate) requests: Mutex<Vec<SpeechRequest>>,
        pub(crate) failure: Mutex<Option<ProviderFailure>>,
        pub(crate) max_chars: Mutex<usize>,
        /// Fails this request (counting from 0) once, as a provider outage.
        pub(crate) fail_at: Mutex<Option<usize>>,
        /// How long each call takes, to catch a job mid-run.
        pub(crate) delay: Mutex<Duration>,
        /// Holds its answers, to look at a job mid-run.
        pub(crate) gate: Gate,
        /// How long each request reads, its characters evenly spread.
        pub(crate) length: Mutex<Duration>,
    }

    impl Default for FakeSpeech {
        fn default() -> Self {
            Self {
                requests: Mutex::default(),
                failure: Mutex::default(),
                max_chars: Mutex::new(5_000),
                fail_at: Mutex::default(),
                delay: Mutex::default(),
                gate: Gate::default(),
                length: Mutex::new(Duration::from_secs(1)),
            }
        }
    }

    impl FakeSpeech {
        pub(crate) fn requests(&self) -> Vec<SpeechRequest> {
            self.requests.lock().unwrap().clone()
        }
    }

    impl SpeechSynthesizer for FakeSpeech {
        fn provider(&self) -> Provider {
            Provider::ElevenLabs
        }

        fn max_chars(&self) -> usize {
            *self.max_chars.lock().unwrap()
        }

        fn synthesize(
            &self,
            _key: &ApiKey,
            request: &SpeechRequest,
        ) -> Result<Speech, ProviderFailure> {
            let delay = *self.delay.lock().unwrap();
            std::thread::sleep(delay);
            self.gate.pass();
            let mut requests = self.requests.lock().unwrap();
            requests.push(request.clone());
            if let Some(failure) = self.failure.lock().unwrap().clone() {
                return Err(failure);
            }
            let mut fail_at = self.fail_at.lock().unwrap();
            if *fail_at == Some(requests.len() - 1) {
                *fail_at = None;
                return Err(ProviderFailure::new(
                    bardo_domain::ProviderFailureKind::ProviderDown,
                    "busy",
                ));
            }
            let chars: Vec<char> = request.text.chars().collect();
            let length = *self.length.lock().unwrap();
            let step = length / chars.len().max(1) as u32;
            // Whole seconds of tone, so the audio lasts as long as it reads.
            let seconds = length.as_secs_f64().ceil().max(1.0) as usize;
            Ok(Speech {
                audio: PART_AUDIO.repeat(seconds),
                alignment: Alignment {
                    chars: chars
                        .iter()
                        .enumerate()
                        .map(|(n, c)| CharTiming {
                            text: c.to_string(),
                            start: step * n as u32,
                            end: step * (n as u32 + 1),
                        })
                        .collect(),
                },
                model: request.model.code().into(),
                billed: vec![bardo_domain::BilledUse {
                    model: request.model.code().into(),
                    usage: Metered::characters(chars.len() as u64),
                }],
            })
        }
    }

    /// Composes every request as tone as long as asked, in whole seconds;
    /// `failure` wins when set. Keeps the requests.
    #[derive(Default)]
    pub(crate) struct FakeMusic {
        pub(crate) requests: Mutex<Vec<MusicRequest>>,
        pub(crate) failure: Mutex<Option<ProviderFailure>>,
        /// Holds its answers, to look at a job mid-run.
        pub(crate) gate: Gate,
        /// Stands in for Lyria in place of ElevenLabs Music: a shorter
        /// longest track, and the text it sends beside the track.
        pub(crate) google: bool,
        pub(crate) structure: Mutex<Option<String>>,
        /// Seconds of audio it answers with, in place of the length asked.
        pub(crate) seconds: Mutex<Option<usize>>,
        /// Its longest track, in place of the provider's.
        pub(crate) longest: Mutex<Option<Duration>>,
    }

    impl FakeMusic {
        pub(crate) fn requests(&self) -> Vec<MusicRequest> {
            self.requests.lock().unwrap().clone()
        }

        /// Lyria's stand-in.
        pub(crate) fn google() -> Self {
            Self {
                google: true,
                ..Self::default()
            }
        }

        /// A stand-in for each provider, ElevenLabs first.
        pub(crate) fn both() -> Vec<Arc<dyn MusicGenerator>> {
            vec![Arc::new(Self::default()), Arc::new(Self::google())]
        }
    }

    impl MusicGenerator for FakeMusic {
        fn provider(&self) -> Provider {
            if self.google {
                Provider::Gemini
            } else {
                Provider::ElevenLabs
            }
        }

        fn longest(&self) -> Duration {
            if let Some(longest) = *self.longest.lock().unwrap() {
                return longest;
            }
            if self.google {
                bardo_ai::lyria::LONGEST
            } else {
                bardo_domain::MAX_MUSIC_LENGTH
            }
        }

        fn compose(
            &self,
            _key: &ApiKey,
            request: &MusicRequest,
        ) -> Result<ComposedMusic, ProviderFailure> {
            self.gate.pass();
            self.requests.lock().unwrap().push(request.clone());
            if let Some(failure) = self.failure.lock().unwrap().clone() {
                return Err(failure);
            }
            let seconds = self
                .seconds
                .lock()
                .unwrap()
                .unwrap_or_else(|| request.length.as_secs_f64().ceil().max(1.0) as usize);
            Ok(ComposedMusic {
                audio: PART_AUDIO.repeat(seconds),
                model: if self.google {
                    bardo_ai::lyria::MODEL.into()
                } else {
                    "music-fake".into()
                },
                structure: self.structure.lock().unwrap().clone(),
            })
        }
    }

    /// A tiny PNG, the image of every fake drawing.
    pub(crate) const SCENE_IMAGE: &[u8] =
        include_bytes!("../../ai/tests/fixtures/gemini/scene-16x9.png");

    /// What the fake draws for a persona's look: a 400×600 PNG.
    pub(crate) const LOOK_IMAGE: &[u8] =
        include_bytes!("../../ai/tests/fixtures/gemini/look-2x3.png");

    /// Draws every prompt as `SCENE_IMAGE`; a prompt containing a word in
    /// `declined` is declined, and `failure` wins when set. Keeps the
    /// requests.
    #[derive(Default)]
    pub(crate) struct FakeImages {
        pub(crate) requests: Mutex<Vec<ImageRequest>>,
        pub(crate) declined: Mutex<Vec<String>>,
        pub(crate) failure: Mutex<Option<ProviderFailure>>,
        /// How long each call takes, to catch a job mid-run.
        pub(crate) delay: Mutex<Duration>,
        /// Holds its answers, to look at a job mid-run.
        pub(crate) gate: Gate,
        /// Portraits come back over the look's file limit.
        pub(crate) oversized: std::sync::atomic::AtomicBool,
        /// What every drawing comes back as instead, when set.
        pub(crate) drawing: Mutex<Option<Vec<u8>>>,
        /// The key each drawing was paid with, in order.
        pub(crate) keys: Mutex<Vec<String>>,
        /// The figures asked for (#823), apart from the other pictures.
        pub(crate) figures: Mutex<Vec<bardo_domain::FigureRequest>>,
        /// What the next figures come back as, in order; a drawn one once
        /// there is none left.
        pub(crate) figure_answers: Mutex<std::collections::VecDeque<FigureAnswer>>,
        /// A model its catalog no longer offers for figures.
        pub(crate) no_figures: Mutex<Option<bardo_domain::ImageModelRef>>,
        /// The figure asked for after this many waits while it is set.
        pub(crate) hold_figure: Mutex<Option<usize>>,
    }

    pub(crate) enum FigureAnswer {
        Drawn(Vec<u8>),
        Failed(ProviderFailure),
    }

    impl FakeImages {
        pub(crate) fn figures(&self) -> Vec<bardo_domain::FigureRequest> {
            self.figures.lock().unwrap().clone()
        }

        pub(crate) fn next_figure(&self, answer: FigureAnswer) {
            self.figure_answers.lock().unwrap().push_back(answer);
        }

        pub(crate) fn prompts(&self) -> Vec<String> {
            self.requests
                .lock()
                .unwrap()
                .iter()
                .map(|request| request.prompt.clone())
                .collect()
        }

        /// Declines every prompt containing `word` from now on.
        pub(crate) fn decline(&self, word: &str) {
            self.declined.lock().unwrap().push(word.to_owned());
        }

        /// Draws everything again.
        pub(crate) fn accept_all(&self) {
            self.declined.lock().unwrap().clear();
        }
    }

    impl ImageGenerator for FakeImages {
        fn provider(&self) -> Provider {
            Provider::Gemini
        }

        /// Both providers' catalogs, as the live [`PictureCatalog`] lists
        /// them: Google's first, so the catalog's default is Nano Banana 3.
        fn models(&self) -> Vec<bardo_domain::ImageModel> {
            let mut models = bardo_ai::gemini::image_models();
            models.extend(bardo_ai::openai_images::image_models());
            let out = self.no_figures.lock().unwrap();
            for model in &mut models {
                if out.as_ref() == Some(&model.id) {
                    model.figures = None;
                }
            }
            models
        }

        fn generate(
            &self,
            key: &ApiKey,
            request: &ImageRequest,
        ) -> Result<GeneratedImage, ProviderFailure> {
            // A job only ever sends a model the catalog offers (#573).
            bardo_domain::model_takes(&self.models(), request)
                .expect("a picture job sent a model nobody offers");
            self.keys.lock().unwrap().push(key.expose().to_owned());
            let delay = *self.delay.lock().unwrap();
            std::thread::sleep(delay);
            self.gate.pass();
            self.requests.lock().unwrap().push(request.clone());
            if let Some(failure) = self.failure.lock().unwrap().clone() {
                return Err(failure);
            }
            if let Some(word) = self
                .declined
                .lock()
                .unwrap()
                .iter()
                .find(|word| request.prompt.contains(word.as_str()))
            {
                return Err(ProviderFailure::new(
                    bardo_domain::ProviderFailureKind::Declined,
                    format!("blocked: {word}"),
                ));
            }
            let bytes = if let Some(drawing) = self.drawing.lock().unwrap().clone() {
                drawing
            } else if request.shape == bardo_domain::ImageShape::Portrait {
                let mut look = LOOK_IMAGE.to_vec();
                if self.oversized.load(std::sync::atomic::Ordering::SeqCst) {
                    look.resize(bardo_domain::LOOK_MAX_BYTES as usize + 1, 0);
                }
                look
            } else {
                SCENE_IMAGE.to_vec()
            };
            Ok(GeneratedImage {
                bytes,
                format: ImageFormat::Png,
                // Answers under the provider's own name for the model, as
                // OpenAI's leaves out the quality.
                model: request.model.split('/').next().unwrap_or_default().into(),
                usage: bardo_domain::Metered {
                    input_tokens: 12,
                    output_tokens: 210,
                    image_tokens: 1_680,
                    ..bardo_domain::Metered::default()
                },
            })
        }

        fn draw_figure(
            &self,
            key: &ApiKey,
            request: &bardo_domain::FigureRequest,
        ) -> Result<GeneratedImage, ProviderFailure> {
            bardo_domain::draws_figure(&self.models(), request)
                .expect("a pose sheet job sent a model that draws no figures");
            self.keys.lock().unwrap().push(key.expose().to_owned());
            let before = {
                let mut figures = self.figures.lock().unwrap();
                figures.push(request.clone());
                figures.len() - 1
            };
            while *self.hold_figure.lock().unwrap() == Some(before) {
                std::thread::sleep(Duration::from_millis(2));
            }
            let bytes = match self.figure_answers.lock().unwrap().pop_front() {
                Some(FigureAnswer::Failed(failure)) => return Err(failure),
                Some(FigureAnswer::Drawn(bytes)) => bytes,
                None if request.prompt.contains("the mouth") => figure_png(14),
                None => figure_png(0),
            };
            Ok(GeneratedImage {
                bytes,
                format: ImageFormat::Png,
                model: request.model.clone(),
                usage: bardo_domain::Metered {
                    input_tokens: 1_200,
                    output_tokens: 900,
                    image_tokens: 1_120,
                    ..bardo_domain::Metered::default()
                },
            })
        }
    }

    /// A figure on nothing: a head over a coat, and a mouth as wide open
    /// as `mouth` says.
    pub(crate) fn figure_png(mouth: u32) -> Vec<u8> {
        let mut picture = image::RgbaImage::new(216, 288);
        let mut block = |(x, y, w, h): (u32, u32, u32, u32), color: [u8; 4]| {
            for y in y..y + h {
                for x in x..x + w {
                    picture.put_pixel(x, y, image::Rgba(color));
                }
            }
        };
        block((78, 15, 60, 75), [230, 180, 150, 255]);
        block((58, 90, 100, 198), [60, 80, 120, 255]);
        block((100, 72, 16, 2 + mouth), [90, 20, 20, 255]);
        let mut bytes = Vec::new();
        picture
            .write_to(
                &mut std::io::Cursor::new(&mut bytes),
                image::ImageFormat::Png,
            )
            .unwrap();
        bytes
    }

    /// The bytes of every fake clip: the start of an MP4 file.
    pub(crate) const CLIP: &[u8] = b"\0\0\0\x18ftypmp42\0\0\0\0mp42isom";

    /// What the fake provider returns for an extension (#494).
    pub(crate) const EXTENDED: &[u8] = b"\0\0\0\x18ftypmp42\0\0\0\0mp42more";

    /// One fake request.
    #[derive(Debug, Clone)]
    pub(crate) struct FakeClipRequest {
        pub(crate) request: ClipRequest,
        pub(crate) submission: String,
        /// For a clip edit (#370), what was asked; `request` then holds its
        /// instruction as the prompt and no image.
        pub(crate) edit: Option<bardo_domain::ClipEditRequest>,
        /// For a draft's final (#604), what was asked; `request` then holds
        /// "final" as the prompt and no image.
        pub(crate) final_of: Option<bardo_domain::ClipFinalRequest>,
        /// For an extension (#494), what was asked; `request` then holds
        /// its prompt and no image.
        pub(crate) extend_of: Option<bardo_domain::ClipExtendRequest>,
    }

    /// A provider call a test holds open, as one still on its way when the
    /// job is cancelled or the app closes.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(crate) enum ClipCall {
        /// Handing a scene's image over.
        StageImage,
        /// Submitting a clip: the call that is paid for.
        Submit,
        /// Asking how a request is going.
        Status,
        /// Asking for a request to be cancelled.
        Cancel,
    }

    /// Holds the next call of one kind open until `resume`.
    #[derive(Default)]
    pub(crate) struct Pause {
        at: Mutex<Option<ClipCall>>,
        waiting: std::sync::atomic::AtomicBool,
        resumed: std::sync::atomic::AtomicBool,
    }

    impl Pause {
        /// Waits here when `call` is the one held open.
        fn pass(&self, call: ClipCall) {
            use std::sync::atomic::Ordering::SeqCst;
            if self.at.lock().unwrap().take_if(|at| *at == call).is_none() {
                return;
            }
            self.waiting.store(true, SeqCst);
            while !self.resumed.load(SeqCst) {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        }
    }

    /// A video provider with two models: `fake/range` (3-15 s) and
    /// `fake/choices` (5 or 10 s). Answers every request as running while
    /// `hold` is set, else as done; a prompt containing a word in `failing`
    /// fails at the provider. `submit_failure` makes submissions fail, and
    /// `status_outages` the first status checks.
    /// Resending a submission id returns its first request, as Higgsfield
    /// does with an idempotency key.
    #[derive(Default)]
    pub(crate) struct FakeClips {
        pub(crate) staged: Mutex<Vec<ClipImage>>,
        pub(crate) requests: Mutex<Vec<FakeClipRequest>>,
        pub(crate) polls: Mutex<Vec<String>>,
        pub(crate) hold: std::sync::atomic::AtomicBool,
        /// Requests whose prompt has one of these words are answered while
        /// the others are held.
        pub(crate) not_held: Mutex<Vec<String>>,
        /// Handing an image over fails this way.
        pub(crate) stage_failure: Mutex<Option<ProviderFailure>>,
        pub(crate) failing: Mutex<Vec<String>>,
        pub(crate) submit_failure: Mutex<Option<ProviderFailure>>,
        pub(crate) quote: Mutex<Option<Money>>,
        /// How many status checks fail on the provider's side first.
        pub(crate) status_outages: Mutex<u32>,
        /// How many requests the provider reports as failed first, in the
        /// words adapters use for a `failed` task: an outage's.
        pub(crate) provider_failures: Mutex<u32>,
        /// The provider it stands for; Higgsfield when `None`.
        pub(crate) provider: Option<Provider>,
        /// The key each call was made with, in order.
        pub(crate) keys: Mutex<Vec<String>>,
        /// Starts a new clip on every submission, like a provider without
        /// an idempotency key (the Higgsfield plan).
        pub(crate) no_idempotency: bool,
        /// Cannot list what it started either (Google's video API).
        pub(crate) no_lookup: bool,
        /// Submissions sent, answered or not.
        pub(crate) sends: Mutex<u32>,
        /// How many submissions start a clip and lose the answer.
        pub(crate) lost: Mutex<u32>,
        /// How many submissions are lost before reaching the provider.
        pub(crate) unseen: Mutex<u32>,
        /// Also offers `nameless/one`, a model no rate covers.
        pub(crate) nameless: std::sync::atomic::AtomicBool,
        /// Credit checks and lookups for a lost submission.
        pub(crate) checks: Mutex<u32>,
        pub(crate) lookups: Mutex<u32>,
        /// Looking for a lost submission fails this way.
        pub(crate) lookup_failure: Mutex<Option<ProviderFailure>>,
        /// How many calls the provider refuses the token for first.
        pub(crate) refusals: Mutex<u32>,
        /// A call held open (`pause_at`).
        pub(crate) pause: Pause,
        /// How many downloads of a finished clip answer 404 first, as an
        /// expired link does.
        pub(crate) gone: Mutex<u32>,
        /// The provider no longer knows any request: every status answers
        /// that it is lost.
        pub(crate) forgot: std::sync::atomic::AtomicBool,
        /// Edits clips of up to 15 seconds with either model (#370).
        pub(crate) editing: std::sync::atomic::AtomicBool,
        /// `fake/range` extends clips by 3 to 10 seconds (#494).
        pub(crate) extending: std::sync::atomic::AtomicBool,
        /// The ends of clips handed over to extend.
        pub(crate) staged_tails: Mutex<Vec<bardo_domain::ClipVideo>>,
        /// The seconds its usage says an extension billed; not said when
        /// `None`.
        pub(crate) billed: Mutex<Option<u32>>,
        /// The clips handed over to edit.
        pub(crate) staged_videos: Mutex<Vec<bardo_domain::ClipVideo>>,
        /// `fake/range` has a draft tier (#604), `fake/range-draft`, whose
        /// final is upscaled as `fake/upscale`; with `drafts_finish`,
        /// `fake/range` finishes its own drafts within a day instead.
        pub(crate) drafts: std::sync::atomic::AtomicBool,
        pub(crate) drafts_finish: std::sync::atomic::AtomicBool,
        /// How `fake/range` takes reference pictures (#605); none when
        /// `None`.
        pub(crate) references: Mutex<Option<bardo_domain::ClipReferenceLimits>>,
        /// How `fake/range` takes reference videos (#625); none when `None`.
        pub(crate) video_references: Mutex<Option<bardo_domain::VideoReferenceLimits>>,
        /// The motion guides handed over (#625).
        pub(crate) staged_guides: Mutex<Vec<bardo_domain::ClipVideo>>,
        /// Cancels the requests it has not started (#291).
        pub(crate) cancels: std::sync::atomic::AtomicBool,
        /// Requests whose prompt has one of these words are being made:
        /// too late to cancel them.
        pub(crate) started: Mutex<Vec<String>>,
        /// Asking for a cancel fails this way.
        pub(crate) cancel_failure: Mutex<Option<ProviderFailure>>,
        /// The cancels asked for, and the requests they cancelled.
        pub(crate) cancel_asks: Mutex<Vec<String>>,
        pub(crate) cancelled: Mutex<Vec<String>>,
    }

    impl FakeClips {
        /// The clip edits submitted, in order.
        pub(crate) fn edits(&self) -> Vec<bardo_domain::ClipEditRequest> {
            self.requests
                .lock()
                .unwrap()
                .iter()
                .filter_map(|sent| sent.edit.clone())
                .collect()
        }

        /// The finals of drafts submitted, in order (#604).
        pub(crate) fn finals(&self) -> Vec<bardo_domain::ClipFinalRequest> {
            self.requests
                .lock()
                .unwrap()
                .iter()
                .filter_map(|sent| sent.final_of.clone())
                .collect()
        }

        /// The extensions submitted, in order (#494).
        pub(crate) fn extensions(&self) -> Vec<bardo_domain::ClipExtendRequest> {
            self.requests
                .lock()
                .unwrap()
                .iter()
                .filter_map(|sent| sent.extend_of.clone())
                .collect()
        }

        /// Gives `fake/range` a draft tier from now on (#604).
        pub(crate) fn offer_drafts(&self, finishes: bool) {
            self.drafts_finish
                .store(finishes, std::sync::atomic::Ordering::SeqCst);
            self.drafts.store(true, std::sync::atomic::Ordering::SeqCst);
        }

        /// Cancels requests from now on, but for those whose prompt has
        /// one of the words `started`.
        pub(crate) fn cancel_unless(&self, started: &[&str]) {
            *self.started.lock().unwrap() = started.iter().map(|word| (*word).to_owned()).collect();
            self.cancels
                .store(true, std::sync::atomic::Ordering::SeqCst);
        }

        /// The cancels asked for so far, in order.
        pub(crate) fn cancel_asks(&self) -> Vec<String> {
            self.cancel_asks.lock().unwrap().clone()
        }

        /// Edits clips from now on.
        pub(crate) fn edit_clips(&self) {
            self.editing
                .store(true, std::sync::atomic::Ordering::SeqCst);
        }

        pub(crate) fn submissions(&self) -> Vec<ClipRequest> {
            self.requests
                .lock()
                .unwrap()
                .iter()
                .map(|sent| sent.request.clone())
                .collect()
        }

        pub(crate) fn hold(&self, hold: bool) {
            self.hold.store(hold, std::sync::atomic::Ordering::SeqCst);
        }

        /// Holds every request but the ones whose prompt has one of
        /// `words`.
        pub(crate) fn hold_unless(&self, words: &[&str]) {
            *self.not_held.lock().unwrap() = words.iter().map(|word| (*word).to_owned()).collect();
            self.hold(true);
        }

        /// Holds the next `call` open until `resume`.
        pub(crate) fn pause_at(&self, call: ClipCall) {
            *self.pause.at.lock().unwrap() = Some(call);
        }

        /// Whether the call held open was made and waits.
        pub(crate) fn paused(&self) -> bool {
            self.pause.waiting.load(std::sync::atomic::Ordering::SeqCst)
        }

        /// Lets the call held open go on.
        pub(crate) fn resume(&self) {
            self.pause
                .resumed
                .store(true, std::sync::atomic::Ordering::SeqCst);
        }

        /// Fails every request whose prompt contains `word` from now on.
        pub(crate) fn fail(&self, word: &str) {
            self.failing.lock().unwrap().push(word.to_owned());
        }

        pub(crate) fn succeed_all(&self) {
            self.failing.lock().unwrap().clear();
        }

        /// Counts the call down from `count`: `true` while it was above 0.
        fn take(count: &Mutex<u32>) -> bool {
            let mut count = count.lock().unwrap();
            let take = *count > 0;
            *count = count.saturating_sub(1);
            take
        }

        fn refused(&self) -> Result<(), ProviderFailure> {
            if Self::take(&self.refusals) {
                return Err(ProviderFailure::new(
                    bardo_domain::ProviderFailureKind::Rejected,
                    "the server refused the access token",
                ));
            }
            Ok(())
        }
    }

    impl ClipGenerator for FakeClips {
        fn provider(&self) -> Provider {
            self.provider.unwrap_or(Provider::Higgsfield)
        }

        fn models(&self) -> Vec<ClipModel> {
            let mut models = vec![
                ClipModel {
                    references: *self.references.lock().unwrap(),
                    id: ClipModelRef::new(self.provider(), "fake/range").unwrap(),
                    name: "Fake Range".into(),
                    durations: ClipDurations::Range { min: 3, max: 15 },
                    ends_on_frame: true,
                    draft: self
                        .drafts
                        .load(std::sync::atomic::Ordering::SeqCst)
                        .then(|| {
                            let finishes =
                                self.drafts_finish.load(std::sync::atomic::Ordering::SeqCst);
                            bardo_domain::ClipDraftTier {
                                model: ClipModelRef::new(self.provider(), "fake/range-draft")
                                    .unwrap(),
                                resolution: "480p",
                                final_way: if finishes {
                                    bardo_domain::DraftFinal::Finishes
                                } else {
                                    bardo_domain::DraftFinal::Upscale
                                },
                                final_model: ClipModelRef::new(
                                    self.provider(),
                                    if finishes {
                                        "fake/range"
                                    } else {
                                        "fake/upscale"
                                    },
                                )
                                .unwrap(),
                                lifetime: finishes.then(|| Duration::from_secs(86_400)),
                            }
                        }),
                },
                ClipModel {
                    references: None,
                    id: ClipModelRef::new(self.provider(), "fake/choices").unwrap(),
                    name: "Fake Choices".into(),
                    durations: ClipDurations::Choices(vec![5, 10]),
                    ends_on_frame: false,
                    draft: None,
                },
            ];
            if self.nameless.load(std::sync::atomic::Ordering::SeqCst) {
                models.push(ClipModel {
                    references: None,
                    id: ClipModelRef::new(self.provider(), "nameless/one").unwrap(),
                    name: "Nameless One".into(),
                    durations: ClipDurations::Range { min: 3, max: 15 },
                    ends_on_frame: false,
                    draft: None,
                });
            }
            models
        }

        fn stage_image(
            &self,
            key: &ApiKey,
            image: &ClipImage,
        ) -> Result<StagedImage, ProviderFailure> {
            self.keys.lock().unwrap().push(key.expose().to_owned());
            self.pause.pass(ClipCall::StageImage);
            if let Some(failure) = self.stage_failure.lock().unwrap().clone() {
                return Err(failure);
            }
            let mut staged = self.staged.lock().unwrap();
            staged.push(image.clone());
            Ok(StagedImage(format!("https://fake/image-{}", staged.len())))
        }

        fn submit(
            &self,
            key: &ApiKey,
            request: &ClipRequest,
            submission: &str,
        ) -> Result<ClipSubmission, ProviderFailure> {
            self.keys.lock().unwrap().push(key.expose().to_owned());
            self.refused()?;
            // As every adapter does: a last frame goes only to a model
            // that ends on one.
            let ends_on_frame = self
                .models()
                .iter()
                .any(|model| model.id.model() == request.model && model.ends_on_frame);
            if request.last.is_some() && !ends_on_frame {
                return Err(bardo_domain::no_last_frame(&request.model));
            }
            if let Some(failure) = self.submit_failure.lock().unwrap().clone() {
                return Err(failure);
            }
            *self.sends.lock().unwrap() += 1;
            self.pause.pass(ClipCall::Submit);
            // What each kind of provider answers when it cannot say: one
            // that recognizes a repeated submission lets the queue send it
            // again; one that does not says it may have started.
            let timed_out = || {
                let kind = if self.no_idempotency {
                    bardo_domain::ProviderFailureKind::AnswerLost
                } else {
                    bardo_domain::ProviderFailureKind::Unreachable
                };
                Err(ProviderFailure::new(kind, "timed out reading the answer"))
            };
            if Self::take(&self.unseen) {
                return timed_out();
            }
            let mut requests = self.requests.lock().unwrap();
            let earlier = requests
                .iter()
                .position(|sent| sent.submission == submission)
                .filter(|_| !self.no_idempotency);
            let index = match earlier {
                Some(index) => index,
                None => {
                    requests.push(FakeClipRequest {
                        request: request.clone(),
                        submission: submission.to_owned(),
                        edit: None,
                        final_of: None,
                        extend_of: None,
                    });
                    requests.len() - 1
                }
            };
            if Self::take(&self.lost) {
                return timed_out();
            }
            Ok(ClipSubmission {
                handle: ClipHandle(format!("req-{index}")),
                quote: *self.quote.lock().unwrap(),
            })
        }

        fn dedupes_submissions(&self) -> bool {
            !self.no_idempotency
        }

        fn clip_editing(&self) -> Option<bardo_domain::ClipEditing> {
            self.editing
                .load(std::sync::atomic::Ordering::SeqCst)
                .then(|| bardo_domain::ClipEditing {
                    models: self.models().into_iter().map(|model| model.id).collect(),
                    shortest: Duration::from_secs(3),
                    longest: Duration::from_secs(15),
                })
        }

        fn clip_extending(&self) -> Option<bardo_domain::ClipExtending> {
            self.extending
                .load(std::sync::atomic::Ordering::SeqCst)
                .then(|| bardo_domain::ClipExtending {
                    models: vec![self.models()[0].id.clone()],
                    durations: ClipDurations::Range { min: 3, max: 10 },
                    context: Duration::from_secs(10),
                })
        }

        fn stage_video_to_extend(
            &self,
            key: &ApiKey,
            video: &bardo_domain::ClipVideo,
        ) -> Result<bardo_domain::StagedVideo, ProviderFailure> {
            self.keys.lock().unwrap().push(key.expose().to_owned());
            if let Some(failure) = self.stage_failure.lock().unwrap().clone() {
                return Err(failure);
            }
            let mut staged = self.staged_tails.lock().unwrap();
            staged.push(video.clone());
            Ok(bardo_domain::StagedVideo(format!(
                "https://fake/tail-{}",
                staged.len()
            )))
        }

        fn submit_extend(
            &self,
            key: &ApiKey,
            request: &bardo_domain::ClipExtendRequest,
            submission: &str,
        ) -> Result<ClipSubmission, ProviderFailure> {
            // Taken as any clip is, then marked as an extension.
            let submitted = self.submit(
                key,
                &ClipRequest {
                    references: Vec::new(),
                    model: request.model.clone(),
                    prompt: request.prompt.clone(),
                    image: StagedImage(request.video.0.clone()),
                    first_frame: ClipImage {
                        bytes: Vec::new(),
                        format: bardo_domain::ImageFormat::Png,
                    },
                    seconds: request.seconds,
                    aspect: request.aspect,
                    last: None,
                    guide: None,
                },
                submission,
            );
            for sent in self.requests.lock().unwrap().iter_mut() {
                if sent.submission == submission {
                    sent.extend_of = Some(request.clone());
                }
            }
            submitted
        }

        fn billed_seconds(
            &self,
            _key: &ApiKey,
            _model: &str,
            _handle: &ClipHandle,
        ) -> Result<Option<u32>, ProviderFailure> {
            Ok(*self.billed.lock().unwrap())
        }

        fn reference_videos(&self, model: &str) -> Option<bardo_domain::VideoReferenceLimits> {
            (model == "fake/range")
                .then(|| *self.video_references.lock().unwrap())
                .flatten()
        }

        fn stage_reference_video(
            &self,
            key: &ApiKey,
            video: &bardo_domain::ClipVideo,
        ) -> Result<bardo_domain::StagedVideo, ProviderFailure> {
            self.keys.lock().unwrap().push(key.expose().to_owned());
            let mut staged = self.staged_guides.lock().unwrap();
            staged.push(video.clone());
            Ok(bardo_domain::StagedVideo(format!(
                "https://fake/guide-{}",
                staged.len()
            )))
        }

        fn stage_video(
            &self,
            key: &ApiKey,
            video: &bardo_domain::ClipVideo,
        ) -> Result<bardo_domain::StagedVideo, ProviderFailure> {
            self.keys.lock().unwrap().push(key.expose().to_owned());
            if self.clip_editing().is_none() {
                return Err(bardo_domain::no_clip_edit(self.provider()));
            }
            if let Some(failure) = self.stage_failure.lock().unwrap().clone() {
                return Err(failure);
            }
            let mut staged = self.staged_videos.lock().unwrap();
            staged.push(video.clone());
            Ok(bardo_domain::StagedVideo(format!(
                "https://fake/video-{}",
                staged.len()
            )))
        }

        fn submit_edit(
            &self,
            key: &ApiKey,
            request: &bardo_domain::ClipEditRequest,
            submission: &str,
        ) -> Result<ClipSubmission, ProviderFailure> {
            self.keys.lock().unwrap().push(key.expose().to_owned());
            if self.clip_editing().is_none() {
                return Err(bardo_domain::no_clip_edit(self.provider()));
            }
            if let Some(failure) = self.submit_failure.lock().unwrap().clone() {
                return Err(failure);
            }
            *self.sends.lock().unwrap() += 1;
            self.pause.pass(ClipCall::Submit);
            if Self::take(&self.unseen) {
                return Err(ProviderFailure::new(
                    bardo_domain::ProviderFailureKind::AnswerLost,
                    "timed out reading the answer",
                ));
            }
            let mut requests = self.requests.lock().unwrap();
            requests.push(FakeClipRequest {
                request: ClipRequest {
                    references: Vec::new(),
                    model: request.model.clone(),
                    prompt: request.instruction.clone(),
                    image: StagedImage(request.video.0.clone()),
                    first_frame: ClipImage {
                        bytes: Vec::new(),
                        format: bardo_domain::ImageFormat::Png,
                    },
                    seconds: request.seconds,
                    aspect: request.aspect,
                    last: None,
                    guide: None,
                },
                submission: submission.to_owned(),
                edit: Some(request.clone()),
                final_of: None,
                extend_of: None,
            });
            let index = requests.len() - 1;
            if Self::take(&self.lost) {
                return Err(ProviderFailure::new(
                    bardo_domain::ProviderFailureKind::AnswerLost,
                    "timed out reading the answer",
                ));
            }
            Ok(ClipSubmission {
                handle: ClipHandle(format!("req-{index}")),
                quote: *self.quote.lock().unwrap(),
            })
        }

        fn submit_final(
            &self,
            key: &ApiKey,
            request: &bardo_domain::ClipFinalRequest,
            submission: &str,
        ) -> Result<ClipSubmission, ProviderFailure> {
            self.keys.lock().unwrap().push(key.expose().to_owned());
            if !self.drafts.load(std::sync::atomic::Ordering::SeqCst) {
                return Err(bardo_domain::no_draft_final(self.provider()));
            }
            if let Some(failure) = self.submit_failure.lock().unwrap().clone() {
                return Err(failure);
            }
            *self.sends.lock().unwrap() += 1;
            let mut requests = self.requests.lock().unwrap();
            requests.push(FakeClipRequest {
                request: ClipRequest {
                    references: Vec::new(),
                    model: request.model.clone(),
                    prompt: "final".into(),
                    image: StagedImage(request.draft.0.clone()),
                    first_frame: ClipImage {
                        bytes: Vec::new(),
                        format: bardo_domain::ImageFormat::Png,
                    },
                    seconds: request.seconds,
                    aspect: request.aspect,
                    last: None,
                    guide: None,
                },
                submission: submission.to_owned(),
                edit: None,
                final_of: Some(request.clone()),
                extend_of: None,
            });
            Ok(ClipSubmission {
                handle: ClipHandle(format!("req-{}", requests.len() - 1)),
                quote: *self.quote.lock().unwrap(),
            })
        }

        fn lists_submissions(&self) -> bool {
            !self.no_lookup
        }

        fn check_submit(
            &self,
            key: &ApiKey,
            _request: &ClipRequest,
        ) -> Result<(), ProviderFailure> {
            self.keys.lock().unwrap().push(key.expose().to_owned());
            *self.checks.lock().unwrap() += 1;
            Ok(())
        }

        fn find_submitted(
            &self,
            key: &ApiKey,
            request: &ClipRequest,
        ) -> Result<Option<ClipHandle>, ProviderFailure> {
            self.keys.lock().unwrap().push(key.expose().to_owned());
            *self.lookups.lock().unwrap() += 1;
            if let Some(failure) = self.lookup_failure.lock().unwrap().clone() {
                return Err(failure);
            }
            Ok(self
                .requests
                .lock()
                .unwrap()
                .iter()
                .position(|sent| sent.request.image == request.image)
                .map(|index| ClipHandle(format!("req-{index}"))))
        }

        fn status(&self, key: &ApiKey, handle: &ClipHandle) -> Result<ClipStatus, ProviderFailure> {
            self.keys.lock().unwrap().push(key.expose().to_owned());
            self.refused()?;
            self.polls.lock().unwrap().push(handle.0.clone());
            let mut outages = self.status_outages.lock().unwrap();
            if *outages > 0 {
                *outages -= 1;
                return Err(ProviderFailure::new(
                    bardo_domain::ProviderFailureKind::ProviderDown,
                    "HTTP 503",
                ));
            }
            drop(outages);
            let index: usize = handle.0.trim_start_matches("req-").parse().unwrap();
            let prompt = self.requests.lock().unwrap()[index].request.prompt.clone();
            self.pause.pass(ClipCall::Status);
            if self.cancelled.lock().unwrap().contains(&handle.0) {
                return Ok(ClipStatus::Failed(ProviderFailure::new(
                    bardo_domain::ProviderFailureKind::Unexpected,
                    "the request was cancelled",
                )));
            }
            let held = self.hold.load(std::sync::atomic::Ordering::SeqCst)
                && !self
                    .not_held
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|word| prompt.contains(word.as_str()));
            if held {
                return Ok(ClipStatus::Running);
            }
            if Self::take(&self.provider_failures) {
                return Ok(ClipStatus::Failed(ProviderFailure::new(
                    bardo_domain::ProviderFailureKind::ProviderDown,
                    "the task failed",
                )));
            }
            if self.forgot.load(std::sync::atomic::Ordering::SeqCst) {
                return Ok(ClipStatus::Lost(ProviderFailure::new(
                    bardo_domain::ProviderFailureKind::Unexpected,
                    "the provider does not know this request",
                )));
            }
            if let Some(word) = self
                .failing
                .lock()
                .unwrap()
                .iter()
                .find(|word| prompt.contains(word.as_str()))
            {
                return Ok(ClipStatus::Failed(ProviderFailure::new(
                    bardo_domain::ProviderFailureKind::Unexpected,
                    format!("could not make the clip: {word}"),
                )));
            }
            Ok(ClipStatus::Done {
                video: format!("https://fake/{}.mp4", handle.0),
            })
        }

        fn cancels_requests(&self) -> bool {
            self.cancels.load(std::sync::atomic::Ordering::SeqCst)
        }

        fn cancel(
            &self,
            key: &ApiKey,
            handle: &ClipHandle,
        ) -> Result<bardo_domain::RequestCancel, ProviderFailure> {
            self.keys.lock().unwrap().push(key.expose().to_owned());
            self.cancel_asks.lock().unwrap().push(handle.0.clone());
            self.pause.pass(ClipCall::Cancel);
            if let Some(failure) = self.cancel_failure.lock().unwrap().clone() {
                return Err(failure);
            }
            let index: usize = handle.0.trim_start_matches("req-").parse().unwrap();
            let prompt = self.requests.lock().unwrap()[index].request.prompt.clone();
            let started = self.started.lock().unwrap();
            if started.iter().any(|word| prompt.contains(word.as_str())) {
                return Ok(bardo_domain::RequestCancel::Kept);
            }
            self.cancelled.lock().unwrap().push(handle.0.clone());
            Ok(bardo_domain::RequestCancel::Cancelled)
        }

        fn download(&self, key: &ApiKey, video: &str) -> Result<GeneratedClip, ProviderFailure> {
            self.keys.lock().unwrap().push(key.expose().to_owned());
            if Self::take(&self.gone) {
                return Err(ProviderFailure::new(
                    bardo_domain::ProviderFailureKind::Unexpected,
                    "HTTP 404",
                ));
            }
            let extended = self
                .requests
                .lock()
                .unwrap()
                .iter()
                .enumerate()
                .any(|(index, sent)| {
                    sent.extend_of.is_some() && video == format!("https://fake/req-{index}.mp4")
                });
            Ok(GeneratedClip {
                bytes: if extended { EXTENDED } else { CLIP }.to_vec(),
            })
        }

        fn poll_delay(&self, _polls: u32) -> Duration {
            Duration::from_millis(1)
        }
    }

    /// Public statistics from a table the test fills; remembers each call.
    #[derive(Default)]
    pub(crate) struct FakeVideoStats {
        pub(crate) found: Mutex<Vec<bardo_domain::VideoStatistics>>,
        pub(crate) calls: Mutex<Vec<Vec<String>>>,
        /// The calls made with a connected channel's token, also in
        /// `calls`.
        pub(crate) owned: Mutex<Vec<Vec<String>>>,
        pub(crate) failure: Mutex<Option<ProviderFailure>>,
        /// Fails only the reads made with a channel's token.
        pub(crate) owned_failure: Mutex<Option<ProviderFailure>>,
        /// While set, calls wait (a test can catch a sync running).
        pub(crate) hold: std::sync::atomic::AtomicBool,
    }

    impl FakeVideoStats {
        /// The post's statistics from now on, replacing earlier ones.
        pub(crate) fn set(&self, post_id: &str, views: u64, likes: Option<u64>) {
            let mut found = self.found.lock().unwrap();
            found.retain(|stats| stats.post_id != post_id);
            found.push(bardo_domain::VideoStatistics {
                post_id: post_id.to_owned(),
                published_at: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(1_790_000_000)),
                views,
                likes,
                comments: Some(views / 100),
            });
        }

        pub(crate) fn calls(&self) -> Vec<Vec<String>> {
            self.calls.lock().unwrap().clone()
        }

        pub(crate) fn owned(&self) -> Vec<Vec<String>> {
            self.owned.lock().unwrap().clone()
        }
    }

    impl FakeVideoStats {
        fn answer(
            &self,
            ids: &[&str],
        ) -> Result<Vec<bardo_domain::VideoStatistics>, ProviderFailure> {
            while self.hold.load(std::sync::atomic::Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(2));
            }
            self.calls
                .lock()
                .unwrap()
                .push(ids.iter().map(|id| (*id).to_owned()).collect());
            if let Some(failure) = self.failure.lock().unwrap().clone() {
                return Err(failure);
            }
            Ok(self
                .found
                .lock()
                .unwrap()
                .iter()
                .filter(|stats| ids.contains(&stats.post_id.as_str()))
                .cloned()
                .collect())
        }
    }

    impl bardo_domain::VideoStats for FakeVideoStats {
        fn statistics(
            &self,
            _key: &ApiKey,
            ids: &[&str],
        ) -> Result<Vec<bardo_domain::VideoStatistics>, ProviderFailure> {
            self.answer(ids)
        }

        fn owned_statistics(
            &self,
            _access_token: &bardo_domain::SecretText,
            ids: &[&str],
        ) -> Result<Vec<bardo_domain::VideoStatistics>, ProviderFailure> {
            self.owned
                .lock()
                .unwrap()
                .push(ids.iter().map(|id| (*id).to_owned()).collect());
            if let Some(failure) = self.owned_failure.lock().unwrap().clone() {
                return Err(failure);
            }
            self.answer(ids)
        }
    }

    /// One deletion asked of [`FakeYouTubeData`].
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub(crate) enum YouTubeDataCall {
        /// The upkeep, with the accounts it kept authorized.
        Expired(Vec<bardo_domain::NetworkAccountId>),
        Account(bardo_domain::NetworkAccountId),
        All,
    }

    /// Records each deletion of YouTube data; deletes nothing. The stored
    /// privacy policy reads accepted unless `unaccepted` is set.
    #[derive(Default)]
    pub(crate) struct FakeYouTubeData {
        pub(crate) calls: Mutex<Vec<YouTubeDataCall>>,
        pub(crate) unaccepted: std::sync::atomic::AtomicBool,
    }

    impl FakeYouTubeData {
        pub(crate) fn calls(&self) -> Vec<YouTubeDataCall> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl bardo_domain::YouTubeDataStore for FakeYouTubeData {
        fn forget_expired(
            &self,
            _: bardo_domain::ProfileId,
            rule: &bardo_domain::YouTubeRetention,
        ) -> Result<bardo_domain::Forgotten, bardo_domain::RepositoryError> {
            self.calls
                .lock()
                .unwrap()
                .push(YouTubeDataCall::Expired(rule.authorized.clone()));
            Ok(bardo_domain::Forgotten::default())
        }

        fn forget_account(
            &self,
            account: bardo_domain::NetworkAccountId,
            _: SystemTime,
        ) -> Result<bardo_domain::Forgotten, bardo_domain::RepositoryError> {
            self.calls
                .lock()
                .unwrap()
                .push(YouTubeDataCall::Account(account));
            Ok(bardo_domain::Forgotten::default())
        }

        fn forget_all(
            &self,
            _: bardo_domain::ProfileId,
        ) -> Result<bardo_domain::Forgotten, bardo_domain::RepositoryError> {
            self.calls.lock().unwrap().push(YouTubeDataCall::All);
            Ok(bardo_domain::Forgotten {
                research: 1,
                ..bardo_domain::Forgotten::default()
            })
        }

        fn privacy_accepted(
            &self,
            _: bardo_domain::ProfileId,
        ) -> Result<bool, bardo_domain::RepositoryError> {
            Ok(!self.unaccepted.load(std::sync::atomic::Ordering::SeqCst))
        }
    }

    /// Answers owner reports from what a test set per video, and keeps
    /// every call.
    #[derive(Default)]
    pub(crate) struct FakeAnalytics {
        pub(crate) reports: Mutex<HashMap<String, bardo_domain::VideoReport>>,
        /// Money reports answer 403.
        pub(crate) not_monetized: std::sync::atomic::AtomicBool,
        pub(crate) failure: Mutex<Option<bardo_domain::AnalyticsError>>,
        /// (video, money asked) per report; video per curve.
        pub(crate) calls: Mutex<Vec<(String, bool)>>,
        pub(crate) curves: Mutex<Vec<String>>,
        /// The token each call carried.
        pub(crate) tokens: Mutex<Vec<String>>,
    }

    impl FakeAnalytics {
        /// `views` for `video`, the other numbers derived from them.
        pub(crate) fn set(&self, video: &str, views: u64) {
            self.reports.lock().unwrap().insert(
                video.to_owned(),
                bardo_domain::VideoReport {
                    views,
                    engaged_views: views * 7 / 10,
                    minutes_watched: views / 4,
                    average_view_seconds: 33,
                    average_view_share: bardo_domain::Share::of_percent(62.5),
                    money: None,
                },
            );
        }

        pub(crate) fn calls(&self) -> Vec<(String, bool)> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl bardo_domain::OwnerAnalytics for FakeAnalytics {
        fn network(&self) -> bardo_domain::Network {
            bardo_domain::Network::YouTube
        }

        fn video_report(
            &self,
            token: &bardo_domain::SecretText,
            video: &str,
            _: &bardo_domain::ReportPeriod,
            money: bool,
        ) -> Result<Option<bardo_domain::VideoReport>, bardo_domain::AnalyticsError> {
            self.calls.lock().unwrap().push((video.to_owned(), money));
            self.tokens.lock().unwrap().push(token.expose().to_owned());
            if let Some(failure) = self.failure.lock().unwrap().clone() {
                return Err(failure);
            }
            if money && self.not_monetized.load(std::sync::atomic::Ordering::SeqCst) {
                return Err(bardo_domain::AnalyticsError::new(
                    bardo_domain::AnalyticsErrorKind::Forbidden,
                    "HTTP 403: forbidden",
                ));
            }
            Ok(self
                .reports
                .lock()
                .unwrap()
                .get(video)
                .map(|report| bardo_domain::VideoReport {
                    money: money.then(|| bardo_domain::MoneyReport {
                        revenue: Money::from_micros(report.views * 2_000),
                        cpm: Money::from_cents(410),
                        playback_cpm: Money::from_cents(380),
                    }),
                    ..*report
                }))
        }

        fn retention(
            &self,
            _: &bardo_domain::SecretText,
            video: &str,
            _: &bardo_domain::ReportPeriod,
        ) -> Result<Vec<bardo_domain::RetentionPoint>, bardo_domain::AnalyticsError> {
            self.curves.lock().unwrap().push(video.to_owned());
            let share = bardo_domain::Share::from_ten_thousandths;
            Ok((1..=100)
                .map(|i| bardo_domain::RetentionPoint {
                    elapsed: share(i * 100),
                    watch: share(11_000 - i * 80),
                    relative: Some(share(5_500)),
                })
                .collect())
        }
    }

    /// Instagram or TikTok post numbers of a connected account.
    pub(crate) struct FakeInsights {
        network: bardo_domain::Network,
        batch: usize,
        /// Numbers per post id; a post left out is not the account's.
        pub(crate) posts: Mutex<HashMap<String, bardo_domain::PostNumbers>>,
        /// The account's media listing, in pages.
        pub(crate) media: Mutex<Vec<bardo_domain::MediaPage>>,
        pub(crate) failure: Mutex<Option<bardo_domain::AnalyticsError>>,
        /// The posts of each read; the cursor of each listed page.
        pub(crate) reads: Mutex<Vec<Vec<String>>>,
        pub(crate) pages: Mutex<Vec<Option<String>>>,
        /// The token each call carried.
        pub(crate) tokens: Mutex<Vec<String>>,
    }

    impl FakeInsights {
        pub(crate) fn instagram() -> Self {
            Self::of(bardo_domain::Network::InstagramReels, 1)
        }

        pub(crate) fn tiktok() -> Self {
            Self::of(bardo_domain::Network::TikTok, 20)
        }

        fn of(network: bardo_domain::Network, batch: usize) -> Self {
            Self {
                network,
                batch,
                posts: Mutex::default(),
                media: Mutex::default(),
                failure: Mutex::default(),
                reads: Mutex::default(),
                pages: Mutex::default(),
                tokens: Mutex::default(),
            }
        }

        /// `views` for `post`, the other numbers derived from them.
        pub(crate) fn set(&self, post: &str, views: u64) {
            self.set_numbers(
                post,
                bardo_domain::PostNumbers {
                    views: Some(views),
                    likes: Some(views / 10),
                    comments: Some(views / 100),
                    insights: bardo_domain::Insights {
                        shares: Some(views / 50),
                        ..bardo_domain::Insights::default()
                    },
                    posted_at: None,
                },
            );
        }

        pub(crate) fn set_numbers(&self, post: &str, numbers: bardo_domain::PostNumbers) {
            self.posts.lock().unwrap().insert(post.to_owned(), numbers);
        }

        /// Lists `(media id, shortcode)` on one page.
        pub(crate) fn list(&self, media: &[(&str, &str)]) {
            self.media.lock().unwrap().push(bardo_domain::MediaPage {
                items: media
                    .iter()
                    .map(|(id, code)| bardo_domain::MediaItem {
                        id: (*id).to_owned(),
                        permalink: Some(format!("https://www.instagram.com/reel/{code}/")),
                        shortcode: Some((*code).to_owned()),
                        posted_at: None,
                    })
                    .collect(),
                next: None,
            });
        }

        pub(crate) fn reads(&self) -> Vec<Vec<String>> {
            self.reads.lock().unwrap().clone()
        }

        pub(crate) fn pages(&self) -> Vec<Option<String>> {
            self.pages.lock().unwrap().clone()
        }
    }

    impl bardo_domain::InsightsReader for FakeInsights {
        fn network(&self) -> bardo_domain::Network {
            self.network
        }

        fn batch(&self) -> usize {
            self.batch
        }

        fn read(
            &self,
            token: &bardo_domain::SecretText,
            posts: &[&str],
        ) -> Result<Vec<(String, bardo_domain::PostNumbers)>, bardo_domain::AnalyticsError>
        {
            self.reads
                .lock()
                .unwrap()
                .push(posts.iter().map(|post| (*post).to_owned()).collect());
            self.tokens.lock().unwrap().push(token.expose().to_owned());
            if let Some(failure) = self.failure.lock().unwrap().clone() {
                return Err(failure);
            }
            let known = self.posts.lock().unwrap();
            Ok(posts
                .iter()
                .filter_map(|post| {
                    known
                        .get(*post)
                        .map(|numbers| ((*post).to_owned(), *numbers))
                })
                .collect())
        }

        fn media_page(
            &self,
            token: &bardo_domain::SecretText,
            _: &str,
            after: Option<&str>,
        ) -> Result<bardo_domain::MediaPage, bardo_domain::AnalyticsError> {
            self.pages.lock().unwrap().push(after.map(str::to_owned));
            self.tokens.lock().unwrap().push(token.expose().to_owned());
            let page = after.map_or(0, |cursor| cursor.parse().unwrap_or(usize::MAX));
            let media = self.media.lock().unwrap();
            let Some(found) = media.get(page) else {
                return Ok(bardo_domain::MediaPage::default());
            };
            Ok(bardo_domain::MediaPage {
                items: found.items.clone(),
                next: (page + 1 < media.len()).then(|| (page + 1).to_string()),
            })
        }
    }

    /// The bytes every fake performed take downloads as; tests teach the
    /// fake ffprobe to read them.
    pub(crate) const TAKE: &[u8] = b"performed-take";

    /// A take model that makes takes without the network: a Kling-like
    /// motion control model (Recording, no draft) and a Seedance-like
    /// video edit (Mesh and Depth, 480p drafts). Keeps what was staged,
    /// quoted and submitted; resending a submission id returns its first
    /// request, as Higgsfield does with an idempotency key.
    #[derive(Default)]
    pub(crate) struct FakeTakes {
        /// The mime type and size of each file staged.
        pub(crate) staged: Mutex<Vec<(String, usize)>>,
        pub(crate) quotes: Mutex<u32>,
        pub(crate) requests: Mutex<Vec<(TakeRequest, String)>>,
        pub(crate) polls: Mutex<Vec<String>>,
        pub(crate) hold: std::sync::atomic::AtomicBool,
        /// Higgsfield's moderation refuses every request while set.
        pub(crate) refuse: std::sync::atomic::AtomicBool,
        /// Every request fails on Higgsfield's side while set.
        pub(crate) fail: std::sync::atomic::AtomicBool,
        pub(crate) quote: Mutex<Option<Money>>,
        /// What a cancel is answered with; it cancels none when `None`
        /// (#291).
        pub(crate) cancel: Mutex<Option<bardo_domain::RequestCancel>>,
        /// The cancels asked for.
        pub(crate) cancel_asks: Mutex<Vec<String>>,
    }

    impl FakeTakes {
        pub(crate) const MOTION: &str = "fake/motion-control";
        pub(crate) const EDIT: &str = "fake/video-edit";

        pub(crate) fn submissions(&self) -> Vec<TakeRequest> {
            self.requests
                .lock()
                .unwrap()
                .iter()
                .map(|(request, _)| request.clone())
                .collect()
        }

        /// The video edit model, as a take picks it.
        pub(crate) fn edit() -> ClipModelRef {
            ClipModelRef::new(Provider::Higgsfield, Self::EDIT).unwrap()
        }

        pub(crate) fn hold(&self, hold: bool) {
            self.hold.store(hold, std::sync::atomic::Ordering::SeqCst);
        }
    }

    impl TakeGenerator for FakeTakes {
        fn provider(&self) -> Provider {
            Provider::Higgsfield
        }

        fn models(&self) -> Vec<TakeModel> {
            let tier = |resolution: Option<&str>, height| TakeTier {
                resolution: resolution.map(str::to_owned),
                height,
                model: None,
            };
            let model = |name: &str, label: &str, modes: Vec<TakeMode>, draft| TakeModel {
                id: ClipModelRef::new(Provider::Higgsfield, name).unwrap(),
                name: label.into(),
                modes,
                draft,
                final_tier: tier(None, 1080),
                finishes_draft: false,
                draft_lifetime: None,
                look_assets: false,
                token_frame_rate: None,
                keeps_framing: false,
                min_length: Duration::from_secs(3),
                max_length: Duration::from_secs(30),
                max_video_bytes: 100_000_000,
                max_image_bytes: 10_000_000,
                video_limits: None,
            };
            let mut edit = model(
                Self::EDIT,
                "Fake Video Edit",
                vec![TakeMode::Mesh, TakeMode::Depth],
                Some(tier(Some("480p"), 480)),
            );
            edit.final_tier = tier(Some("1080p"), 1080);
            edit.keeps_framing = true;
            vec![
                model(
                    Self::MOTION,
                    "Fake Motion Control",
                    vec![TakeMode::Recording],
                    None,
                ),
                edit,
            ]
        }

        fn stage(
            &self,
            _key: &ApiKey,
            input: TakeInput<'_>,
        ) -> Result<StagedFile, ProviderFailure> {
            let mut staged = self.staged.lock().unwrap();
            staged.push((input.mime.to_owned(), input.bytes.len()));
            Ok(StagedFile(format!("https://fake/input-{}", staged.len())))
        }

        fn quote(&self, _key: &ApiKey, _request: &TakeRequest) -> Option<Money> {
            *self.quotes.lock().unwrap() += 1;
            *self.quote.lock().unwrap()
        }

        fn submit(
            &self,
            _key: &ApiKey,
            request: &TakeRequest,
            submission: &str,
        ) -> Result<ClipHandle, ProviderFailure> {
            let mut requests = self.requests.lock().unwrap();
            let index = match requests.iter().position(|(_, sent)| sent == submission) {
                Some(index) => index,
                None => {
                    requests.push((request.clone(), submission.to_owned()));
                    requests.len() - 1
                }
            };
            Ok(ClipHandle(format!("take-{index}")))
        }

        fn status(
            &self,
            _key: &ApiKey,
            handle: &ClipHandle,
        ) -> Result<TakeStatus, ProviderFailure> {
            self.polls.lock().unwrap().push(handle.0.clone());
            if self.hold.load(std::sync::atomic::Ordering::SeqCst) {
                return Ok(TakeStatus::Running);
            }
            if self.refuse.load(std::sync::atomic::Ordering::SeqCst) {
                return Ok(TakeStatus::Failed(ProviderFailure::new(
                    bardo_domain::ProviderFailureKind::Declined,
                    "Higgsfield's moderation declined the image or the clip",
                )));
            }
            if self.fail.load(std::sync::atomic::Ordering::SeqCst) {
                return Ok(TakeStatus::Failed(ProviderFailure::new(
                    bardo_domain::ProviderFailureKind::ProviderDown,
                    "the generation failed",
                )));
            }
            Ok(TakeStatus::Done(TakeDone::at(format!(
                "https://fake/{}.mp4",
                handle.0
            ))))
        }

        fn cancels_requests(&self) -> bool {
            self.cancel.lock().unwrap().is_some()
        }

        fn cancel(
            &self,
            _key: &ApiKey,
            handle: &ClipHandle,
        ) -> Result<bardo_domain::RequestCancel, ProviderFailure> {
            self.cancel_asks.lock().unwrap().push(handle.0.clone());
            Ok(self
                .cancel
                .lock()
                .unwrap()
                .unwrap_or(bardo_domain::RequestCancel::Kept))
        }

        fn download(&self, _key: &ApiKey, _video: &str) -> Result<GeneratedClip, ProviderFailure> {
            Ok(GeneratedClip {
                bytes: TAKE.to_vec(),
            })
        }

        fn poll_delay(&self, _polls: u32) -> Duration {
            Duration::from_millis(5)
        }
    }

    /// A ModelArk-like take model without the network: a video edit whose
    /// final finishes its 480p draft within seven days, billed by tokens,
    /// with no idempotency key and files staged in the user's own bucket.
    #[derive(Default)]
    pub(crate) struct FakeModelArk {
        /// Each file staged, and each one deleted.
        pub(crate) staged: Mutex<Vec<String>>,
        pub(crate) unstaged: Mutex<Vec<String>>,
        pub(crate) requests: Mutex<Vec<TakeRequest>>,
        /// The task list looked at, since when.
        pub(crate) lookups: Mutex<Vec<SystemTime>>,
        /// The next submission is taken and its answer lost.
        pub(crate) lose_answer: std::sync::atomic::AtomicBool,
        /// Its task list does not answer while set.
        pub(crate) lookup_fails: std::sync::atomic::AtomicBool,
        /// Its moderation refuses every request while set.
        pub(crate) refuse: std::sync::atomic::AtomicBool,
        /// Deleting staged files fails while set.
        pub(crate) keep_files: std::sync::atomic::AtomicBool,
    }

    impl FakeModelArk {
        pub(crate) const EDIT: &str = "fake-seedance-edit";
        /// The tokens every take reports.
        pub(crate) const TOKENS: u64 = 1_234_567;
        pub(crate) const SEED: i64 = 4_166_412_507;

        pub(crate) fn edit() -> ClipModelRef {
            ClipModelRef::new(Provider::BytePlus, Self::EDIT).unwrap()
        }
    }

    impl TakeGenerator for FakeModelArk {
        fn provider(&self) -> Provider {
            Provider::BytePlus
        }

        fn models(&self) -> Vec<TakeModel> {
            vec![TakeModel {
                id: Self::edit(),
                name: "Fake Seedance Edit".into(),
                modes: vec![TakeMode::Mesh, TakeMode::Depth],
                draft: Some(TakeTier {
                    resolution: Some("480p".into()),
                    height: 480,
                    model: None,
                }),
                final_tier: TakeTier {
                    resolution: Some("1080p".into()),
                    height: 1080,
                    model: None,
                },
                finishes_draft: true,
                draft_lifetime: Some(Duration::from_secs(7 * 24 * 3600)),
                look_assets: true,
                token_frame_rate: Some(24),
                keeps_framing: true,
                min_length: Duration::from_secs(4),
                max_length: Duration::from_secs(30),
                max_video_bytes: 200_000_000,
                max_image_bytes: 10_000_000,
                // ModelArk's reference video limits.
                video_limits: Some(bardo_domain::VideoLimits {
                    fps_milli: (24_000, 60_000),
                    side: (300, 6_000),
                    pixels: (614 * 664, 4096 * 2160),
                    aspect_milli: (400, 2_500),
                }),
            }]
        }

        fn stage(
            &self,
            _key: &ApiKey,
            input: TakeInput<'_>,
        ) -> Result<StagedFile, ProviderFailure> {
            let mut staged = self.staged.lock().unwrap();
            let extension = if input.mime == "video/mp4" {
                "mp4"
            } else {
                "jpg"
            };
            let link = format!(
                "https://bucket.fake/bardo/takes/{}.{extension}?signed",
                staged.len() + 1
            );
            staged.push(link.clone());
            Ok(StagedFile(link))
        }

        /// Signed again for whoever reads it.
        fn link(&self, _key: &ApiKey, file: &StagedFile) -> Result<String, ProviderFailure> {
            Ok(format!("{}&linked", file.0))
        }

        fn quote(&self, _key: &ApiKey, _request: &TakeRequest) -> Option<Money> {
            None
        }

        fn submit(
            &self,
            _key: &ApiKey,
            request: &TakeRequest,
            _submission: &str,
        ) -> Result<ClipHandle, ProviderFailure> {
            if self.refuse.load(std::sync::atomic::Ordering::SeqCst) {
                return Err(ProviderFailure::new(
                    bardo_domain::ProviderFailureKind::Declined,
                    "InputVideoSensitiveContentDetected: the input video may contain a real face",
                ));
            }
            let mut requests = self.requests.lock().unwrap();
            requests.push(request.clone());
            if self
                .lose_answer
                .swap(false, std::sync::atomic::Ordering::SeqCst)
            {
                return Err(ProviderFailure::new(
                    bardo_domain::ProviderFailureKind::Unreachable,
                    "the connection dropped",
                ));
            }
            Ok(ClipHandle(format!("cgt-task-{}", requests.len())))
        }

        fn status(
            &self,
            _key: &ApiKey,
            _handle: &ClipHandle,
        ) -> Result<TakeStatus, ProviderFailure> {
            Ok(TakeStatus::Done(TakeDone {
                video: "https://fake/take.mp4".into(),
                usage: Some(bardo_domain::Metered {
                    output_tokens: Self::TOKENS,
                    ..bardo_domain::Metered::default()
                }),
                seed: Some(Self::SEED),
            }))
        }

        fn download(&self, _key: &ApiKey, _video: &str) -> Result<GeneratedClip, ProviderFailure> {
            Ok(GeneratedClip {
                bytes: TAKE.to_vec(),
            })
        }

        fn poll_delay(&self, _polls: u32) -> Duration {
            Duration::from_millis(5)
        }

        fn idempotent(&self) -> bool {
            false
        }

        fn find_submitted(
            &self,
            _key: &ApiKey,
            request: &TakeRequest,
            since: SystemTime,
        ) -> Result<Vec<ClipHandle>, ProviderFailure> {
            self.lookups.lock().unwrap().push(since);
            if self.lookup_fails.load(std::sync::atomic::Ordering::SeqCst) {
                return Err(ProviderFailure::new(
                    bardo_domain::ProviderFailureKind::Unreachable,
                    "the task list did not answer",
                ));
            }
            let requests = self.requests.lock().unwrap();
            Ok(requests
                .iter()
                .enumerate()
                .filter(|(_, sent)| {
                    sent.step == request.step && sent.draft_task == request.draft_task
                })
                .map(|(index, _)| ClipHandle(format!("cgt-task-{}", index + 1)))
                .collect())
        }

        fn keeps_staged(&self) -> bool {
            true
        }

        fn unstage(&self, _key: &ApiKey, file: &StagedFile) -> Result<(), ProviderFailure> {
            if self.keep_files.load(std::sync::atomic::Ordering::SeqCst) {
                return Err(ProviderFailure::new(
                    bardo_domain::ProviderFailureKind::Unreachable,
                    "the bucket did not answer",
                ));
            }
            self.unstaged.lock().unwrap().push(file.0.clone());
            Ok(())
        }
    }

    /// A Kling-like take generator without the network: Kling's own Motion
    /// Control models (optional 2.6 drafts), which stage nothing, read the
    /// control video from a link to a file staged elsewhere and take the
    /// look inside the request.
    #[derive(Default)]
    pub(crate) struct FakeKling {
        pub(crate) requests: Mutex<Vec<(TakeRequest, String)>>,
        /// Files it was asked to stage: never, as Kling keeps none.
        pub(crate) staged: Mutex<u32>,
    }

    impl FakeKling {
        pub(crate) fn motion() -> ClipModelRef {
            ClipModelRef::new(Provider::Kling, bardo_ai::kling_takes::TAKE_MODEL_720P).unwrap()
        }

        pub(crate) fn submissions(&self) -> Vec<TakeRequest> {
            self.requests
                .lock()
                .unwrap()
                .iter()
                .map(|(request, _)| request.clone())
                .collect()
        }
    }

    impl TakeGenerator for FakeKling {
        fn provider(&self) -> Provider {
            Provider::Kling
        }

        fn models(&self) -> Vec<TakeModel> {
            bardo_ai::kling_takes::take_models()
        }

        fn stage(
            &self,
            _key: &ApiKey,
            _input: TakeInput<'_>,
        ) -> Result<StagedFile, ProviderFailure> {
            *self.staged.lock().unwrap() += 1;
            Err(ProviderFailure::new(
                bardo_domain::ProviderFailureKind::NotAllowed,
                "Kling takes no files ahead of a take",
            ))
        }

        fn stages_video(&self) -> bool {
            false
        }

        fn inline_look(&self) -> bool {
            true
        }

        fn quote(&self, _key: &ApiKey, _request: &TakeRequest) -> Option<Money> {
            None
        }

        fn submit(
            &self,
            _key: &ApiKey,
            request: &TakeRequest,
            submission: &str,
        ) -> Result<ClipHandle, ProviderFailure> {
            let mut requests = self.requests.lock().unwrap();
            let index = match requests.iter().position(|(_, sent)| sent == submission) {
                Some(index) => index,
                None => {
                    requests.push((request.clone(), submission.to_owned()));
                    requests.len() - 1
                }
            };
            Ok(ClipHandle(format!("kling-{index}")))
        }

        fn status(
            &self,
            _key: &ApiKey,
            handle: &ClipHandle,
        ) -> Result<TakeStatus, ProviderFailure> {
            Ok(TakeStatus::Done(TakeDone::at(format!(
                "https://fake/{}.mp4",
                handle.0
            ))))
        }

        fn download(&self, _key: &ApiKey, _video: &str) -> Result<GeneratedClip, ProviderFailure> {
            Ok(GeneratedClip {
                bytes: TAKE.to_vec(),
            })
        }

        fn poll_delay(&self, _polls: u32) -> Duration {
            Duration::from_millis(5)
        }
    }

    /// Providers that never touch the network.
    pub(crate) fn providers() -> Providers {
        providers_with(Arc::new(FakeMarketData::default()))
    }

    pub(crate) fn providers_with(market_data: Arc<FakeMarketData>) -> Providers {
        Providers {
            key_checker: Arc::new(FakeKeyChecker::default()),
            market_data,
            video_stats: Arc::new(FakeVideoStats::default()),
            text: Arc::new(FakeTextGenerator::default()),
            researcher: Arc::new(crate::product_sheets::testing::FakeResearcher::default()),
            others: Default::default(),
            analyst: Arc::new(crate::style_learning::testing::FakeAnalyst::default()),
            openai_analyst: Arc::new(crate::style_learning::testing::FakeAnalyst::openai()),
            decisions: vec![Arc::new(FakeDecisionEngine::default())],
            voices: FakeVoiceLibrary::both(),
            speech: Arc::new(FakeSpeech::default()),
            reader: Arc::new(FakeReader::default()),
            previews: Arc::new(NoPreviews),
            aligner: Arc::new(crate::narration_import::testing::FakeAligner::default()),
            transcribers: crate::captures::testing::FakeTranscriber::both(),
            voice_changer: Arc::new(crate::captures::testing::FakeVoiceChanger::default()),
            voice_isolator: Arc::new(crate::captures::testing::FakeVoiceIsolator::default()),
            dubber: Arc::new(crate::highlight_voices::testing::FakeDubber::default()),
            vision: Arc::new(crate::take_analysis::testing::FakeVision::default()),
            cutter: Arc::new(crate::product_cutouts::testing::FakeCutter::default()),
            filming: crate::custom_scenes::testing::room(&Arc::default()),
            blender: crate::BlenderRoom::none(),
            elevation: crate::three_d::testing::no_tiles(),
            images: Arc::new(FakeImages::default()),
            music: FakeMusic::both(),
            clips: vec![Arc::new(FakeClips::default())],
            takes: vec![Arc::new(FakeTakes::default())],
            audio: Arc::new(crate::narrations::testing::FakeAudioOutput::default()),
            media: Arc::new(crate::editor::testing::FakeMedia::default()),
            sign_ins: Vec::new(),
            plans: Vec::new(),
            claude_code: Arc::new(crate::claude_plan::testing::FakeClaudeCode::default()),
            antigravity: Arc::new(crate::google_plan::testing::FakeAntigravity::default()),
            consent: Arc::new(crate::connections::testing::NoConsent),
            uploaders: Vec::new(),
            analytics: Vec::new(),
            post_insights: Vec::new(),
            releases: Arc::new(crate::updates::testing::FakeReleases::default()),
            credit_lookup: Arc::new(crate::source_videos::testing::FakeLookup::default()),
            banks: Vec::new(),
            custom_banks: crate::custom_banks::testing::none(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use bardo_storage::MemorySecretStore;

    use super::*;

    /// In-memory repository that shares its state with the test, so a second
    /// `Bardo::start` sees what the first one saved (a restart).
    #[derive(Clone, Default)]
    struct FakeProfiles {
        saved: Rc<RefCell<Option<UserProfile>>>,
        fail_saves: Rc<Cell<bool>>,
    }

    impl ProfileRepository for FakeProfiles {
        fn load_default(&self) -> Result<Option<UserProfile>, RepositoryError> {
            Ok(self.saved.borrow().clone())
        }

        fn save(&self, profile: &UserProfile) -> Result<(), RepositoryError> {
            if self.fail_saves.get() {
                return Err(RepositoryError("disk full".into()));
            }
            *self.saved.borrow_mut() = Some(profile.clone());
            Ok(())
        }
    }

    /// Personas kept in memory: the profile these tests start with lives
    /// in `FakeProfiles`, not in the database personas would reference.
    #[derive(Default)]
    struct FakePersonas(std::sync::Mutex<Vec<Persona>>);

    impl PersonaRepository for FakePersonas {
        fn list(&self, owner: bardo_domain::ProfileId) -> Result<Vec<Persona>, RepositoryError> {
            let saved = self.0.lock().unwrap();
            Ok(saved.iter().filter(|p| p.owner == owner).cloned().collect())
        }

        fn get(&self, id: bardo_domain::PersonaId) -> Result<Option<Persona>, RepositoryError> {
            Ok(self.0.lock().unwrap().iter().find(|p| p.id == id).cloned())
        }

        fn save(&self, persona: &Persona) -> Result<(), RepositoryError> {
            self.insert_all(std::slice::from_ref(persona))
        }

        fn insert_all(&self, personas: &[Persona]) -> Result<(), RepositoryError> {
            let mut saved = self.0.lock().unwrap();
            for persona in personas {
                saved.retain(|p| p.id != persona.id);
                saved.push(persona.clone());
            }
            Ok(())
        }

        // These tests never give a persona a look.
        fn look(
            &self,
            _: bardo_domain::PersonaId,
        ) -> Result<Option<bardo_domain::PersonaLook>, RepositoryError> {
            Ok(None)
        }

        fn pending_look(
            &self,
            _: bardo_domain::PersonaId,
        ) -> Result<Option<bardo_domain::PersonaLook>, RepositoryError> {
            Ok(None)
        }

        fn save_look(&self, _: &bardo_domain::PersonaLook) -> Result<(), RepositoryError> {
            Ok(())
        }

        fn save_pending_look(&self, _: &bardo_domain::PersonaLook) -> Result<(), RepositoryError> {
            Ok(())
        }

        fn keep_pending_look(&self, _: bardo_domain::PersonaId) -> Result<bool, RepositoryError> {
            Ok(false)
        }

        fn remove_look(&self, _: bardo_domain::PersonaId) -> Result<(), RepositoryError> {
            Ok(())
        }

        fn remove_pending_look(&self, _: bardo_domain::PersonaId) -> Result<(), RepositoryError> {
            Ok(())
        }

        fn look_asset(
            &self,
            _: bardo_domain::PersonaId,
            _: bardo_domain::Provider,
        ) -> Result<Option<bardo_domain::LookAsset>, RepositoryError> {
            Ok(None)
        }

        fn save_look_asset(
            &self,
            _: bardo_domain::PersonaId,
            _: bardo_domain::Provider,
            _: Option<&bardo_domain::LookAsset>,
        ) -> Result<(), RepositoryError> {
            Ok(())
        }

        fn look_face(
            &self,
            _: bardo_domain::PersonaId,
        ) -> Result<Option<bardo_domain::LookFaceMeasure>, RepositoryError> {
            Ok(None)
        }

        fn save_look_face(
            &self,
            _: bardo_domain::PersonaId,
            _: &bardo_domain::LookFaceMeasure,
        ) -> Result<(), RepositoryError> {
            Ok(())
        }
    }

    fn start(profiles: &FakeProfiles, locale: Option<&str>) -> Bardo {
        let db = Arc::new(Database::open_in_memory().unwrap());
        let repositories = Repositories {
            backups: Arc::new(bardo_storage::MemoryBackups::default()),
            installers: Arc::new(bardo_storage::MemoryInstallers::default()),
            models: Arc::new(bardo_storage::MemoryInstallers::default()),
            installer_runner: Arc::new(bardo_storage::MemoryInstallerRunner::default()),
            youtube_data: Arc::new(crate::testing::FakeYouTubeData::default()),
            profiles: Box::new(profiles.clone()),
            tours: Box::new(Arc::clone(&db)),
            agent_task: Arc::new(bardo_storage::MemoryAgentTask::default()),
            channels: Arc::clone(&db) as _,
            projects: Arc::clone(&db) as _,
            jobs: Arc::clone(&db) as _,
            themes: Arc::clone(&db) as _,
            templates: Arc::clone(&db) as _,
            scripts: Arc::clone(&db) as _,
            personas: Arc::new(FakePersonas::default()),
            products: Arc::clone(&db) as _,
            ads: Arc::clone(&db) as _,
            end_cards: Arc::clone(&db) as _,
            ad_exports: Arc::clone(&db) as _,
            narrations: Arc::clone(&db) as _,
            captures: Arc::clone(&db) as _,
            staging: Arc::clone(&db) as _,
            scene_plans: Arc::clone(&db) as _,
            scene_chats: Arc::clone(&db) as _,
            timelines: Arc::clone(&db) as _,
            media_assets: Arc::clone(&db) as _,
            media_rights: Arc::clone(&db) as _,
            media_pool: Arc::clone(&db) as _,
            custom_banks: Arc::clone(&db) as _,
            pool_thumbnails: Arc::new(bardo_storage::MemoryPoolThumbnails::default()),
            miniatures: Arc::new(bardo_storage::MemoryMiniatures::default()),
            bank_keys: Arc::new(MemorySecretStore::default()),
            bridges: Arc::clone(&db) as _,
            music_prompts: Arc::clone(&db) as _,
            music_tracks: Arc::clone(&db) as _,
            thumbnails: Arc::clone(&db) as _,
            chapters: Arc::clone(&db) as _,
            network_accounts: Arc::clone(&db) as _,
            connections: Arc::clone(&db) as _,
            renders: Arc::clone(&db) as _,
            exports: Arc::clone(&db) as _,
            publications: Arc::clone(&db) as _,
            cut_suggestions: Arc::clone(&db) as _,
            localizations: Arc::clone(&db) as _,
            export_files: Arc::new(MemoryExportFiles::default()),
            costs: Arc::clone(&db) as _,
            files: Arc::new(MemoryProjectFiles::default()),
            folders: Arc::clone(&db) as _,
            project_folders: bardo_storage::MemoryProjectFolders::for_database(&db),
            removals: Arc::clone(&db) as _,
            trash: Arc::new(bardo_storage::MemoryTrash::default()),
            world: Arc::clone(&db) as _,
            shown_pictures: Arc::clone(&db) as _,
            sharing: Arc::clone(&db) as _,
            styles: Arc::clone(&db) as _,
            reference_videos: Arc::clone(&db) as _,
            source_videos: Arc::clone(&db) as _,
            readings: Arc::clone(&db) as _,
            footage: Arc::clone(&db) as _,
            highlights: Arc::clone(&db) as _,
            highlight_pieces: Arc::clone(&db) as _,
            commentary_excerpts: Arc::clone(&db) as _,
            narrated_parts: Arc::clone(&db) as _,
            caption_translations: Arc::clone(&db) as _,
            highlight_videos: Arc::clone(&db) as _,
            highlight_makings: Arc::clone(&db) as _,
            runs_ahead: Arc::clone(&db) as _,
            soundtracks: Arc::clone(&db) as _,
            word_lists: Arc::clone(&db) as _,
            channel_marks: Arc::clone(&db) as _,
            dossiers: Arc::clone(&db) as _,
            reviews: Arc::clone(&db) as _,
            provider_files: Arc::clone(&db) as _,
            help: Arc::clone(&db) as _,
            packages: Arc::new(bardo_storage::LocalPackages::new(Arc::clone(&db))),
            world_files: Arc::new(bardo_storage::MemoryWorldFiles::default()),
            places: crate::test_places(),
            voice_samples: Arc::new(bardo_storage::MemoryVoiceSamples::default()),
            project_keys: Arc::clone(&db) as _,
            research: db,
            secrets: Arc::new(MemorySecretStore::default()),
            connection_secrets: Arc::new(MemorySecretStore::default()),
        };
        Bardo::start(repositories, testing::providers(), locale).unwrap()
    }

    #[test]
    fn first_start_creates_and_saves_a_profile() {
        let profiles = FakeProfiles::default();
        let app = start(&profiles, None);
        assert_eq!(profiles.saved.borrow().as_ref(), Some(app.profile()));
    }

    #[test]
    fn later_starts_reuse_the_saved_profile() {
        let profiles = FakeProfiles::default();
        let first = start(&profiles, None).profile().id;
        let second = start(&profiles, Some("pt-BR")).profile().id;
        assert_eq!(first, second);
    }

    #[test]
    fn first_start_follows_a_portuguese_system_locale() {
        for locale in ["pt-BR", "pt_BR", "pt", "PT-pt"] {
            let app = start(&FakeProfiles::default(), Some(locale));
            assert_eq!(app.ui_language(), UiLanguage::PtBr, "{locale}");
        }
    }

    #[test]
    fn first_start_defaults_to_english() {
        for locale in [None, Some("en-GB"), Some("fr-FR"), Some("")] {
            let app = start(&FakeProfiles::default(), locale);
            assert_eq!(app.ui_language(), UiLanguage::EnUs, "{locale:?}");
        }
    }

    #[test]
    fn switching_language_changes_every_string_without_restart() {
        let mut app = start(&FakeProfiles::default(), Some("en-US"));
        let english = app.text(Text::AppTagline).into_owned();

        app.set_ui_language(UiLanguage::PtBr).unwrap();

        assert_eq!(app.ui_language(), UiLanguage::PtBr);
        assert_eq!(
            app.text(Text::AppTagline),
            Catalog::load(UiLanguage::PtBr).get(Text::AppTagline)
        );
        assert_ne!(app.text(Text::AppTagline), english);
    }

    #[test]
    fn language_choice_survives_a_restart() {
        let profiles = FakeProfiles::default();
        start(&profiles, Some("en-US"))
            .set_ui_language(UiLanguage::PtBr)
            .unwrap();
        assert_eq!(
            start(&profiles, Some("en-US")).ui_language(),
            UiLanguage::PtBr
        );
    }

    #[test]
    fn failed_save_keeps_the_current_language() {
        let profiles = FakeProfiles::default();
        let mut app = start(&profiles, Some("en-US"));
        profiles.fail_saves.set(true);

        assert!(app.set_ui_language(UiLanguage::PtBr).is_err());
        assert_eq!(app.ui_language(), UiLanguage::EnUs);
        assert_eq!(
            app.text(Text::AppTagline),
            Catalog::load(UiLanguage::EnUs).get(Text::AppTagline)
        );
    }

    #[test]
    fn a_new_profile_follows_the_system_with_paper_and_graphite() {
        let app = start(&FakeProfiles::default(), None);
        assert_eq!(app.ui_theme(), UiThemePreference::default());
    }

    #[test]
    fn theme_choice_survives_a_restart() {
        let profiles = FakeProfiles::default();
        let fixed = UiThemePreference::fixed(bardo_domain::UiTheme::BlackGold);
        start(&profiles, None).set_ui_theme(fixed).unwrap();
        assert_eq!(start(&profiles, None).ui_theme(), fixed);
    }

    /// Issue #404: each Appearance choice survives a restart, and a save
    /// that fails keeps the current one.
    #[test]
    fn the_appearance_choices_survive_a_restart() {
        use bardo_domain::{Accent, Density, ProjectColor, SidebarMode, StartScreen};
        let profiles = FakeProfiles::default();
        let mut app = start(&profiles, None);
        assert_eq!(app.ui_accent(), Accent::Automatic);
        assert_eq!(app.ui_density(), Density::Comfortable);
        assert_eq!(app.ui_sidebar(), SidebarMode::Automatic);
        assert_eq!(app.start_screen(), StartScreen::Overview);
        app.set_ui_accent(Accent::Color(ProjectColor::Rose))
            .unwrap();
        app.set_ui_density(Density::Compact).unwrap();
        app.set_ui_sidebar(SidebarMode::Whole).unwrap();
        app.set_start_screen(StartScreen::LastVideo).unwrap();
        let mut again = start(&profiles, None);
        assert_eq!(again.ui_accent(), Accent::Color(ProjectColor::Rose));
        assert_eq!(again.ui_density(), Density::Compact);
        assert_eq!(again.ui_sidebar(), SidebarMode::Whole);
        assert_eq!(again.start_screen(), StartScreen::LastVideo);

        profiles.fail_saves.set(true);
        assert!(again.set_ui_accent(Accent::Project).is_err());
        assert!(again.set_ui_density(Density::Spacious).is_err());
        assert!(again.set_ui_sidebar(SidebarMode::Collapsed).is_err());
        assert!(again.set_start_screen(StartScreen::Overview).is_err());
        assert_eq!(again.ui_accent(), Accent::Color(ProjectColor::Rose));
        assert_eq!(again.ui_density(), Density::Compact);
        assert_eq!(again.ui_sidebar(), SidebarMode::Whole);
        assert_eq!(again.start_screen(), StartScreen::LastVideo);
    }

    /// Issue #408: the interface size survives a restart, and a save that
    /// fails keeps the current one.
    #[test]
    fn the_interface_size_survives_a_restart() {
        let profiles = FakeProfiles::default();
        let mut app = start(&profiles, None);
        assert_eq!(app.ui_size(), InterfaceSize::Standard);
        app.set_ui_size(InterfaceSize::Largest).unwrap();
        let mut again = start(&profiles, None);
        assert_eq!(again.ui_size(), InterfaceSize::Largest);
        profiles.fail_saves.set(true);
        assert!(again.set_ui_size(InterfaceSize::Smaller).is_err());
        assert_eq!(again.ui_size(), InterfaceSize::Largest);
        // The size already chosen saves nothing.
        assert!(again.set_ui_size(InterfaceSize::Largest).is_ok());
    }

    #[test]
    fn failed_save_keeps_the_current_theme() {
        let profiles = FakeProfiles::default();
        let mut app = start(&profiles, None);
        profiles.fail_saves.set(true);

        let fixed = UiThemePreference::fixed(bardo_domain::UiTheme::Phosphor);
        assert!(app.set_ui_theme(fixed).is_err());
        assert_eq!(app.ui_theme(), UiThemePreference::default());
    }

    #[test]
    fn a_new_profile_uses_the_default_style_and_its_scenes() {
        let app = start(&FakeProfiles::default(), None);
        assert_eq!(app.ui_style(), UiStyle::default());
        assert_eq!(app.scenes_view(), bardo_domain::ScenesView::Style);
        assert_eq!(app.scenes_form(), UiStyle::default().scenes());
    }

    #[test]
    fn every_style_can_be_chosen_and_survives_a_restart() {
        for style in UiStyle::ALL {
            let profiles = FakeProfiles::default();
            start(&profiles, None).set_ui_style(*style).unwrap();
            assert_eq!(start(&profiles, None).ui_style(), *style);
        }
    }

    /// Issue #405: a style moves and shapes things and changes no other
    /// choice; the scenes follow it only while their view is left to it.
    #[test]
    fn switching_the_style_keeps_every_other_choice() {
        let profiles = FakeProfiles::default();
        let mut app = start(&profiles, None);
        let (theme, accent, density, sidebar) = (
            app.ui_theme(),
            app.ui_accent(),
            app.ui_density(),
            app.ui_sidebar(),
        );
        assert_eq!(app.scenes_form(), ScenesForm::Table);

        app.set_ui_style(UiStyle::Palco).unwrap();
        assert_eq!(
            (
                app.ui_theme(),
                app.ui_accent(),
                app.ui_density(),
                app.ui_sidebar()
            ),
            (theme, accent, density, sidebar)
        );
        assert_eq!(app.scenes_view(), bardo_domain::ScenesView::Style);
        assert_eq!(app.scenes_form(), ScenesForm::Gallery);

        // A view the user chose stays through a change of style.
        app.set_scenes_view(bardo_domain::ScenesView::Table)
            .unwrap();
        app.set_ui_style(UiStyle::Bancada).unwrap();
        app.set_ui_style(UiStyle::Palco).unwrap();
        assert_eq!(app.scenes_form(), ScenesForm::Table);
    }

    #[test]
    fn the_scenes_view_holds_for_every_video_and_survives_a_restart() {
        let profiles = FakeProfiles::default();
        let mut app = start(&profiles, None);

        app.set_scenes_view(bardo_domain::ScenesView::Table)
            .unwrap();
        assert_eq!(app.scenes_form(), ScenesForm::Table);
        let again = start(&profiles, None);
        assert_eq!(again.scenes_view(), bardo_domain::ScenesView::Table);
        assert_eq!(again.scenes_form(), ScenesForm::Table);

        app.set_scenes_view(bardo_domain::ScenesView::Gallery)
            .unwrap();
        assert_eq!(app.scenes_form(), ScenesForm::Gallery);
        app.set_scenes_view(bardo_domain::ScenesView::Style)
            .unwrap();
        assert_eq!(app.scenes_form(), app.ui_style().scenes());
    }

    #[test]
    fn failed_save_keeps_the_current_scenes_view() {
        let profiles = FakeProfiles::default();
        let mut app = start(&profiles, None);
        profiles.fail_saves.set(true);

        assert!(
            app.set_scenes_view(bardo_domain::ScenesView::Table)
                .is_err()
        );
        assert_eq!(app.scenes_view(), bardo_domain::ScenesView::Style);
    }

    #[test]
    fn the_scene_chat_opens_beside_the_scene_until_moved_and_remembers_it() {
        let profiles = FakeProfiles::default();
        let mut app = start(&profiles, None);
        assert_eq!(app.chat_placement(), ChatPlacement::Beside);

        app.set_chat_placement(ChatPlacement::Bottom).unwrap();
        assert_eq!(app.chat_placement(), ChatPlacement::Bottom);
        assert_eq!(
            start(&profiles, None).chat_placement(),
            ChatPlacement::Bottom
        );
    }

    #[test]
    fn failed_save_keeps_the_current_chat_placement() {
        let profiles = FakeProfiles::default();
        let mut app = start(&profiles, None);
        profiles.fail_saves.set(true);

        assert!(app.set_chat_placement(ChatPlacement::Floating).is_err());
        assert_eq!(app.chat_placement(), ChatPlacement::Beside);
    }

    #[test]
    fn a_new_profile_ranks_and_scores_with_jev() {
        use bardo_domain::DecisionEngineId;

        let app = start(&FakeProfiles::default(), None);
        assert_eq!(app.decision_engine(), DecisionEngineId::Jev);
        assert_eq!(app.decision_engines(), [DecisionEngineId::Jev]);
    }

    #[test]
    fn works_against_real_sqlite() {
        let db = Database::open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let repositories = Repositories::local(
            db,
            Box::new(MemorySecretStore::default()),
            Box::new(MemorySecretStore::default()),
            Box::new(MemorySecretStore::default()),
            Box::new(MemoryExportFiles::default()),
            Box::new(MemoryVoiceSamples::default()),
            DataPaths {
                database: dir.path().join("bardo.db"),
                projects: dir.path().join("projects"),
                local: dir.path().to_owned(),
            },
        );
        let mut app = Bardo::start(repositories, testing::providers(), Some("en-US")).unwrap();
        app.set_ui_language(UiLanguage::PtBr).unwrap();
        assert_eq!(app.ui_language(), UiLanguage::PtBr);
        let fixed = UiThemePreference::fixed(bardo_domain::UiTheme::Brass);
        app.set_ui_theme(fixed).unwrap();
        assert_eq!(app.ui_theme(), fixed);
        app.set_scenes_view(bardo_domain::ScenesView::Table)
            .unwrap();
        assert_eq!(app.scenes_view(), bardo_domain::ScenesView::Table);
    }
}
