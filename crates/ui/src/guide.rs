//! The Guide (issue #105): the first-run offer, the help menu behind
//! every screen's help button (issue #399), the keyboard shortcuts, and
//! the guided tour on screen. All
//! of it is drawn deferred over the content area, after everything else.
//! The user guide itself is a screen of its own ([`crate::guide_screen`]),
//! opened from the menu, F1 or a tour card's "Learn more".
//! The tour's moves go to the shell as [`GuideEvent`]s, since some of them
//! open a place; what the tour is and where it stands is `bardo_app`'s.

use crate::kit::Scrolls as _;
use crate::kit::Tipped as _;
use std::cell::RefCell;
use std::rc::Rc;

use bardo_app::bardo_domain::{HelpConversationId, ThemeFamily, TourId};
use bardo_app::{
    Bardo, CatalogPlace, Destination, GuidePlace, GuideRef, OfferKind, PointerTarget, PointerView,
    SHORTCUTS, ScreenTour, SetupTarget, Side, Spot, Text, TourAnchor, TourPlace, TourStepView,
    WayOut,
};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::{StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, ElementId, Entity, EventEmitter, FocusHandle, Global,
    KeyDownEvent, SharedString, Window, deferred, div,
};

use crate::appearance::look;
use crate::icons::Lucide;
use crate::kit::{self, As, Spoken as _, TextRoles as _};
use crate::missed::MissedPosts;
use crate::parts::{FieldHint, HelpLine, KeysHint, OnPick};
use crate::shell::tr;
use crate::tour::{Motion, Ring, Spotlight};

/// Above every other deferred drawing: popovers, menus, the missed posts.
const PRIORITY: usize = 10_000;
const CARD_WIDTH: f32 = 360.;
const OFFER_WIDTH: f32 = 420.;
/// Wide enough for the longest row, "Tour this screen" with its *New*
/// mark and Shift+F1 in Portuguese (#464).
const MENU_WIDTH: f32 = 300.;
/// The most room the menu gives a screen's sentences before they scroll:
/// with it the menu's own rows fit the smallest window (600 px).
const SAID_HEIGHT: f32 = 240.;
const SHORTCUTS_WIDTH: f32 = 560.;

/// What the user asked of the Guide; the shell runs it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuideEvent {
    Start(TourId),
    Resume,
    Next,
    Back,
    Skip,
    /// Esc: closes and keeps the step for "Resume tour".
    Close,
    /// The step's component is not on screen and the step goes. Carries
    /// the step's number, so a frame drawn twice passes over it once.
    StepOver(usize),
    /// "Not now" (false) or "Don't show again" (true).
    Decline {
        never: bool,
    },
    Reset,
    /// "User guide": the Guide screen, at the page for where the user is.
    OpenGuide,
    /// A tour card's "Learn more": the tour closes (Resume tour goes back
    /// to it) and the guide opens at the step's section.
    LearnMore(GuideRef),
    /// A pointer's *Got it* or Esc (#419).
    PointerDone,
    /// A blocked pointer's offer: a pointer to where it is fixed.
    PointerFollow(PointerTarget),
    /// *Ask Bardo…* (#422): the Guide screen, its field ready for a
    /// question.
    AskBardo,
    /// An answer's step card: *Back to the answer* it came from.
    PointerBack(HelpConversationId),
    /// The help menu's *More in the guide* under one of the screen's
    /// sentences: the guide opens at that section.
    Section(GuideRef),
}

/// What a screen's own controls ask of the Guide: start the screen's tour
/// ("Tour this screen"), open the guide at a section (an ⓘ's "More in
/// the guide"), open a setup screen in Settings (a post's "Step by
/// step"), or open the help menu with what the screen says of itself (its
/// help button). The shell sets them, so a screen needs no handle on it.
pub struct GuideHooks {
    pub help: OnPick<Vec<HelpLine>>,
    pub tour: OnPick<TourId>,
    pub section: OnPick<GuideRef>,
    pub setup: OnPick<SetupTarget>,
    pub go: OnPick<GuidePlace>,
    /// The button beside a refusal: the place that solves it (#965).
    pub follow: OnPick<WayOut>,
    pub begin: OnPick<Begin>,
}

/// What an empty place's button begins (#869).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Begin {
    /// A channel: Channels, on the form of a new one.
    Channel,
    /// Work in a project: the switcher, open.
    Project,
    /// Settings from another copy of Bardo: Settings › Backup, on the file
    /// dialog (#902).
    Import,
}

impl Global for GuideHooks {}

/// Starts `tour` through the shell, as a screen's tour button does.
pub fn start_tour(tour: TourId, window: &mut Window, cx: &mut App) {
    if let Some(start) = cx
        .try_global::<GuideHooks>()
        .map(|hooks| hooks.tour.clone())
    {
        start(tour, window, cx);
    }
}

/// Opens the help menu, or closes it, as a screen's help button does:
/// `lines` is what the screen says of itself, the menu's first lines.
pub fn open_help(lines: Vec<HelpLine>, window: &mut Window, cx: &mut App) {
    if let Some(help) = cx
        .try_global::<GuideHooks>()
        .map(|hooks| hooks.help.clone())
    {
        help(lines, window, cx);
    }
}

/// Opens the Guide screen at `section`, as an ⓘ's "More in the guide" does.
pub fn open_section(section: GuideRef, window: &mut Window, cx: &mut App) {
    if let Some(open) = cx
        .try_global::<GuideHooks>()
        .map(|hooks| hooks.section.clone())
    {
        open(section, window, cx);
    }
}

/// Opens Settings at the setup screen for `target`, as a card's Step by
/// step does.
pub fn open_setup(target: SetupTarget, window: &mut Window, cx: &mut App) {
    if let Some(open) = cx
        .try_global::<GuideHooks>()
        .map(|hooks| hooks.setup.clone())
    {
        open(target, window, cx);
    }
}

/// Goes to `place`, as a link to it in the guide does.
pub fn go(place: GuidePlace, window: &mut Window, cx: &mut App) {
    if let Some(go) = cx.try_global::<GuideHooks>().map(|hooks| hooks.go.clone()) {
        go(place, window, cx);
    }
}

/// Goes where a refusal is solved: a provider's row in Keys and plans opens
/// with the keyboard in it.
pub fn follow(way: WayOut, window: &mut Window, cx: &mut App) {
    if let Some(follow) = cx
        .try_global::<GuideHooks>()
        .map(|hooks| hooks.follow.clone())
    {
        follow(way, window, cx);
    }
}

/// Begins what an empty place lacks, as its button does.
pub fn begin(what: Begin, window: &mut Window, cx: &mut App) {
    if let Some(begin) = cx
        .try_global::<GuideHooks>()
        .map(|hooks| hooks.begin.clone())
    {
        begin(what, window, cx);
    }
}

/// The guide sections the screens' ⓘs open. A test checks that each one
/// resolves in every language; add new ones here and to [`refs::ALL`].
pub mod refs {
    use bardo_app::GuideRef;

    const fn at(page: &'static str, section: &'static str) -> GuideRef {
        GuideRef { page, section }
    }

    pub const FIRST_STEPS: GuideRef = at("overview", "first-steps");
    pub const RESEARCH_SEEDS: GuideRef = at("niche-research", "seeds");
    pub const RESEARCH_RUN: GuideRef = at("niche-research", "run");
    pub const RESEARCH_SCORES: GuideRef = at("niche-research", "scores");
    pub const THEMES_SUGGEST: GuideRef = at("themes-ranking", "suggest");
    pub const THEMES_IN_LINE: GuideRef = at("themes-ranking", "in-line");
    pub const THEMES_REASONS: GuideRef = at("themes-ranking", "reasons");
    pub const PERFORMANCE_CHART: GuideRef = at("performance-metrics", "chart");
    pub const PERFORMANCE_LINK: GuideRef = at("performance-metrics", "link");
    pub const PERFORMANCE_POSTS: GuideRef = at("performance-metrics", "posts");
    pub const PERFORMANCE_NUMBERS: GuideRef = at("performance-metrics", "numbers");
    pub const PERFORMANCE_SYNC: GuideRef = at("performance-metrics", "sync");
    pub const PERFORMANCE_DROPS: GuideRef = at("performance-metrics", "drops");
    pub const PROJECTS_NARRATOR: GuideRef = at("projects", "narrator");
    pub const PROJECTS_FORMAT: GuideRef = at("projects", "format");
    pub const PROJECTS_LENGTH: GuideRef = at("projects", "length");
    pub const PROJECTS_STYLE: GuideRef = at("projects", "style");
    pub const PROJECTS_MODELS: GuideRef = at("projects", "models");
    pub const PROJECTS_MODE: GuideRef = at("projects", "mode");
    pub const PROJECTS_LEARNED_STYLE: GuideRef = at("projects", "learned-style");
    pub const DOSSIER_START: GuideRef = at("dossier", "start");
    pub const DOSSIER_MARKS: GuideRef = at("dossier", "marks");
    pub const DOSSIER_ENTRIES: GuideRef = at("dossier", "entries");
    pub const DOSSIER_REVIEW: GuideRef = at("dossier", "review");
    pub const DOSSIER_REAL_PEOPLE: GuideRef = at("dossier", "real-people");
    pub const DOSSIER_RESEARCH: GuideRef = at("dossier", "research");
    pub const DOSSIER_QUESTIONS: GuideRef = at("dossier", "questions");
    pub const DOSSIER_RUNS: GuideRef = at("dossier", "runs");
    pub const DOSSIER_BIBLE: GuideRef = at("dossier", "story-bible");
    pub const DOSSIER_WORLD: GuideRef = at("dossier", "save-to-the-world");
    pub const DOSSIER_RESEARCH_DEPTH: GuideRef = at("dossier-settings", "research-depth");
    pub const DOSSIER_DECLARED: GuideRef = at("dossier", "declared-imports");
    pub const DOSSIER_BASIS: GuideRef = at("dossier", "basis");
    pub const DOSSIER_OWN_FOOTAGE: GuideRef = at("dossier", "own-footage");
    pub const DOSSIER_CREDITS_ON_SCREEN: GuideRef = at("dossier", "credits-on-screen");
    pub const DOSSIER_MEDIA_TERMS: GuideRef = at("dossier", "media-terms");
    pub const DOSSIER_MEDIA_POOL: GuideRef = at("dossier", "media-pool");
    pub const DOSSIER_MEDIA_REVIEW: GuideRef = at("dossier", "media-review");
    pub const MEDIA_BANKS: GuideRef = at("media-banks", "banks");
    pub const MEDIA_BANKS_CUSTOM: GuideRef = at("media-banks", "custom");
    pub const MEDIA_BANKS_SENT: GuideRef = at("media-banks", "sent");
    pub const GUIDE_RENDERERS: GuideRef = at("motion-guide-settings", "renderers");
    pub const GUIDE_DEFAULT: GuideRef = at("motion-guide-settings", "default");
    pub const CUSTOM_BROWSERS: GuideRef = at("custom-scene-settings", "browsers");
    pub const CUSTOM_BROWSER_CHOICE: GuideRef = at("custom-scene-settings", "choice");
    pub const THREE_D_BLENDER: GuideRef = at("3d-scene-settings", "blender");
    pub const THREE_D_DEVICE: GuideRef = at("3d-scene-settings", "device");
    pub const HIGHLIGHT_VIDEO_CREDIT: GuideRef = at("highlight", "credit");
    pub const HIGHLIGHTS_MAKE: GuideRef = at("highlights", "make");
    pub const HIGHLIGHTS_BATCH: GuideRef = at("highlights", "batch");
    pub const HIGHLIGHTS_RESULTS: GuideRef = at("highlights", "results");
    pub const HIGHLIGHTS_POSTING: GuideRef = at("highlights", "posting");
    pub const BRIEF_ANGLE: GuideRef = at("brief", "angle");
    pub const BRIEF_CLAIMS: GuideRef = at("brief", "claims");
    pub const BRIEF_WORDS: GuideRef = at("brief", "words");
    pub const BRIEF_CONFIRM: GuideRef = at("brief", "confirm");
    pub const SCRIPT_WRITE: GuideRef = at("script", "write");
    pub const SCRIPT_REVIEW: GuideRef = at("script", "review");
    pub const SCRIPT_CLAIMS: GuideRef = at("script", "claims");
    pub const SCRIPT_DOSSIER_CHECK: GuideRef = at("script", "dossier-check");
    pub const SCRIPT_MUSIC: GuideRef = at("script", "music");
    pub const SCRIPT_MUSIC_TRACK: GuideRef = at("script", "generated-music");
    pub const SCRIPT_VERSIONS: GuideRef = at("script", "versions");
    pub const NARRATION_GENERATE: GuideRef = at("narration", "generate");
    pub const NARRATION_PLAY: GuideRef = at("narration", "play");
    pub const NARRATION_STALE: GuideRef = at("narration", "stale");
    pub const NARRATION_IMPORT: GuideRef = at("narration", "import");
    pub const CAPTURE_IMPORT: GuideRef = at("capture", "import");
    pub const CAPTURE_SPEND: GuideRef = at("capture", "spend");
    pub const CAPTURE_TEST: GuideRef = at("capture", "test");
    pub const CAPTURE_TAKES: GuideRef = at("capture", "takes");
    pub const CAPTURE_MODE: GuideRef = at("capture", "mode");
    pub const CAPTURE_ANALYSIS: GuideRef = at("capture", "analysis");
    pub const CAPTURE_CONTROL: GuideRef = at("capture", "control");
    pub const CAPTURE_REVIEW: GuideRef = at("capture", "review");
    pub const CAPTURE_SET: GuideRef = at("capture", "set");
    pub const CAPTURE_PREFLIGHT: GuideRef = at("capture", "preflight");
    pub const CAPTURE_PERFORMED: GuideRef = at("capture", "performed");
    pub const CAPTURE_TAKE_PROMPT: GuideRef = at("capture", "take-prompt");
    pub const CAPTURE_DRAFT_FINAL: GuideRef = at("capture", "draft-final");
    pub const CAPTURE_BYTEPLUS: GuideRef = at("capture", "byteplus");
    pub const CAPTURE_KLING: GuideRef = at("capture", "kling");
    pub const CAPTURE_REMOVE: GuideRef = at("capture", "remove");
    pub const SCENES_PLAN: GuideRef = at("scenes", "plan");
    pub const SCENES_REDRAW: GuideRef = at("scenes", "redraw");
    pub const SCENES_CHAT: GuideRef = at("scenes", "chat");
    pub const SCENES_CAST: GuideRef = at("scenes", "cast");
    pub const SCENES_SHEET: GuideRef = at("scenes", "sheet");
    pub const SCENES_PROPS: GuideRef = at("scenes", "props");
    pub const SCENES_SAME_PLACE: GuideRef = at("scenes", "same-place");
    pub const SCENES_STYLE: GuideRef = at("scenes", "style");
    pub const SCENES_FIT: GuideRef = at("scenes", "fit");
    pub const SCENES_REPLAN: GuideRef = at("scenes", "replan");
    pub const SCENES_PLACE: GuideRef = at("scenes", "place");
    pub const SCENES_AD: GuideRef = at("scenes", "ad");
    pub const SCENES_FOUND: GuideRef = at("scenes", "found");
    pub const SCENES_CUSTOM: GuideRef = at("scenes", "custom");
    pub const SCENES_THREE_D: GuideRef = at("scenes", "3d");
    pub const SCENES_THREE_D_WRITTEN: GuideRef = at("scenes", "3d-written");
    pub const SCENES_CUSTOM_CHECKS: GuideRef = at("scenes", "custom-checks");
    pub const SCENES_SHOT_LOOK: GuideRef = at("scenes", "shot-look");
    pub const SCENES_END_CARD: GuideRef = at("scenes", "end-card");
    pub const SCENES_PRODUCT_CHECK: GuideRef = at("scenes", "product-check");
    pub const CLIPS_PRODUCT_CHECK: GuideRef = at("clips", "product-check");
    pub const CLIPS_ANIMATE: GuideRef = at("clips", "animate");
    pub const CLIPS_REVIEW: GuideRef = at("clips", "review");
    pub const CLIPS_DRAFTS: GuideRef = at("clips", "drafts");
    pub const CLIPS_STRETCH: GuideRef = at("clips", "stretch");
    pub const CLIPS_FOLLOW_ON: GuideRef = at("clips", "follow-on");
    pub const CLIPS_MOTION_GUIDE: GuideRef = at("clips", "motion-guide");
    pub const CLIPS_CHAT: GuideRef = at("clips", "chat");
    pub const STYLES_PARTS: GuideRef = at("styles", "parts");
    pub const STYLES_CATALOG: GuideRef = at("styles", "catalog");
    pub const STYLES_SECTIONS: GuideRef = at("styles", "sections");
    pub const STYLES_RENDER_LINE: GuideRef = at("styles", "render-line");
    pub const STYLES_NAMES: GuideRef = at("styles", "names");
    pub const STYLES_PENDING: GuideRef = at("styles", "pending");
    pub const STYLES_SUGGESTED: GuideRef = at("styles", "suggested");
    pub const STYLES_APPLY: GuideRef = at("styles", "apply");
    pub const STYLES_REFERENCE: GuideRef = at("styles", "reference-videos");
    pub const STYLES_REFERENCE_ANALYSIS: GuideRef = at("styles", "analysis");
    pub const STYLES_REFERENCE_LINKS: GuideRef = at("styles", "youtube-links");
    pub const STYLES_WRITE_AGAIN: GuideRef = at("styles", "write-again");
    pub const STYLES_BOARDS: GuideRef = at("styles", "boards");
    pub const STYLES_LEARNED_LOOK: GuideRef = at("styles", "learned-look");
    pub const NARRATION_DELIVERY: GuideRef = at("narration", "delivery-notes");
    pub const HIGHLIGHTS_SOURCES: GuideRef = at("highlights", "sources");
    pub const HIGHLIGHTS_FILE: GuideRef = at("highlights", "file");
    pub const HIGHLIGHTS_RANGE: GuideRef = at("highlights", "range");
    pub const HIGHLIGHTS_CHANNEL: GuideRef = at("highlights", "channel");
    pub const HIGHLIGHTS_LINK: GuideRef = at("highlights", "link");
    pub const HIGHLIGHTS_READING: GuideRef = at("highlights", "reading");
    pub const HIGHLIGHTS_SPEAKERS: GuideRef = at("highlights", "speakers");
    pub const HIGHLIGHTS_FIND: GuideRef = at("highlights", "find");
    pub const HIGHLIGHTS_SEEN: GuideRef = at("highlights", "seen");
    pub const HIGHLIGHTS_FROM_LINK: GuideRef = at("highlights", "from-link");
    pub const HIGHLIGHTS_MATCH: GuideRef = at("highlights", "match");
    pub const HIGHLIGHTS_REVIEW: GuideRef = at("highlights", "review");
    pub const HIGHLIGHTS_MARK: GuideRef = at("highlights", "mark");
    pub const WORLD_CHARACTERS: GuideRef = at("world", "characters");
    pub const WORLD_APPEARANCE: GuideRef = at("world", "appearance");
    pub const WORLD_PICTURES: GuideRef = at("world", "pictures");
    pub const WORLD_POSES: GuideRef = at("world", "poses");
    pub const WORLD_ARCHIVE: GuideRef = at("world", "archive");
    pub const WORLD_SAVE: GuideRef = at("world", "save");
    pub const WORLD_BELONGINGS: GuideRef = at("world", "belongings");
    pub const SCENES_PLACE_WORLD: GuideRef = at("world", "save-place");
    pub const SCENES_WHO_APPEARS: GuideRef = at("scenes", "who-appears");
    pub const PRODUCTS_LIBRARY: GuideRef = at("products", "library");
    pub const PRODUCTS_BRIEF: GuideRef = at("products", "brief");
    pub const PRODUCTS_FACTS: GuideRef = at("products", "facts");
    pub const PRODUCTS_OWNER: GuideRef = at("products", "owner");
    pub const PRODUCTS_PICTURES: GuideRef = at("products", "pictures");
    pub const PRODUCTS_CUTOUT: GuideRef = at("products", "cutout");
    pub const PRODUCTS_CONCEPT: GuideRef = at("products", "concept");
    pub const PRODUCTS_LOGO: GuideRef = at("products", "logo");
    pub const PRODUCTS_ARCHIVE: GuideRef = at("products", "archive");
    pub const PRODUCTS_SHEET: GuideRef = at("products", "sheet");
    pub const PRODUCTS_RESEARCH: GuideRef = at("products", "research");
    pub const PRODUCTS_CLAIMS: GuideRef = at("products", "claims");
    pub const PRODUCTS_ANGLES: GuideRef = at("products", "angles");
    pub const PRODUCTS_ANGLE_REVIEW: GuideRef = at("products", "angle-review");
    pub const PRODUCTS_LOOSE_AUDIENCES: GuideRef = at("products", "loose-audiences");
    pub const PERSONAS_LIBRARY: GuideRef = at("personas", "library");
    pub const PERSONAS_VOICE: GuideRef = at("personas", "voice");
    pub const PERSONAS_PRESETS: GuideRef = at("personas", "presets");
    pub const PERSONAS_SAMPLE: GuideRef = at("personas", "sample");
    pub const PERSONAS_SHARE: GuideRef = at("personas", "share");
    pub const PERSONAS_REALISTIC: GuideRef = at("personas", "realistic");
    pub const PERSONAS_LOOK: GuideRef = at("personas", "look");
    pub const PERSONAS_LOOK_ASSET: GuideRef = at("personas", "look-asset");
    pub const TEMPLATES_VERSIONS: GuideRef = at("templates", "versions");
    pub const TEMPLATES_FIELDS: GuideRef = at("templates", "fields");
    pub const TEMPLATES_VARIABLES: GuideRef = at("templates", "variables");
    pub const RENDER_TARGETS: GuideRef = at("render", "targets");
    pub const RENDER_SETTINGS: GuideRef = at("render", "settings");
    pub const RENDER_LAST: GuideRef = at("render", "last");
    pub const CHANNELS_PERSONA: GuideRef = at("channels", "persona");
    pub const CHANNELS_FORMAT: GuideRef = at("channels", "format");
    pub const CHANNELS_PRODUCTION: GuideRef = at("channels", "production");
    pub const CHANNELS_STYLE: GuideRef = at("channels", "style");
    pub const CHANNELS_DEFAULTS: GuideRef = at("channels", "defaults");
    pub const CHANNELS_DEFAULT_STYLE: GuideRef = at("channels", "default-style");
    pub const CHANNELS_CLIP_FIT: GuideRef = at("channels", "clip-length");
    pub const CHANNELS_CLIP_DRAFTS: GuideRef = at("channels", "clip-drafts");
    pub const ACCOUNTS_ONE: GuideRef = at("network-accounts", "accounts");
    pub const ACCOUNTS_METADATA: GuideRef = at("network-accounts", "metadata");
    pub const ACCOUNTS_PRESET: GuideRef = at("network-accounts", "preset");
    pub const CREDENTIALS_KEPT: GuideRef = at("app-credentials", "kept");
    pub const UPLOADING_NETWORKS: GuideRef = at("uploading", "networks");
    pub const UPLOADING_METADATA: GuideRef = at("uploading", "metadata");
    pub const UPLOADING_TITLES: GuideRef = at("uploading", "titles");
    pub const UPLOADING_CHAPTERS: GuideRef = at("uploading", "chapters");
    pub const UPLOADING_THUMBNAIL: GuideRef = at("uploading", "thumbnail");
    pub const UPLOADING_DISCLOSURE: GuideRef = at("uploading", "disclosure");
    pub const UPLOADING_VARIETY: GuideRef = at("uploading", "variety");
    pub const UPLOADING_REVIEW: GuideRef = at("uploading", "review");
    pub const UPLOADING_COMMERCIAL: GuideRef = at("uploading", "commercial");
    pub const UPLOADING_AD_REVIEW: GuideRef = at("uploading", "ad-review");
    pub const UPLOAD_STATES: GuideRef = at("uploading", "states");
    pub const YOUTUBE_KEPT_PRIVATE: GuideRef = at("platform-audits", "youtube-private");
    pub const UPLOADING_POST: GuideRef = at("uploading", "post");
    pub const UPLOADING_CREDITS: GuideRef = at("uploading", "credits");
    pub const UPLOADING_PAGE_RECHECK: GuideRef = at("uploading", "page-recheck");
    pub const EXPORTING_OUTDATED: GuideRef = at("exporting", "outdated");
    pub const EXPORTING_ADS: GuideRef = at("exporting", "ads");
    pub const YOUTUBE_UPLOAD: GuideRef = at("connect-youtube", "upload");
    pub const INSTAGRAM_UPLOAD: GuideRef = at("connect-instagram", "upload");
    pub const INSTAGRAM_TOKEN: GuideRef = at("connect-instagram", "token");
    pub const X_COSTS: GuideRef = at("connect-x", "costs");
    pub const COSTS_MONTH: GuideRef = at("costs", "month");
    pub const COSTS_BUDGETS: GuideRef = at("costs", "budgets");
    pub const COSTS_RATES: GuideRef = at("costs", "rates");
    pub const JOBS_TEST: GuideRef = at("jobs", "test");
    pub const KEYS_KEPT: GuideRef = at("api-keys", "where-kept");
    pub const KEYS_PLANS: GuideRef = at("api-keys", "plans");
    pub const DECISION_ENGINE: GuideRef = at("ai-providers", "decision-engine");
    pub const HIGGSFIELD_PLAN: GuideRef = at("api-keys", "higgsfield-plan");
    pub const CLAUDE_PLAN: GuideRef = at("claude-plan", "card");
    pub const TEXT_PROVIDER: GuideRef = at("ai-providers", "text");
    pub const AI_ROUTES: GuideRef = at("ai-providers", "routes");
    pub const AI_CHECKS: GuideRef = at("ai-providers", "checks");
    /// The checks of the user's own work (#789).
    pub const AI_REVIEWS_SCRIPT: GuideRef = at("ai-reviews", "script");
    pub const AI_REVIEWS_SCENE_PLAN: GuideRef = at("ai-reviews", "scene-plan");
    pub const AI_REVIEWS_PICTURES: GuideRef = at("ai-reviews", "pictures");
    pub const AI_REVIEWS_CLIPS: GuideRef = at("ai-reviews", "clips");
    pub const AI_REVIEWS_DOSSIER: GuideRef = at("ai-reviews", "dossier");
    pub const AI_REVIEWS_NARRATION: GuideRef = at("ai-reviews", "narration");
    pub const AI_REVIEWS_POST_TEXTS: GuideRef = at("ai-reviews", "post-texts");
    pub const AI_REVIEWS_BY_ITSELF: GuideRef = at("ai-reviews", "by-itself");
    pub const SETTINGS_INTERFACE_STYLE: GuideRef = at("settings", "interface-style");
    pub const SETTINGS_FOLLOW: GuideRef = at("settings", "follow");
    pub const SETTINGS_DENSITY: GuideRef = at("settings", "density");
    pub const SETTINGS_SCENES_VIEW: GuideRef = at("settings", "scenes-view");
    pub const LANGUAGE_TOURS: GuideRef = at("language-and-help", "tours");
    pub const LANGUAGE_HELP_MODEL: GuideRef = at("language-and-help", "help-model");
    pub const METRICS_ON_START: GuideRef = at("metrics-sync", "on-start");
    pub const AGENT_ON: GuideRef = at("background-agent", "turn-on");
    pub const SHORTCUTS_LISTS: GuideRef = at("shortcuts", "lists");
    pub const SHORTCUTS_GUIDE: GuideRef = at("shortcuts", "guide");
    pub const PRIVACY_POLICY: GuideRef = at("privacy", "youtube");
    pub const PRIVACY_SHARED: GuideRef = at("privacy", "shared");
    pub const DOSSIER_SETTINGS_CHANNELS: GuideRef = at("dossier-settings", "channels");
    pub const DOSSIER_SETTINGS_LICENCES: GuideRef = at("dossier-settings", "licences");
    pub const DOSSIER_SETTINGS_REVIEW_MODEL: GuideRef = at("dossier-settings", "media-review");
    pub const DOSSIER_SETTINGS_INDEX_LEADS: GuideRef = at("dossier-settings", "index-leads");
    pub const CHECKS_REUSE: GuideRef = at("checks-settings", "reuse-threshold");
    pub const CHECKS_VARIETY: GuideRef = at("checks-settings", "variety");
    pub const CHECKS_PACING: GuideRef = at("checks-settings", "pacing");
    pub const CHECKS_EXCERPTS: GuideRef = at("checks-settings", "excerpts");
    pub const EDITOR_REUSE: GuideRef = at("editor", "reuse");
    pub const EDITOR_PACING: GuideRef = at("editor", "pacing");
    pub const EDITOR_FOOTAGE: GuideRef = at("editor", "footage-map");
    pub const EDITOR_EXCERPTS: GuideRef = at("editor", "excerpts");
    pub const CHANNELS_FINISH: GuideRef = at("channels", "finish");
    pub const CHANNELS_GRAPHICS: GuideRef = at("channels", "graphics");
    pub const DOSSIER_FINISH: GuideRef = at("dossier", "finish");
    pub const PROJECT_KEYS: GuideRef = at("project-keys", "own-keys");
    pub const PROJECT_BUDGETS: GuideRef = at("project-keys", "budgets");
    pub const COSTS_PROJECT_KEYS: GuideRef = at("costs", "project-keys");

    #[cfg(test)]
    pub const ALL: [GuideRef; 233] = [
        HIGHLIGHTS_BATCH,
        HIGHLIGHTS_RESULTS,
        HIGHLIGHTS_SOURCES,
        HIGHLIGHTS_FILE,
        HIGHLIGHTS_RANGE,
        HIGHLIGHTS_CHANNEL,
        HIGHLIGHTS_LINK,
        HIGHLIGHTS_READING,
        HIGHLIGHTS_SPEAKERS,
        HIGHLIGHTS_FIND,
        HIGHLIGHTS_SEEN,
        HIGHLIGHTS_FROM_LINK,
        HIGHLIGHTS_MATCH,
        HIGHLIGHTS_REVIEW,
        HIGHLIGHTS_MARK,
        FIRST_STEPS,
        RESEARCH_SEEDS,
        RESEARCH_RUN,
        RESEARCH_SCORES,
        THEMES_SUGGEST,
        THEMES_IN_LINE,
        THEMES_REASONS,
        PERFORMANCE_CHART,
        PERFORMANCE_LINK,
        PERFORMANCE_POSTS,
        PERFORMANCE_NUMBERS,
        PERFORMANCE_SYNC,
        PROJECTS_NARRATOR,
        PROJECTS_LENGTH,
        PROJECTS_STYLE,
        PROJECTS_MODELS,
        PROJECTS_MODE,
        PROJECTS_LEARNED_STYLE,
        STYLES_LEARNED_LOOK,
        STYLES_WRITE_AGAIN,
        STYLES_BOARDS,
        STYLES_APPLY,
        DOSSIER_START,
        DOSSIER_MARKS,
        DOSSIER_ENTRIES,
        DOSSIER_REVIEW,
        DOSSIER_REAL_PEOPLE,
        DOSSIER_RESEARCH,
        DOSSIER_QUESTIONS,
        DOSSIER_RUNS,
        DOSSIER_BIBLE,
        DOSSIER_WORLD,
        DOSSIER_RESEARCH_DEPTH,
        DOSSIER_DECLARED,
        DOSSIER_BASIS,
        DOSSIER_OWN_FOOTAGE,
        DOSSIER_MEDIA_TERMS,
        DOSSIER_MEDIA_POOL,
        DOSSIER_MEDIA_REVIEW,
        MEDIA_BANKS,
        MEDIA_BANKS_CUSTOM,
        MEDIA_BANKS_SENT,
        GUIDE_RENDERERS,
        GUIDE_DEFAULT,
        CUSTOM_BROWSERS,
        CUSTOM_BROWSER_CHOICE,
        THREE_D_BLENDER,
        THREE_D_DEVICE,
        PRIVACY_SHARED,
        DOSSIER_SETTINGS_CHANNELS,
        DOSSIER_SETTINGS_LICENCES,
        DOSSIER_SETTINGS_REVIEW_MODEL,
        DOSSIER_SETTINGS_INDEX_LEADS,
        HIGHLIGHT_VIDEO_CREDIT,
        HIGHLIGHTS_MAKE,
        BRIEF_ANGLE,
        BRIEF_CLAIMS,
        BRIEF_WORDS,
        BRIEF_CONFIRM,
        SCRIPT_WRITE,
        SCRIPT_REVIEW,
        SCRIPT_CLAIMS,
        SCRIPT_DOSSIER_CHECK,
        SCRIPT_MUSIC,
        SCRIPT_MUSIC_TRACK,
        SCRIPT_VERSIONS,
        NARRATION_GENERATE,
        NARRATION_PLAY,
        NARRATION_STALE,
        NARRATION_IMPORT,
        NARRATION_DELIVERY,
        CAPTURE_IMPORT,
        CAPTURE_SPEND,
        CAPTURE_TEST,
        CAPTURE_TAKES,
        CAPTURE_MODE,
        CAPTURE_ANALYSIS,
        CAPTURE_CONTROL,
        CAPTURE_REVIEW,
        CAPTURE_SET,
        CAPTURE_PREFLIGHT,
        CAPTURE_PERFORMED,
        CAPTURE_TAKE_PROMPT,
        CAPTURE_DRAFT_FINAL,
        CAPTURE_BYTEPLUS,
        CAPTURE_KLING,
        CAPTURE_REMOVE,
        SCENES_PLAN,
        SCENES_REDRAW,
        SCENES_CHAT,
        SCENES_AD,
        SCENES_FOUND,
        SCENES_CUSTOM,
        SCENES_CUSTOM_CHECKS,
        SCENES_THREE_D,
        SCENES_THREE_D_WRITTEN,
        CHECKS_REUSE,
        CHECKS_VARIETY,
        CHECKS_PACING,
        CHECKS_EXCERPTS,
        EDITOR_REUSE,
        EDITOR_PACING,
        EDITOR_FOOTAGE,
        EDITOR_EXCERPTS,
        CHANNELS_FINISH,
        CHANNELS_GRAPHICS,
        DOSSIER_FINISH,
        SCENES_SHOT_LOOK,
        SCENES_END_CARD,
        SCENES_PRODUCT_CHECK,
        CLIPS_PRODUCT_CHECK,
        SCENES_CAST,
        SCENES_SHEET,
        SCENES_PROPS,
        SCENES_SAME_PLACE,
        SCENES_STYLE,
        SCENES_FIT,
        SCENES_REPLAN,
        SCENES_PLACE,
        CLIPS_ANIMATE,
        CLIPS_REVIEW,
        CLIPS_DRAFTS,
        CLIPS_STRETCH,
        CLIPS_FOLLOW_ON,
        CLIPS_MOTION_GUIDE,
        CLIPS_CHAT,
        PRODUCTS_LIBRARY,
        PRODUCTS_BRIEF,
        PRODUCTS_FACTS,
        PRODUCTS_OWNER,
        PRODUCTS_PICTURES,
        PRODUCTS_CONCEPT,
        PRODUCTS_LOGO,
        PRODUCTS_ARCHIVE,
        PRODUCTS_SHEET,
        PRODUCTS_RESEARCH,
        PRODUCTS_CLAIMS,
        PRODUCTS_ANGLES,
        PRODUCTS_ANGLE_REVIEW,
        PRODUCTS_LOOSE_AUDIENCES,
        PERSONAS_LIBRARY,
        PERSONAS_VOICE,
        PERSONAS_PRESETS,
        PERSONAS_SAMPLE,
        PERSONAS_SHARE,
        PERSONAS_REALISTIC,
        PERSONAS_LOOK,
        PERSONAS_LOOK_ASSET,
        TEMPLATES_VERSIONS,
        TEMPLATES_FIELDS,
        TEMPLATES_VARIABLES,
        RENDER_TARGETS,
        RENDER_SETTINGS,
        RENDER_LAST,
        CHANNELS_PERSONA,
        CHANNELS_PRODUCTION,
        CHANNELS_STYLE,
        CHANNELS_DEFAULTS,
        CHANNELS_DEFAULT_STYLE,
        CHANNELS_CLIP_FIT,
        CHANNELS_CLIP_DRAFTS,
        ACCOUNTS_ONE,
        ACCOUNTS_METADATA,
        ACCOUNTS_PRESET,
        CREDENTIALS_KEPT,
        UPLOADING_NETWORKS,
        UPLOADING_METADATA,
        UPLOADING_TITLES,
        UPLOADING_CHAPTERS,
        UPLOADING_THUMBNAIL,
        UPLOADING_DISCLOSURE,
        UPLOADING_VARIETY,
        UPLOADING_REVIEW,
        UPLOADING_COMMERCIAL,
        UPLOADING_AD_REVIEW,
        UPLOAD_STATES,
        YOUTUBE_KEPT_PRIVATE,
        UPLOADING_POST,
        EXPORTING_OUTDATED,
        EXPORTING_ADS,
        YOUTUBE_UPLOAD,
        INSTAGRAM_UPLOAD,
        INSTAGRAM_TOKEN,
        X_COSTS,
        COSTS_MONTH,
        COSTS_BUDGETS,
        COSTS_RATES,
        JOBS_TEST,
        KEYS_KEPT,
        KEYS_PLANS,
        DECISION_ENGINE,
        HIGGSFIELD_PLAN,
        CLAUDE_PLAN,
        TEXT_PROVIDER,
        AI_ROUTES,
        AI_CHECKS,
        AI_REVIEWS_SCRIPT,
        AI_REVIEWS_SCENE_PLAN,
        AI_REVIEWS_PICTURES,
        AI_REVIEWS_CLIPS,
        AI_REVIEWS_DOSSIER,
        AI_REVIEWS_NARRATION,
        AI_REVIEWS_POST_TEXTS,
        AI_REVIEWS_BY_ITSELF,
        SETTINGS_INTERFACE_STYLE,
        SETTINGS_FOLLOW,
        SETTINGS_DENSITY,
        SETTINGS_SCENES_VIEW,
        LANGUAGE_TOURS,
        LANGUAGE_HELP_MODEL,
        METRICS_ON_START,
        AGENT_ON,
        SHORTCUTS_LISTS,
        SHORTCUTS_GUIDE,
        PRIVACY_POLICY,
        PROJECT_KEYS,
        PROJECT_BUDGETS,
        COSTS_PROJECT_KEYS,
    ];
}

/// The Jobs panel's "Tour this panel", once the panel has jobs to show.
/// The panel sits beside the screen, so Shift+F1 stays the screen's.
pub fn panel_tour(bardo: &Bardo, has_content: bool, cx: &App) -> Option<AnyElement> {
    let tour = bardo.place_tour(TourPlace::Screen(Destination::Jobs), has_content)?;
    Some(
        tour_button(
            bardo,
            "tour-this-panel",
            Text::TourThisPanel,
            tour,
            false,
            cx,
        )
        .into_any_element(),
    )
}

/// The missed posts list's "Tour this list", the one tour that runs while
/// the list is up (Shift+F1 there). Hidden while another tour waits behind
/// the list, which Shift+F1 leaves alone too.
pub fn missed_posts_tour(bardo: &Bardo, cx: &App) -> Option<AnyElement> {
    if bardo.tour_step(false).is_some() {
        return None;
    }
    let tour = bardo.place_tour(TourPlace::Missed, true)?;
    Some(
        tour_button(bardo, "tour-this-list", Text::TourThisList, tour, true, cx).into_any_element(),
    )
}

fn tour_button(
    bardo: &Bardo,
    id: &'static str,
    label: Text,
    tour: ScreenTour,
    key: bool,
    cx: &App,
) -> impl IntoElement {
    let started = tour.tour;
    let tip_id = gpui_kit::ElementId::from(id);
    let button = kit::button_with_icon(id, Lucide::BookOpen, tr(bardo, label), kit::Rank::Quiet)
        .on_click(move |_, window, cx| start_tour(started, window, cx));
    h_flex()
        .gap_1()
        .items_center()
        .child(kit::line_start(button).tip_if(tip_id, key.then(|| SharedString::from("Shift+F1"))))
        .when(tour.new, |row| {
            row.child(kit::chip(kit::Tone::Info, tr(bardo, Text::TourNew), cx))
        })
}

/// An ⓘ whose popover ends with "More in the guide", opening `section`
/// (one of [`refs`]).
pub fn info(
    bardo: &Bardo,
    id: impl Into<ElementId>,
    text: SharedString,
    section: GuideRef,
) -> Popover {
    kit::info_more(
        id,
        about(bardo, section),
        text,
        tr(bardo, Text::GuideMoreInGuide),
        move |window, cx| {
            open_section(section, window, cx);
        },
    )
}

/// What the ⓘ that leads to `section` is about.
fn about(bardo: &Bardo, section: GuideRef) -> kit::InfoAbout {
    let page = bardo.guide().page(section.page);
    let title = page.map(|page| match page.section(section.section) {
        Some(section) => section.title.clone(),
        None => page.title.clone(),
    });
    kit::InfoAbout {
        says: tr(bardo, Text::InfoAbout),
        section: title.unwrap_or_default().into(),
    }
}

/// [`info`] in the editor, which keeps its own colors under every theme:
/// the mark in `ink`, over `hover` under the mouse.
pub fn info_inked(
    bardo: &Bardo,
    id: impl Into<ElementId>,
    colors: (gpui_kit::Hsla, gpui_kit::Hsla),
    text: SharedString,
    section: GuideRef,
    cx: &App,
) -> Popover {
    kit::info_more_inked(
        id,
        about(bardo, section),
        colors,
        text,
        tr(bardo, Text::GuideMoreInGuide),
        move |window, cx| {
            open_section(section, window, cx);
        },
        cx,
    )
}

/// A field's hint that took an info mark's place (#402): `text` under
/// the field while it is `focused`, ending with "More in the guide",
/// which opens `section` (one of [`refs`]).
pub fn hint(bardo: &Bardo, text: SharedString, section: GuideRef, focused: bool) -> FieldHint {
    FieldHint::while_focused(text, tr(bardo, Text::GuideMoreInGuide), section, focused)
}

/// The guide's link of a form's group, beside its name: one for all its
/// fields, to `section` (one of [`refs`]).
pub fn more(bardo: &Bardo, section: GuideRef) -> (SharedString, GuideRef) {
    (tr(bardo, Text::GuideMoreInGuide), section)
}

/// A line that always shows under what it explains (a post's state, a
/// choice of buttons), ending with "More in the guide", which opens
/// `section`: what an info mark said where there is no field to hold
/// the focus and no title (#555).
pub fn note(
    bardo: &Bardo,
    id: impl Into<ElementId>,
    text: SharedString,
    section: GuideRef,
    cx: &App,
) -> gpui_kit::Div {
    kit::guide_note(id, text, tr(bardo, Text::GuideMoreInGuide), section, cx)
}

/// What the keys over a collection do, for the screen's help, with the
/// guide `section` that says more.
pub fn keys_hint(bardo: &Bardo, text: Text, section: GuideRef) -> KeysHint {
    KeysHint {
        text: tr(bardo, text),
        section,
    }
}

/// A row of the help menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MenuItem {
    /// *More in the guide*, under the screen's sentence of that number.
    More(usize),
    UserGuide,
    AskBardo,
    Tour(TourId),
    /// The current screen's tour (Shift+F1 unless the stage has one).
    ScreenTour(TourId),
    /// The tour of the open project's stage on screen (Shift+F1).
    StageTour(TourId),
    /// The Jobs panel's tour, while the panel is open.
    PanelTour(TourId),
    Resume,
    Shortcuts,
    Reset,
}

/// What a card's button does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Act {
    Send(GuideEvent),
    CloseShortcuts,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Primary,
    Outline,
    Ghost,
}

/// What the help menu shows for the screen under it.
#[derive(Debug, Clone, Default)]
pub struct HelpMenu {
    pub lines: Vec<HelpLine>,
    pub screen_tour: Option<ScreenTour>,
    pub stage_tour: Option<ScreenTour>,
    pub panel_tour: Option<ScreenTour>,
}

/// What the Guide shows, most urgent first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Layer {
    Tour(TourStepView),
    /// A pointer (#419): it holds nothing, so the tour comes first and
    /// the cards under it wait.
    Pointer(PointerView),
    Shortcuts,
    Menu(usize),
    Offer,
}

pub struct Guide {
    bardo: Entity<Bardo>,
    missed: Entity<MissedPosts>,
    focus: FocusHandle,
    /// Where focus was before a card took it, given back when it closes.
    restore: Option<FocusHandle>,
    /// What was shown last frame, so focus moves only when it changes.
    shown: Option<Layer>,
    /// The words of the answer's step shown last frame.
    answer: Option<String>,
    /// The help menu, with its highlighted row, while open.
    menu: Option<usize>,
    /// The scroll of the menu's sentences, which follows the highlight.
    said_scroll: gpui_kit::ScrollHandle,
    /// The scroll of the text of the card on screen (a tour's step, a
    /// pointer or the shortcuts), where it has no room for all of it.
    text_scroll: gpui_kit::ScrollHandle,
    /// The tour the screen under the menu offers.
    screen_tour: Option<ScreenTour>,
    /// The tour the project stage under the menu offers.
    stage_tour: Option<ScreenTour>,
    /// The tour the Jobs panel offers, while it is open beside the screen.
    panel_tour: Option<ScreenTour>,
    /// The video on the screen a tour runs over: its steps name who writes
    /// it (#1055).
    video: Option<bardo_app::bardo_domain::VideoProjectId>,
    /// What the screen under the menu says of itself: its first lines.
    lines: Vec<HelpLine>,
    shortcuts: bool,
    /// The card button the keyboard is on.
    button: Option<usize>,
    motion: Rc<RefCell<Motion>>,
    /// Why the last menu action failed.
    problem: Option<Text>,
    /// Over the editor only its tours show: no offer, menu or shortcuts
    /// card, and the missed posts, not drawn there, hold nothing back.
    over_editor: bool,
    /// The Guide is open over the editor: its help button has its menu,
    /// and the menu its shortcuts card.
    covers_editor: bool,
}

impl EventEmitter<GuideEvent> for Guide {}

impl Guide {
    pub fn new(bardo: Entity<Bardo>, missed: Entity<MissedPosts>, cx: &mut Context<Self>) -> Self {
        Self {
            bardo,
            missed,
            focus: cx.focus_handle(),
            restore: None,
            shown: None,
            answer: None,
            menu: None,
            said_scroll: gpui_kit::ScrollHandle::new(),
            text_scroll: gpui_kit::ScrollHandle::new(),
            screen_tour: None,
            stage_tour: None,
            panel_tour: None,
            video: None,
            lines: Vec::new(),
            shortcuts: false,
            button: None,
            motion: Rc::default(),
            problem: None,
            over_editor: false,
            covers_editor: false,
        }
    }

    /// The editor opened over the screens (`true`) or closed.
    pub fn set_over_editor(&mut self, over: bool, cx: &mut Context<Self>) {
        if self.over_editor != over {
            self.over_editor = over;
            self.menu = None;
            self.shortcuts = false;
            cx.notify();
        }
    }

    /// The video on the screen under the cards, as the shell draws it.
    pub fn over_video(&mut self, video: Option<bardo_app::bardo_domain::VideoProjectId>) {
        self.video = video;
    }

    /// The Guide opened over the editor (`true`) or gave it back.
    pub fn set_covers_editor(&mut self, covers: bool, cx: &mut Context<Self>) {
        if self.covers_editor != covers {
            self.covers_editor = covers;
            self.menu = None;
            self.shortcuts = false;
            cx.notify();
        }
    }

    pub fn is_menu_open(&self) -> bool {
        self.menu.is_some()
    }

    /// A screen's help button was pressed: opens or closes the help
    /// menu, which starts with what the screen says of itself and offers
    /// the tours of the screen, of the project stage and of the Jobs
    /// panel under it.
    pub fn toggle_menu(&mut self, asked: HelpMenu, cx: &mut Context<Self>) {
        self.menu = match self.menu {
            Some(_) => None,
            None => Some(0),
        };
        self.screen_tour = asked.screen_tour;
        self.stage_tour = asked.stage_tour;
        self.panel_tour = asked.panel_tour;
        self.lines = asked.lines;
        self.problem = None;
        self.show_row(cx);
        cx.notify();
    }

    /// The tour moved: the keyboard goes back to Next.
    pub fn moved(&mut self, cx: &mut Context<Self>) {
        self.button = None;
        self.menu = None;
        cx.notify();
    }

    /// F1 opened the guide: the menu and the shortcuts card close.
    pub fn close_cards(&mut self, cx: &mut Context<Self>) {
        self.button = None;
        self.menu = None;
        self.shortcuts = false;
        cx.notify();
    }

    /// Reset failed: the menu stays open and says so.
    pub fn reset_failed(&mut self, cx: &mut Context<Self>) {
        self.menu = Some(0);
        self.problem = Some(Text::GuideResetFailed);
        self.show_row(cx);
        cx.notify();
    }

    fn layer(&self, cx: &App) -> Option<Layer> {
        if self.over_editor {
            let bardo = self.bardo.read(cx);
            return bardo
                .tour_step(false)
                .map(Layer::Tour)
                .or_else(|| bardo.pointer().map(Layer::Pointer))
                .or_else(|| self.card().filter(|_| self.covers_editor));
        }
        let missed_open = self.missed.read(cx).is_open();
        if missed_open {
            // The missed posts come first; any tour but theirs waits behind
            // them.
            return self.bardo.read(cx).tour_step(true).map(Layer::Tour);
        }
        let bardo = self.bardo.read(cx);
        if let Some(step) = bardo.tour_step(false) {
            return Some(Layer::Tour(step));
        }
        if let Some(pointer) = bardo.pointer() {
            return Some(Layer::Pointer(pointer));
        }
        if let Some(card) = self.card() {
            return Some(card);
        }
        (bardo.tour_offer() && !bardo.bar_over_screens()).then_some(Layer::Offer)
    }

    #[cfg(test)]
    pub(crate) fn menu_drawn_for_tests(&self, cx: &App) -> bool {
        matches!(self.layer(cx), Some(Layer::Menu(_)))
    }

    /// The shortcuts card or the help menu, while one is open.
    fn card(&self) -> Option<Layer> {
        match self.shortcuts {
            true => Some(Layer::Shortcuts),
            false => self.menu.map(Layer::Menu),
        }
    }

    /// The menu's rows, in the keyboard's order: *More in the guide*
    /// under each of the screen's sentences that has more, the tours of
    /// what is on screen, the guide and Ask Bardo, then the welcome tour
    /// and the rest; the other screens' tours start from their screens
    /// and their guide pages.
    fn menu_items(&self, cx: &App) -> Vec<MenuItem> {
        let bardo = self.bardo.read(cx);
        let mut items: Vec<MenuItem> = self
            .lines
            .iter()
            .enumerate()
            .filter(|(_, line)| line.section.is_some())
            .map(|(ix, _)| MenuItem::More(ix))
            .collect();
        items.extend(self.screen_tour.map(|tour| MenuItem::ScreenTour(tour.tour)));
        items.extend(self.stage_tour.map(|tour| MenuItem::StageTour(tour.tour)));
        items.extend(self.panel_tour.map(|tour| MenuItem::PanelTour(tour.tour)));
        items.extend([
            MenuItem::UserGuide,
            MenuItem::AskBardo,
            MenuItem::Tour(TourId::Welcome),
        ]);
        if bardo.resumable_tour().is_some() {
            items.push(MenuItem::Resume);
        }
        items.extend([MenuItem::Shortcuts, MenuItem::Reset]);
        items
    }

    fn pick(&mut self, item: MenuItem, cx: &mut Context<Self>) {
        self.menu = None;
        match item {
            MenuItem::More(line) => {
                if let Some(section) = self.lines.get(line).and_then(|line| line.section) {
                    cx.emit(GuideEvent::Section(section));
                }
            }
            MenuItem::UserGuide => cx.emit(GuideEvent::OpenGuide),
            MenuItem::AskBardo => cx.emit(GuideEvent::AskBardo),
            MenuItem::Tour(tour)
            | MenuItem::ScreenTour(tour)
            | MenuItem::StageTour(tour)
            | MenuItem::PanelTour(tour) => cx.emit(GuideEvent::Start(tour)),
            MenuItem::Resume => cx.emit(GuideEvent::Resume),
            MenuItem::Shortcuts => self.shortcuts = true,
            MenuItem::Reset => cx.emit(GuideEvent::Reset),
        }
        cx.notify();
    }

    fn act(&mut self, act: Act, cx: &mut Context<Self>) {
        match act {
            Act::Send(event) => cx.emit(event),
            Act::CloseShortcuts => self.shortcuts = false,
        }
        cx.notify();
    }

    /// The buttons of the card on screen, in Tab order, and the one Enter
    /// presses when Tab was not used.
    fn buttons(layer: Layer) -> (Vec<(Text, Kind, Act)>, usize) {
        match layer {
            Layer::Tour(step) => {
                let mut buttons = vec![(Text::TourSkip, Kind::Ghost, Act::Send(GuideEvent::Skip))];
                if let Some(guide) = step.guide {
                    buttons.push((
                        Text::TourLearnMore,
                        Kind::Ghost,
                        Act::Send(GuideEvent::LearnMore(guide)),
                    ));
                }
                if !step.is_first() {
                    buttons.push((Text::TourBack, Kind::Outline, Act::Send(GuideEvent::Back)));
                }
                let next = if step.is_last() {
                    Text::TourFinish
                } else {
                    Text::TourNext
                };
                buttons.push((next, Kind::Primary, Act::Send(GuideEvent::Next)));
                let last = buttons.len() - 1;
                (buttons, last)
            }
            Layer::Offer => (
                vec![
                    (
                        Text::TourOfferNever,
                        Kind::Ghost,
                        Act::Send(GuideEvent::Decline { never: true }),
                    ),
                    (
                        Text::TourOfferNotNow,
                        Kind::Ghost,
                        Act::Send(GuideEvent::Decline { never: false }),
                    ),
                    (
                        Text::TourOfferStart,
                        // The screen keeps its own primary button: the
                        // offer stands beside it, not over it (#869).
                        Kind::Outline,
                        Act::Send(GuideEvent::Start(TourId::Welcome)),
                    ),
                ],
                2,
            ),
            Layer::Pointer(pointer) => {
                let mut buttons: Vec<(Text, Kind, Act)> = pointer
                    .offers
                    .into_iter()
                    .flatten()
                    .map(|offer| {
                        let label = match offer.kind {
                            OfferKind::Switcher => Text::PointerOfferSwitcher,
                            OfferKind::Videos => Text::PointerOfferVideos,
                            OfferKind::Instead => Text::PointerOfferInstead,
                        };
                        (
                            label,
                            Kind::Outline,
                            Act::Send(GuideEvent::PointerFollow(offer.target)),
                        )
                    })
                    .collect();
                if let Some(conversation) = pointer.answer {
                    buttons.push((
                        Text::PointerBackToAnswer,
                        Kind::Outline,
                        Act::Send(GuideEvent::PointerBack(conversation)),
                    ));
                }
                buttons.push((
                    Text::PointerGotIt,
                    Kind::Primary,
                    Act::Send(GuideEvent::PointerDone),
                ));
                // Enter takes the first offer of a blocked pointer: what
                // the card says to do; an answer's step goes back to it.
                (buttons, 0)
            }
            Layer::Shortcuts => (
                vec![(Text::ShortcutsClose, Kind::Primary, Act::CloseShortcuts)],
                0,
            ),
            Layer::Menu(_) => (Vec::new(), 0),
        }
    }

    /// Tab, or Shift+Tab for `back`, on a card or in the menu: to the next
    /// of its own buttons or rows, not to what is behind it.
    fn on_tab(&mut self, back: bool, cx: &mut Context<Self>) {
        let Some(layer) = self.layer(cx) else {
            return;
        };
        let next = |at: usize, count: usize| match back {
            true => (at + count - 1) % count,
            false => (at + 1) % count,
        };
        if let Layer::Menu(_) = layer {
            let count = self.menu_items(cx).len();
            self.menu = self.menu.filter(|_| count > 0).map(|row| next(row, count));
            self.show_row(cx);
        } else {
            let (buttons, default) = Self::buttons(layer);
            let at = self.button.unwrap_or(default).min(buttons.len() - 1);
            self.button = Some(next(at, buttons.len()));
        }
        cx.notify();
    }

    /// Brings the highlighted *More in the guide* into view, with the
    /// sentence over it.
    fn show_row(&self, cx: &App) {
        let items = self.menu_items(cx);
        if let Some(MenuItem::More(line)) = self.menu.and_then(|row| items.get(row)) {
            self.said_scroll.scroll_to_item(*line);
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(layer) = self.layer(cx) else {
            return;
        };
        let stroke = &event.keystroke;
        let modifiers = stroke.modifiers;
        if modifiers.control || modifiers.alt || modifiers.platform {
            return;
        }
        let key = stroke.key.as_str();
        if let Layer::Menu(row) = layer {
            let count = self.menu_items(cx).len();
            match key {
                "down" => self.menu = Some((row + 1) % count),
                "up" => self.menu = Some((row + count - 1) % count),
                "enter" | "space" => {
                    let item = self.menu_items(cx)[row.min(count - 1)];
                    self.pick(item, cx);
                }
                "escape" => self.menu = None,
                _ => return,
            }
            self.show_row(cx);
            cx.stop_propagation();
            cx.notify();
            return;
        }
        let (buttons, default) = Self::buttons(layer);
        let focused = self.button.unwrap_or(default).min(buttons.len() - 1);
        match (layer, key) {
            (Layer::Tour(_), "right") => cx.emit(GuideEvent::Next),
            (Layer::Tour(step), "left") if !step.is_first() => cx.emit(GuideEvent::Back),
            (Layer::Tour(_), "escape") => cx.emit(GuideEvent::Close),
            (Layer::Pointer(_), "escape") => cx.emit(GuideEvent::PointerDone),
            (Layer::Offer, "escape") => cx.emit(GuideEvent::Decline { never: false }),
            (Layer::Shortcuts, "escape") => self.shortcuts = false,
            (Layer::Tour(_) | Layer::Pointer(_) | Layer::Shortcuts, "up") => self.scroll_text(-1.),
            (Layer::Tour(_) | Layer::Pointer(_) | Layer::Shortcuts, "down") => self.scroll_text(1.),
            (_, "enter" | "space") => self.act(buttons[focused].2, cx),
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// Moves the card's text by half of what shows of it, down for `1.` and
    /// up for `-1.`, so the line being read stays on screen.
    fn scroll_text(&self, way: f32) {
        let scroll = &self.text_scroll;
        let mut offset = scroll.offset();
        let step = scroll.bounds().size.height / 2.;
        offset.y = (offset.y - step * way).clamp(-scroll.max_offset().y, kit::fixed(0.));
        scroll.set_offset(offset);
    }

    fn button_row(&self, layer: Layer, cx: &mut Context<Self>) -> AnyElement {
        let (buttons, default) = Self::buttons(layer);
        let focused = self.button.unwrap_or(default);
        let t = look(cx).tokens;
        let bardo = self.bardo.read(cx);
        let mut lead = Vec::new();
        let mut trail = Vec::new();
        for (ix, (text, kind, act)) in buttons.into_iter().enumerate() {
            let label = match (text, act) {
                (Text::PointerOfferInstead, Act::Send(GuideEvent::PointerFollow(target))) => {
                    SharedString::from(
                        bardo.text_with(text, &[("place", &bardo.place_name(target.place))]),
                    )
                }
                _ => tr(bardo, text),
            };
            // The card lies over the screen, which it dims: its action
            // leads as a dialog's does, and nothing behind it is primary.
            let rank: kit::Asked = match kind {
                Kind::Primary => kit::Lead::Dialog.into(),
                Kind::Outline => kit::Rank::Secondary.into(),
                Kind::Ghost => kit::Rank::Quiet.into(),
            };
            let button = kit::button(
                ElementId::Name(format!("guide-button-{ix}").into()),
                label,
                rank,
            );
            // The first quiet one starts the line under the card's text.
            let starts = kind == Kind::Ghost && lead.is_empty();
            let button = button.when(starts, |button| button.px(kit::scaled(kit::START_PAD)));
            let button = button.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.act(act, cx);
            }));
            // The keyboard's button wears the focus ring; the others keep
            // the same room so nothing moves when Tab does.
            // The ring's room and the outline are 3 px.
            let framed = div()
                .debug_selector(|| format!("guide-button-{ix}"))
                .p(kit::scaled(1.))
                .rounded(t.radius + kit::fixed(3.))
                .border_2()
                .when(starts, |framed| {
                    framed.ml(-kit::scaled(kit::START_PAD + 3.))
                })
                .border_color(if ix == focused {
                    t.focus
                } else {
                    gpui_kit::transparent_black()
                })
                .child(button);
            // *Not now* stands beside what it answers, *Start the tour*.
            if kind == Kind::Ghost && text != Text::TourOfferNotNow {
                lead.push(framed.into_any_element());
            } else {
                trail.push(framed.into_any_element());
            }
        }
        // A blocked pointer's offers are long ("Show it on Global library ›
        // Products"): one under the other, on the right, then Got it.
        if matches!(layer, Layer::Pointer(_)) {
            return v_flex()
                .gap_1()
                .items_end()
                .children(trail)
                .into_any_element();
        }
        // Long labels (Portuguese in a monospace theme) wrap the trailing
        // buttons to a line of their own, still on the right, rather than
        // past the card's edge. `ml_auto` alone keeps them right: adding
        // `justify_between` counts the free space twice and pushes them
        // out of the card when the row does not wrap.
        h_flex()
            .flex_wrap()
            .gap_x_2()
            .gap_y_1()
            .items_center()
            .child(h_flex().gap_1().children(lead))
            .child(h_flex().ml_auto().gap_1().children(trail))
            .into_any_element()
    }

    /// A card's frame: the surface, an outline that holds on the scrim,
    /// and the keyboard. It is never taller than the room the spotlight
    /// leaves it: what may be long inside it scrolls, and its buttons stay
    /// in the window.
    fn frame(&self, width: f32, cx: &mut Context<Self>) -> gpui_kit::Stateful<gpui_kit::Div> {
        kit::overlay(cx)
            .id("guide-card")
            .debug_selector(|| "guide-card".to_owned())
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .on_action(cx.listener(|this, _: &kit::NextStop, _, cx| this.on_tab(false, cx)))
            .on_action(cx.listener(|this, _: &kit::PreviousStop, _, cx| this.on_tab(true, cx)))
            .w(kit::scaled(width))
            .max_w_full()
            .max_h_full()
            .p_4()
            .gap_2()
    }

    /// A card's text, which scrolls when the card has no room for all of
    /// it, by the wheel or by ↑ and ↓ ([`Self::scroll_text`]), with a bar
    /// that says so.
    fn scrolled(&self, body: impl IntoElement) -> gpui_kit::Div {
        // Out to the card's edge, so the bar stands in its padding
        // and never over the text.
        v_flex()
            .relative()
            .min_h_0()
            .mr_neg_4()
            .child(
                div()
                    .id("guide-card-text")
                    .debug_selector(|| "guide-card-text".to_owned())
                    .min_h_0()
                    .pr_4()
                    .scrolls_y()
                    .track_scroll(&self.text_scroll)
                    .child(body),
            )
            .child(kit::scroll_mark(&self.text_scroll))
    }

    /// The card of a tour's step or a pointer: `body` scrolls between the
    /// title and the buttons when the window has no room for all of it.
    fn explained(
        &self,
        header: impl IntoElement,
        title: impl IntoElement,
        body: impl IntoElement,
        buttons: AnyElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.frame(CARD_WIDTH, cx)
            .w_full()
            .child(div().flex_none().child(header))
            .child(div().flex_none().child(title))
            .child(self.scrolled(body))
            .child(div().flex_none().pt_1().child(buttons))
            .into_any_element()
    }

    fn tour_card(&self, step: TourStepView, cx: &mut Context<Self>) -> AnyElement {
        let t = look(cx).tokens;
        let bardo = self.bardo.read(cx);
        let _writing = self.video.map(|video| bardo.writing_for(video));
        let count = bardo.text_with(
            Text::TourStepCount,
            &[
                ("n", &step.number.to_string()),
                ("count", &step.count.to_string()),
            ],
        );
        let header = h_flex()
            .justify_between()
            .text_caption()
            .text_color(t.text2)
            .child(SharedString::from(count))
            .child(tr(bardo, Text::TourEscHint));
        let title = div()
            .text_heading()
            .font_semibold()
            .child(tr(bardo, step.title));
        let body = div()
            .text_body()
            .text_color(t.text2)
            .child(tr(bardo, step.body))
            .children((step.more).map(|more| div().mt_2().child(tr(bardo, more))));
        let buttons = self.button_row(Layer::Tour(step), cx);
        self.explained(header, title, body, buttons, cx)
    }

    /// A pointer's card: where it is, what the control is and does, or
    /// why the place cannot be used now and what to do instead.
    fn pointer_card(&self, pointer: PointerView, cx: &mut Context<Self>) -> AnyElement {
        let t = look(cx).tokens;
        let bardo = self.bardo.read(cx);
        let header = h_flex()
            .justify_between()
            .gap_2()
            .text_caption()
            .text_color(t.text2)
            // Where it is; the title bar and the navigation need no name.
            .child(match (pointer.place, pointer.title) {
                (CatalogPlace::EveryScreen, _) | (_, None) => SharedString::default(),
                (place, Some(_)) => SharedString::from(bardo.place_name(place)),
            })
            .child(tr(bardo, Text::TourEscHint));
        // A step that names only a place is titled with the place.
        let title = div()
            .text_heading()
            .font_semibold()
            .child(match pointer.title {
                Some(title) => tr(bardo, title),
                None => SharedString::from(bardo.place_name(pointer.place)),
            });
        let body = match (pointer.blocked, bardo.pointer_step()) {
            (Some(_), _) => {
                kit::said(kit::Tone::Warning, pointer.body, bardo, cx).into_any_element()
            }
            // An answer's step says what to do there, in its own words.
            (None, Some(step)) => div()
                .text_body()
                .text_color(t.text2)
                .child(SharedString::from(step.replace("**", "")))
                .into_any_element(),
            (None, None) => div()
                .text_body()
                .text_color(t.text2)
                .child(tr(bardo, pointer.body))
                .into_any_element(),
        };
        let buttons = self.button_row(Layer::Pointer(pointer), cx);
        self.explained(header, title, body, buttons, cx)
    }

    fn offer_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = look(cx).tokens;
        let bardo = self.bardo.read(cx);
        // Small enough to leave the screen's own button in sight in the
        // smallest window.
        let title = div()
            .text_heading()
            .font_semibold()
            .child(tr(bardo, Text::TourOfferTitle));
        let body = div()
            .text_body()
            .text_color(t.text2)
            .child(tr(bardo, Text::TourOfferBody));
        let buttons = self.button_row(Layer::Offer, cx);
        self.frame(OFFER_WIDTH, cx)
            .occlude()
            .border_color(t.accent_edge)
            .gap_2()
            .child(title)
            .child(body)
            .child(buttons)
            .into_any_element()
    }

    fn shortcuts_card(&self, cx: &mut Context<Self>) -> AnyElement {
        let buttons = self.button_row(Layer::Shortcuts, cx);
        let frame = self.frame(SHORTCUTS_WIDTH, cx);
        let t = look(cx).tokens;
        let mono = gpui_kit::component::ActiveTheme::theme(&**cx)
            .mono_font_family
            .clone();
        let bardo = self.bardo.read(cx);
        let groups = SHORTCUTS.iter().map(|group| {
            let rows = group.shortcuts.iter().map(|shortcut| {
                let keys = shortcut.keys.iter().map(|key| {
                    div()
                        .px(kit::scaled(6.))
                        .rounded(t.radius)
                        .border(t.border_width)
                        .border_b_2()
                        .border_color(t.border_strong)
                        .bg(t.sunken)
                        .text_caption()
                        .font_family(mono.clone())
                        .child(SharedString::new_static(key))
                });
                h_flex()
                    .gap_3()
                    .py(kit::scaled(2.))
                    .items_center()
                    .child(
                        h_flex()
                            .w(kit::scaled(170.))
                            .flex_none()
                            .gap_1()
                            .children(keys),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_body()
                            .child(tr(bardo, shortcut.action)),
                    )
            });
            v_flex()
                .gap_1()
                .child(
                    div()
                        .text_body()
                        .font_semibold()
                        .text_color(t.text2)
                        .child(tr(bardo, group.name)),
                )
                .children(rows)
        });
        let title = kit::title(tr(bardo, Text::ShortcutsTitle));
        frame
            .gap_3()
            .child(title)
            .child(
                self.scrolled(v_flex().gap_3().children(groups))
                    .max_h(kit::scaled(480.)),
            )
            .child(h_flex().flex_none().justify_end().child(buttons))
            .into_any_element()
    }

    /// The help menu: what the screen says of itself, each sentence
    /// over its *More in the guide*; then the tours of what is on screen,
    /// the guide and the rest.
    fn menu_card(&self, row: usize, cx: &mut Context<Self>) -> AnyElement {
        let t = look(cx).tokens;
        let mono = gpui_kit::component::ActiveTheme::theme(&**cx)
            .mono_font_family
            .clone();
        let items = self.menu_items(cx);
        let bardo = self.bardo.read(cx);
        let mut rows: Vec<Option<AnyElement>> = items
            .iter()
            .enumerate()
            .map(|(ix, item)| {
                let item = *item;
                let (label, new) = match item {
                    MenuItem::More(_) => (tr(bardo, Text::GuideMoreInGuide), false),
                    MenuItem::UserGuide => (tr(bardo, Text::GuideUserGuide), false),
                    MenuItem::AskBardo => (tr(bardo, Text::GuideAskBardo), false),
                    MenuItem::Tour(tour) => {
                        (tr(bardo, Text::TourName(tour)), bardo.tour_is_new(tour))
                    }
                    MenuItem::ScreenTour(_) => (
                        tr(bardo, Text::TourThisScreen),
                        self.screen_tour.is_some_and(|tour| tour.new),
                    ),
                    MenuItem::StageTour(_) => (
                        tr(bardo, Text::TourThisStage),
                        self.stage_tour.is_some_and(|tour| tour.new),
                    ),
                    MenuItem::PanelTour(_) => (
                        tr(bardo, Text::TourThisPanel),
                        self.panel_tour.is_some_and(|tour| tour.new),
                    ),
                    MenuItem::Resume => (tr(bardo, Text::GuideResumeTour), false),
                    MenuItem::Shortcuts => (tr(bardo, Text::GuideShortcuts), false),
                    MenuItem::Reset => (tr(bardo, Text::GuideResetTours), false),
                };
                // The row's key, as the shortcuts list draws keys.
                let key = match item {
                    MenuItem::UserGuide => Some("F1"),
                    MenuItem::AskBardo => Some("Ctrl+F1"),
                    MenuItem::ScreenTour(_) if self.stage_tour.is_none() => Some("Shift+F1"),
                    MenuItem::StageTour(_) => Some("Shift+F1"),
                    _ => None,
                };
                let key = key.map(|key| {
                    div()
                        .px(kit::scaled(6.))
                        .rounded(t.radius)
                        .border(t.border_width)
                        .border_b_2()
                        .border_color(t.border_strong)
                        .bg(t.sunken)
                        .text_caption()
                        .text_color(t.text2)
                        .font_family(mono.clone())
                        .child(key)
                });
                let link = matches!(item, MenuItem::More(_));
                Some(
                    h_flex()
                        .id(("guide-menu", ix))
                        .h(t.row)
                        .px_2()
                        .gap_2()
                        .items_center()
                        .justify_between()
                        .rounded(t.radius)
                        .cursor_pointer()
                        .text_body()
                        .when(link, |row| row.text_color(t.accent_text))
                        .when(ix == row, |row| row.bg(t.hover))
                        .hover(|row| row.bg(t.hover))
                        // The label gives way, never the mark or the key, so
                        // nothing runs past the menu's edge (#464).
                        .child(div().flex_1().min_w_0().truncate().child(label.clone()))
                        .child(
                            h_flex()
                                .flex_none()
                                .gap_1()
                                .items_center()
                                .when(new, |side| {
                                    side.child(kit::chip(
                                        kit::Tone::Info,
                                        tr(bardo, Text::TourNew),
                                        cx,
                                    ))
                                })
                                .children(key),
                        )
                        .on_press(
                            As::Button,
                            label,
                            cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.pick(item, cx);
                            }),
                        )
                        .into_any_element(),
                )
            })
            .collect();
        // What the screen says of itself leads, each sentence over its
        // own *More in the guide*.
        let mut said: Vec<AnyElement> = Vec::new();
        for (line_ix, line) in self.lines.iter().enumerate() {
            let more = items
                .iter()
                .position(|item| *item == MenuItem::More(line_ix))
                .and_then(|ix| rows[ix].take());
            // One child for both, so what brings one into view brings the
            // other.
            said.push(
                v_flex()
                    .debug_selector(|| format!("guide-menu-said-{line_ix}"))
                    .flex_none()
                    .gap(kit::scaled(2.))
                    .child(
                        div()
                            .px_2()
                            .pt_1()
                            .text_body()
                            .text_color(t.text)
                            .child(line.text.clone()),
                    )
                    .children(more)
                    .into_any_element(),
            );
        }
        let problem = self
            .problem
            .map(|problem| kit::said(kit::Tone::Danger, problem, bardo, cx));
        kit::overlay(cx)
            .id("guide-menu")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .on_action(cx.listener(|this, _: &kit::NextStop, _, cx| this.on_tab(false, cx)))
            .on_action(cx.listener(|this, _: &kit::PreviousStop, _, cx| this.on_tab(true, cx)))
            .w(kit::scaled(MENU_WIDTH))
            .p_1()
            .gap(kit::scaled(2.))
            // A screen that explains much (a post's figures) scrolls its
            // sentences, so the menu's own rows stay in the window.
            .when(!said.is_empty(), |menu| {
                menu.child(
                    v_flex()
                        .id("guide-menu-said")
                        .debug_selector(|| "guide-menu-said".to_owned())
                        .gap(kit::scaled(2.))
                        .max_h(kit::scaled(SAID_HEIGHT))
                        .scrolls_y()
                        .track_scroll(&self.said_scroll)
                        .children(said),
                )
                .child(div().my_1().h(t.border_width).flex_none().bg(t.border))
            })
            .children(rows.into_iter().flatten())
            .children(problem.map(|problem| div().p_2().child(problem)))
            .into_any_element()
    }

    /// What dims and rings, in the current theme.
    fn ring(cx: &App) -> Ring {
        let look = look(cx);
        let high_contrast = look.theme.family() == ThemeFamily::HighContrast;
        Ring {
            color: look.tokens.focus,
            width: kit::fixed(if high_contrast { 3. } else { 2. }),
            radius: look.tokens.radius,
        }
    }

    fn layer_element(&self, layer: Layer, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        let scrim = look(cx).tokens.scrim;
        match layer {
            Layer::Tour(step) => {
                let bardo = self.bardo.clone();
                let resolve: crate::tour::Resolve = Rc::new(move |drawn, cx| {
                    bardo.read(cx).tour_spot(drawn).unwrap_or(Spot::Center)
                });
                let number = step.number;
                Spotlight::new(resolve, self.tour_card(step, cx), Rc::clone(&self.motion))
                    .width(kit::scaled_px(CARD_WIDTH))
                    .side(step.side)
                    .dim(scrim)
                    .ring(Self::ring(cx))
                    .block()
                    .spare_top(crate::title_bar::height())
                    .on_skip(move |_, cx| {
                        let _ = this.update(cx, |_, cx| cx.emit(GuideEvent::StepOver(number)));
                    })
                    .into_any_element()
            }
            Layer::Pointer(pointer) => {
                let bardo = self.bardo.clone();
                let resolve: crate::tour::Resolve = Rc::new(move |drawn, cx| {
                    bardo.read(cx).pointer_spot(drawn).unwrap_or(Spot::Center)
                });
                let bardo = self.bardo.clone();
                // Not blocking: the first press anywhere closes the card,
                // and a press on the lit control does what it does.
                Spotlight::new(
                    resolve,
                    self.pointer_card(pointer, cx),
                    Rc::clone(&self.motion),
                )
                .width(kit::scaled_px(CARD_WIDTH))
                .side(pointer.side)
                .dim(scrim)
                .ring(Self::ring(cx))
                .spare_top(crate::title_bar::height())
                .on_any_press(move |_, cx| {
                    bardo.update(cx, |bardo, cx| {
                        bardo.close_pointer();
                        cx.notify();
                    });
                })
                .into_any_element()
            }
            Layer::Shortcuts => {
                let center: crate::tour::Resolve = Rc::new(|_, _| Spot::Center);
                Spotlight::new(center, self.shortcuts_card(cx), Rc::default())
                    .dim(scrim)
                    .block()
                    .spare_top(crate::title_bar::height())
                    .on_outside(move |_, cx| {
                        let _ = this.update(cx, |this, cx| {
                            this.shortcuts = false;
                            cx.notify();
                        });
                    })
                    .into_any_element()
            }
            Layer::Menu(row) => {
                // Under the help button it opened from.
                let resolve: crate::tour::Resolve = Rc::new(move |drawn, _| {
                    if drawn(TourAnchor::Help) {
                        Spot::Lit(TourAnchor::Help)
                    } else {
                        Spot::Center
                    }
                });
                Spotlight::new(resolve, self.menu_card(row, cx), Rc::default())
                    .side(Side::Below)
                    .block()
                    .spare_top(crate::title_bar::height())
                    .on_outside(move |_, cx| {
                        let _ = this.update(cx, |this, cx| {
                            this.menu = None;
                            cx.notify();
                        });
                    })
                    .into_any_element()
            }
            // In a corner, clear of what the screen asks for (#869).
            Layer::Offer => div()
                .absolute()
                .inset_0()
                .pt(crate::title_bar::height())
                .child(
                    h_flex()
                        .size_full()
                        .p_4()
                        .items_end()
                        .justify_end()
                        .child(self.offer_card(cx)),
                )
                .into_any_element(),
        }
    }
}

impl Render for Guide {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let layer = self.layer(cx);
        let kind = |layer: Option<Layer>| layer.map(|layer| std::mem::discriminant(&layer));
        let changed = kind(layer) != kind(self.shown)
            || matches!((layer, self.shown), (Some(Layer::Tour(a)), Some(Layer::Tour(b))) if a.tour != b.tour)
            || matches!((layer, self.shown), (Some(Layer::Pointer(a)), Some(Layer::Pointer(b))) if (a.place, a.anchor) != (b.place, b.anchor));
        if changed {
            match layer {
                // A card took over: the keyboard goes to it, and comes back
                // where it was once every card is gone.
                Some(_) => {
                    if self.restore.is_none() {
                        self.restore = window.focused(cx).filter(|focused| *focused != self.focus);
                    }
                    let focus = self.focus.clone();
                    window.on_next_frame(move |window, cx| window.focus(&focus, cx));
                }
                None => {
                    if let Some(restore) = self.restore.take() {
                        let card = self.focus.clone();
                        window.on_next_frame(move |window, cx| {
                            // Unless what closed the card moved the keyboard
                            // on itself (the menu's "User guide" focuses the
                            // guide's search box).
                            if card.is_focused(window) || window.focused(cx).is_none() {
                                window.focus(&restore, cx);
                            }
                        });
                    }
                }
            }
            if !matches!(layer, Some(Layer::Tour(_) | Layer::Pointer(_))) {
                *self.motion.borrow_mut() = Motion::default();
            }
        }
        // Another step's text starts at its first line; two steps of an
        // answer may differ in their words alone.
        let answer = self.bardo.read(cx).pointer_step().map(str::to_owned);
        if layer != self.shown || answer != self.answer {
            self.text_scroll.set_offset(gpui_kit::Point::default());
        }
        self.answer = answer;
        self.shown = layer;
        let root = div().absolute().inset_0();
        match layer {
            None => root.into_any_element(),
            Some(layer) => root
                .child(deferred(self.layer_element(layer, cx)).with_priority(PRIORITY))
                .into_any_element(),
        }
    }
}

#[cfg(test)]
mod tests {
    use bardo_app::Guide;
    use bardo_app::bardo_domain::UiLanguage;

    use super::refs;

    #[test]
    fn every_info_opens_a_section_in_every_language() {
        for language in UiLanguage::ALL {
            let guide = Guide::load(language);
            for at in refs::ALL {
                let page = guide
                    .page(at.page)
                    .unwrap_or_else(|| panic!("no page {} in {language:?}", at.page));
                assert!(
                    page.section(at.section).is_some(),
                    "no section {}#{} in {language:?}",
                    at.page,
                    at.section
                );
            }
        }
    }
}

/// The cards over a window of the smallest size, drawn headless.
#[cfg(test)]
mod card_tests {
    use bardo_app::Tour;
    use bardo_app::bardo_domain::{UiLanguage, UiStyle, UiTheme, UiThemePreference};
    use gpui_kit::{Bounds, Pixels, TestAppContext, VisualTestContext};

    use super::*;
    use crate::appearance::{self, Choices};

    /// The Guide alone, over a window with nothing else in it.
    struct Over(Entity<Guide>);

    impl Render for Over {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().relative().child(self.0.clone())
        }
    }

    fn choices(theme: UiTheme) -> Choices {
        Choices::themed(UiThemePreference::fixed(theme))
    }

    fn open(cx: &mut TestAppContext) -> (Entity<Guide>, Entity<Bardo>, &mut VisualTestContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            appearance::init(UiStyle::Bancada, choices(UiTheme::Paper), cx);
        });
        let bardo = cx.new(|_| crate::headless::bardo());
        let shown = bardo.clone();
        let (over, cx) = cx.add_window_view(|window, cx| {
            let missed = cx.new(|cx| MissedPosts::new(shown.clone(), window, cx));
            Over(cx.new(|cx| Guide::new(shown, missed, cx)))
        });
        cx.simulate_resize(gpui_kit::size(
            kit::fixed(crate::MIN_WIDTH),
            kit::fixed(crate::MIN_HEIGHT),
        ));
        let guide = cx.read(|cx| over.read(cx).0.clone());
        (guide, bardo, cx)
    }

    fn draw(cx: &mut VisualTestContext) {
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
    }

    fn within(inner: Bounds<Pixels>, outer: Bounds<Pixels>) -> bool {
        inner.left() >= outer.left()
            && inner.right() <= outer.right()
            && inner.top() >= outer.top()
            && inner.bottom() <= outer.bottom()
    }

    /// The keyboard's *More in the guide* shows, whatever moves to it: a
    /// menu of long sentences scrolls them.
    #[gpui_kit::test]
    fn the_keyboard_never_leaves_what_the_help_menu_shows(cx: &mut TestAppContext) {
        let (guide, _, cx) = open(cx);
        let lines: Vec<HelpLine> = [
            refs::PERFORMANCE_LINK,
            refs::UPLOADING_POST,
            refs::PERFORMANCE_SYNC,
        ]
        .map(|section| HelpLine {
            text: "A sentence that takes a few lines of the menu. "
                .repeat(5)
                .into(),
            section: Some(section),
        })
        .into();
        cx.update(|window, cx| {
            guide.update(cx, |guide, cx| {
                guide.lines = lines.clone();
                guide.menu = Some(0);
                guide.focus.focus(window, cx);
                cx.notify();
            });
        });
        draw(cx);
        for key in ["down", "tab", "up", "shift-tab"] {
            cx.simulate_keystrokes(key);
            draw(cx);
            draw(cx);
            let row = cx.read(|cx| guide.read(cx).menu).expect("the menu is open");
            let room = cx.debug_bounds("guide-menu-said").expect("the sentences");
            let name: &'static str = [
                "guide-menu-said-0",
                "guide-menu-said-1",
                "guide-menu-said-2",
            ][row];
            let line = cx.debug_bounds(name).expect("the sentence");
            assert!(within(line, room), "{key}: {name} at {line:?}, in {room:?}");
        }
        // Closed at its end, it opens at its start.
        cx.simulate_keystrokes("down down");
        draw(cx);
        cx.update(|_, cx| {
            guide.update(cx, |guide, cx| {
                for _ in 0..2 {
                    let asked = HelpMenu {
                        screen_tour: None,
                        stage_tour: None,
                        panel_tour: None,
                        lines: lines.clone(),
                    };
                    guide.toggle_menu(asked, cx);
                }
            });
        });
        draw(cx);
        draw(cx);
        let room = cx.debug_bounds("guide-menu-said").expect("the sentences");
        let first = cx.debug_bounds("guide-menu-said-0").expect("the sentence");
        assert!(within(first, room), "opened again: {first:?}, in {room:?}");
    }

    /// The card is in the window under the title bar, and its `buttons`
    /// are in the card.
    fn check(buttons: usize, what: &str, cx: &mut VisualTestContext) {
        let window = cx.update(|window, _| window.viewport_size());
        let top = crate::title_bar::height();
        let room = Bounds {
            origin: gpui_kit::point(kit::fixed(0.), top),
            size: gpui_kit::size(window.width, window.height - top),
        };
        let card = cx.debug_bounds("guide-card").unwrap();
        assert!(within(card, room), "{what}: the card at {card:?}");
        // The test's window takes the names as literals.
        let named = [
            "guide-button-0",
            "guide-button-1",
            "guide-button-2",
            "guide-button-3",
        ];
        for (ix, name) in named.into_iter().take(buttons).enumerate() {
            let button = cx.debug_bounds(name).unwrap();
            assert!(
                within(button, card),
                "{what}: button {ix} at {button:?} of {card:?}"
            );
        }
    }

    /// [`check`] for a step, whose text also keeps room to be read.
    fn check_step(step: TourStepView, what: &str, cx: &mut VisualTestContext) {
        let what = format!("{:?} step {}, {what}", step.tour, step.number);
        check(Guide::buttons(Layer::Tour(step)).0.len(), &what, cx);
        let card = cx.debug_bounds("guide-card").unwrap();
        let text = cx.debug_bounds("guide-card-text").unwrap();
        assert!(within(text, card), "{what}: the text at {text:?}");
        assert!(text.size.height > kit::scaled_px(16.), "{what}: {text:?}");
    }

    /// Issue #840: in the smallest window every step of every tour shows
    /// its buttons, in both languages and in every interface style.
    #[gpui_kit::test]
    fn every_steps_buttons_stay_in_the_smallest_window(cx: &mut TestAppContext) {
        let (guide, bardo, cx) = open(cx);
        let mut scrolled = 0;
        for style in UiStyle::ALL {
            for language in UiLanguage::ALL {
                cx.update(|_, cx| appearance::restyle(*style, cx));
                bardo.update(cx, |bardo, _| bardo.set_ui_language(language).unwrap());
                for tour in Tour::ALL {
                    let missed = tour.over_missed_posts();
                    bardo.update(cx, |bardo, _| {
                        bardo
                            .start_tour(tour.id, Destination::Overview, missed)
                            .unwrap();
                    });
                    while let Some(step) = bardo.read_with(cx, |bardo, _| bardo.tour_step(missed)) {
                        draw(cx);
                        check_step(step, &format!("{style:?}, {language:?}"), cx);
                        let more = guide.read_with(cx, |guide, _| guide.text_scroll.max_offset().y);
                        scrolled += usize::from(more > kit::fixed(0.));
                        // The bar says so where there is a line to scroll to.
                        assert_eq!(
                            cx.debug_bounds("scroll-mark").is_some(),
                            more > kit::fixed(kit::MARKED_FROM),
                            "{:?} step {}: {more:?}",
                            step.tour,
                            step.number
                        );
                        bardo.update(cx, |bardo, _| bardo.tour_next());
                    }
                }
            }
        }
        assert!(scrolled > 0, "no step was long enough to try the scroll");
    }

    /// The other cards of the same frame keep to the window too, in every
    /// style and theme.
    #[gpui_kit::test]
    fn the_offer_and_the_shortcuts_stay_in_the_smallest_window(cx: &mut TestAppContext) {
        let (guide, bardo, cx) = open(cx);
        bardo.update(cx, |bardo, _| {
            bardo.set_ui_language(UiLanguage::PtBr).unwrap();
            // Its bar holds the offer back.
            bardo.take_settings_offer();
            assert!(bardo.tour_offer());
        });
        for shortcuts in [false, true] {
            guide.update(cx, |guide, _| guide.shortcuts = shortcuts);
            for style in UiStyle::ALL {
                for theme in UiTheme::ALL {
                    cx.update(|_, cx| {
                        appearance::restyle(*style, cx);
                        appearance::show(theme, cx);
                    });
                    draw(cx);
                    let buttons = if shortcuts { 1 } else { 3 };
                    let what = format!("shortcuts {shortcuts}, {style:?}, {theme:?}");
                    check(buttons, &what, cx);
                }
            }
        }
    }

    /// The arrows read a long step to its end, and the next step starts at
    /// its first line.
    #[gpui_kit::test]
    fn the_arrows_scroll_a_long_step(cx: &mut TestAppContext) {
        let (guide, bardo, cx) = open(cx);
        bardo.update(cx, |bardo, cx| {
            bardo
                .start_tour(TourId::Welcome, Destination::Overview, false)
                .unwrap();
            cx.notify();
        });
        let scroll = guide.read_with(cx, |guide, _| guide.text_scroll.clone());
        draw(cx);
        assert_eq!(scroll.max_offset().y, kit::fixed(0.), "it fits whole");
        // Lower than any window of Bardo's, so a step of any length scrolls.
        cx.simulate_resize(gpui_kit::size(kit::fixed(640.), kit::fixed(260.)));
        draw(cx);
        // The card takes the keyboard on the next frame, which a headless
        // window never asks for.
        let focus = guide.read_with(cx, |guide, _| guide.focus.clone());
        cx.update(|window, cx| window.focus(&focus, cx));
        draw(cx);
        let end = -scroll.max_offset().y;
        assert!(end < kit::fixed(0.));
        for _ in 0..40 {
            cx.simulate_keystrokes("down");
        }
        assert_eq!(scroll.offset().y, end);
        cx.simulate_keystrokes("up");
        assert!(scroll.offset().y > end);
        bardo.update(cx, |bardo, cx| {
            bardo.tour_next();
            cx.notify();
        });
        draw(cx);
        assert_eq!(scroll.offset().y, kit::fixed(0.));
    }

    /// The shortcuts are longer than their card: ↓ reads them to the last
    /// row, and the card opens again at the first.
    #[gpui_kit::test]
    fn the_arrows_scroll_the_shortcuts(cx: &mut TestAppContext) {
        let (guide, _, cx) = open(cx);
        let show = |on: bool, cx: &mut VisualTestContext| {
            guide.update(cx, |guide, cx| {
                guide.shortcuts = on;
                cx.notify();
            });
            draw(cx);
        };
        show(true, cx);
        let (focus, scroll) = guide.read_with(cx, |guide, _| {
            (guide.focus.clone(), guide.text_scroll.clone())
        });
        cx.update(|window, cx| window.focus(&focus, cx));
        draw(cx);
        let end = -scroll.max_offset().y;
        assert!(end < kit::fixed(0.));
        for _ in 0..40 {
            cx.simulate_keystrokes("down");
        }
        assert_eq!(scroll.offset().y, end);
        show(false, cx);
        show(true, cx);
        assert_eq!(scroll.offset().y, kit::fixed(0.));
    }
}
