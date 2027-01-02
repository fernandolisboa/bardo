//! Settings screen: places in a list (`settings_places.rs`), one of them
//! open. The Keys and plans place has a row for each provider's key and
//! each plan (`settings_keys.rs`); Who does the work picks who writes,
//! checks, researches, draws and ranks; the Networks place keeps the OAuth
//! app credentials Bardo signs in to networks with; Publishing turns the
//! background agent on and off; Appearance picks the interface style, the
//! theme and what goes with them; Language and help, the interface
//! language, Ask Bardo's model and the tours; Metrics, when a start syncs
//! public post numbers; Backup backs up and restores (`crate::backup`);
//! About shows the version and exports diagnostics. Each key and each app
//! opens a setup screen in its place (issue #129): the guide's steps for
//! getting it, with links to the provider's pages, then the fields
//! themselves. Rules, storage and the test call live in `bardo_app`; this
//! file maps clicks to use cases and results to text.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;

use crate::kit::Button;
use bardo_app::bardo_domain::{
    Accent, AntigravityFailureKind, AppCredentialsFieldError, BYTEPLUS_DEFAULT_REGION,
    BytePlusField, BytePlusFieldError, ChatPlacement, ClaudeRoute, DecisionEngineId, Density,
    HelpModel, IndexKind, InterfaceSize, KeyCheck, KeyCheckOutcome, LicenceCode,
    MetricsSyncOnStart, ModeChoice, NarrationModel, Network, PlanLimitStatus, Provider,
    ResearchDepth, ResearchProvider, ReviewModel, ScenesView, SidebarMode, StartScreen,
    TextProvider, ThemeFamily, ThemeMode, TranscriptionProvider, UiLanguage, UiStyle, UiTheme,
    VideoAnalysisProvider,
};
use bardo_app::{
    AgentStatus, AiChoiceError, AppCredentialsStatus, Bardo, ClaudeCodePick, ClaudePlanOutcome,
    Control, Destination, DisplayInfo, GooglePlanOutcome, GpuInfo, GuideLink, GuidePlace, GuideRef,
    KeyState, PlanError, PlanState, PlanStatus, ProviderKeyStatus, SettingsTab, SetupTarget,
    TestJob, Text, TourAnchor,
};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::searchable_list::{SearchableListItem, SearchableVec};
use gpui_kit::component::select::{SelectEvent, SelectState};
use gpui_kit::component::text::{TextView, TextViewStyle};
use gpui_kit::component::{
    Disableable as _, Icon, IconName, IndexPath, StyledExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, ClipboardItem, ElementId, Entity, Hsla, PathPromptOptions,
    ScrollHandle, SharedString, Subscription, Task, Window, div, rems, rgb,
};

use crate::appearance::{self, look};
use crate::appearance_choices;
use crate::icons::Lucide;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::leaving::{self, Then};
use crate::parts::{FieldHint, Form, FormField, FormGroup, PageRoom, ScreenParts};
use crate::shell::tr;
use crate::{guide, layout};

#[path = "settings_checks.rs"]
mod checks;
#[path = "settings_custom_scenes.rs"]
mod custom_scenes;
#[path = "settings_keys.rs"]
pub(crate) mod keys;
#[path = "settings_licences.rs"]
mod licences;
#[path = "settings_motion_guides.rs"]
mod motion_guides;
#[path = "settings_places.rs"]
mod places;
#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;
#[path = "settings_three_d.rs"]
mod three_d;

pub(crate) use places::icon as place_icon;

/// One choice of when a start syncs metrics.
#[derive(Clone)]
struct SyncChoice {
    value: MetricsSyncOnStart,
    title: SharedString,
}

impl SearchableListItem for SyncChoice {
    type Value = MetricsSyncOnStart;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn render(&self, _: &mut Window, _: &mut App) -> impl IntoElement {
        kit::option_name(self.title())
    }

    fn value(&self) -> &MetricsSyncOnStart {
        &self.value
    }
}

/// Between two theme cards, in px at 100%.
const THEME_GAP: f32 = 12.;
/// The widest a theme card gets where three share a row.
const THEME_AT_MOST: f32 = 200.;

type SyncSelect = Entity<SelectState<SearchableVec<SyncChoice>>>;

/// One decision engine Settings offers.
#[derive(Clone)]
struct EngineChoice {
    value: DecisionEngineId,
    title: SharedString,
}

impl SearchableListItem for EngineChoice {
    type Value = DecisionEngineId;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn render(&self, _: &mut Window, _: &mut App) -> impl IntoElement {
        kit::option_name(self.title())
    }

    fn value(&self) -> &DecisionEngineId {
        &self.value
    }
}

type EngineSelect = Entity<SelectState<SearchableVec<EngineChoice>>>;

fn engine_choices(bardo: &Bardo) -> SearchableVec<EngineChoice> {
    SearchableVec::new(
        bardo
            .decision_engines()
            .into_iter()
            .map(|value| EngineChoice {
                value,
                title: tr(bardo, Text::DecisionEngineName(value)),
            })
            .collect::<Vec<_>>(),
    )
}

fn sync_choices(bardo: &Bardo) -> SearchableVec<SyncChoice> {
    SearchableVec::new(
        MetricsSyncOnStart::ALL
            .map(|value| SyncChoice {
                value,
                title: tr(bardo, Text::MetricsSyncOption(value)),
            })
            .to_vec(),
    )
}

/// What the screen holds for one provider besides what `Bardo` knows.
struct KeyRow {
    input: Entity<InputState>,
    /// Why the last save, removal or test did not happen.
    error: Option<Text>,
    /// The key test in flight; dropping it cancels the wait for its result.
    testing: Option<Task<()>>,
}

/// What the screen holds for one plan's field (ADR-0028).
#[derive(Default)]
struct PlanRow {
    /// The sign-in or credit check under way; dropping it stops waiting.
    work: Option<Task<()>>,
    /// The work under way is a credit check, not a sign-in.
    checking: bool,
    /// What the last sign-in or check said.
    notice: Option<(Tone, SharedString)>,
}

/// Field errors each credentials input shows, and clears once edited.
const CLIENT_ID_ERRORS: &[AppCredentialsFieldError] = &[
    AppCredentialsFieldError::ClientIdRequired,
    AppCredentialsFieldError::ClientIdInvalid,
];
const CLIENT_SECRET_ERRORS: &[AppCredentialsFieldError] = &[
    AppCredentialsFieldError::ClientSecretRequired,
    AppCredentialsFieldError::ClientSecretInvalid,
];

/// A test job was queued: the shell shows it in the Jobs panel.
pub struct TestJobStarted;

impl gpui_kit::EventEmitter<TestJobStarted> for SettingsScreen {}

/// How the last diagnostics export ended.
enum DiagnosticsNotice {
    Saved(std::path::PathBuf),
    Failed,
    DialogFailed,
}

/// How this build's window draws, for the diagnostics.
const RENDERER: &str = if cfg!(windows) {
    "DirectX 11"
} else if cfg!(target_os = "macos") {
    "Metal"
} else {
    "wgpu"
};

/// What the window knows that `Bardo` does not: the graphics adapter and
/// the theme on screen.
fn display_info(window: &Window, cx: &App) -> DisplayInfo {
    DisplayInfo {
        gpu: window.gpu_specs().map(|gpu| GpuInfo {
            adapter: gpu.device_name,
            vendor: gpu.driver_name,
            driver: gpu.driver_info,
            software: gpu.is_software_emulated,
        }),
        renderer: RENDERER.into(),
        theme: look(cx).theme,
    }
}

/// The BytePlus field's five fields, saved together as its one key
/// (ADR-0025), and the errors each shows until edited.
struct BytePlusFields {
    inputs: Vec<(BytePlusField, Entity<InputState>)>,
    errors: Vec<BytePlusFieldError>,
}

impl BytePlusFields {
    fn input(&self, field: BytePlusField) -> &Entity<InputState> {
        &self
            .inputs
            .iter()
            .find(|(of, _)| *of == field)
            .expect("every field has an input")
            .1
    }
}

/// What the screen holds for one network's app credentials.
struct CredentialsRow {
    client_id: Entity<InputState>,
    client_secret: Entity<InputState>,
    field_errors: Vec<AppCredentialsFieldError>,
    /// Why the last save or removal did not happen.
    error: Option<Text>,
}

pub struct SettingsScreen {
    bardo: Entity<Bardo>,
    tab: SettingsTab,
    /// The list of places and its search.
    places: places::Places,
    /// The rows of keys and plans, and the one open.
    key_rows: keys::Rows,
    /// The setup screen open over its tab's form.
    setup: Option<SetupTarget>,
    /// The setup screen's block was copied.
    copied: bool,
    rows: HashMap<Provider, KeyRow>,
    plan_rows: HashMap<Provider, PlanRow>,
    /// The Claude plan's check under way; dropping it stops waiting.
    claude_check: Option<Task<()>>,
    /// What the Claude plan's field says of the last choice of a file
    /// that failed (the dialog, or keeping the choice).
    claude_said: Option<Text>,
    /// The Google AI plan's check under way (#577); dropping it stops
    /// waiting.
    google_check: Option<Task<()>>,
    /// What the Google AI plan's field says of the last choice of a file,
    /// or of the tick, that failed.
    google_said: Option<Text>,
    /// Why the Claude route was not changed, until it is picked again.
    route_said: Option<Text>,
    /// Why who does the AI work was not changed (#570), until it is
    /// picked again.
    choice_said: Option<AiChoiceError>,
    /// Why the last choice of who does the AI checks was refused.
    checker_said: Option<AiChoiceError>,
    /// Why *Scene writing* could not be changed (#742).
    scene_writing_said: Option<AiChoiceError>,
    /// Why another browser could not be picked (#742).
    browser_said: Option<Text>,
    /// Why another Blender could not be picked (#734).
    blender_said: Option<Text>,
    /// *Copy the report* was used since the last test (#734).
    blender_report_copied: bool,
    /// Why who researches was not changed (#570).
    research_said: Option<AiChoiceError>,
    /// Why who transcribes was not changed (#574).
    transcription_said: Option<AiChoiceError>,
    /// Why the narration model was not changed (#732).
    narration_said: Option<AiChoiceError>,
    /// Why who analyses reference videos' files was not changed (#588).
    video_analysis_said: Option<AiChoiceError>,
    /// Why the last picture model picked was refused (#573).
    picture_said: Option<AiChoiceError>,
    per_video_said: Option<AiChoiceError>,
    /// Why the Claude route's switches were not kept.
    switches_said: Option<Text>,
    /// What a refused change of the OpenAI route or its switches said
    /// (#572).
    openai_route_said: Option<Text>,
    openai_switches_said: Option<Text>,
    /// What the Google route's last change said when it did not happen.
    google_route_said: Option<Text>,
    google_switches_said: Option<Text>,
    byteplus: BytePlusFields,
    credentials: HashMap<Network, CredentialsRow>,
    /// When a start syncs metrics.
    metrics_sync: SyncSelect,
    /// Why the last metrics setting was not saved.
    metrics_error: Option<Text>,
    /// Why the default research depth was not saved (#436).
    depth_error: Option<Text>,
    /// Why the last motion guide setting was not saved (#624).
    guides_error: Option<(bardo_app::bardo_domain::GuideRendererId, Text)>,
    /// Why the default motion guide renderer was not saved (#624).
    guide_default_error: Option<Text>,
    /// Why *Allow ShareAlike licences* could not be saved (#439).
    share_alike_error: Option<Text>,
    /// Why an index leads switch was not saved (#672).
    index_lead_error: Option<Text>,
    /// Why the media review model was not saved (#441).
    review_model_error: Option<Text>,
    /// Why the model that checks the pictures was not kept.
    picture_check_error: Option<Text>,
    /// Settings › Checks' numbers (#878).
    checks: checks::CheckFields,
    /// The licences whose terms are open in the table.
    licences_open: HashSet<LicenceCode>,
    /// Which engine ranks themes and scores cut points.
    decision_engine: EngineSelect,
    /// Why the last decision engine choice was not saved.
    engine_error: Option<Text>,
    /// The analysis limit in minutes, saved on Enter or on leaving it.
    analysis_limit: Entity<InputState>,
    limit_error: Option<Text>,
    /// Why the last theme or language change was not saved.
    appearance_error: Option<Text>,
    /// Why the background agent did not turn on or off.
    agent_error: Option<Text>,
    /// The agent's task changing with the system; dropping it stops waiting
    /// for the result.
    agent_work: Option<Task<()>>,
    /// The save dialog or the diagnostics export in flight.
    diagnostics: Option<Task<()>>,
    diagnostics_notice: Option<DiagnosticsNotice>,
    /// The last test job asked for could not be queued.
    test_job_failed: bool,
    /// What the labels and pickers were last set from; other changes to
    /// Bardo leave them, and an open picker, alone.
    labeled: Option<UiLanguage>,
    /// The tab's scroll, so the tour brings its parts into view.
    scroll: ScrollHandle,
    /// The Backup tab, which polls the job queue on its own.
    backup: Entity<crate::backup::BackupPanel>,
    /// The Storage tab: the base folder.
    storage: Entity<crate::storage::StoragePanel>,
    /// The Media banks tab: switches, keys and *Test search* (#440).
    media_banks: Entity<crate::media_banks::MediaBanksPanel>,
    /// The This project tab: the open project's own keys and budgets.
    project_keys: Entity<crate::project_keys::ProjectKeysPanel>,
    /// Inside the Backup tab; the import offer opens it.
    settings_file: Entity<crate::settings_transfer::SettingsFilePanel>,
    /// Settings › About's Updates section.
    updates: Entity<crate::updates::UpdatePanel>,
    privacy: Entity<crate::privacy::PrivacyPanel>,
    _subscriptions: Vec<Subscription>,
}

impl SettingsScreen {
    pub fn new(bardo: Entity<Bardo>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut subscriptions = vec![cx.observe_in(&bardo, window, |this, bardo, window, cx| {
            this.checks.follow(&bardo, window, cx);
            this.relabel(window, cx)
        })];
        let rows = Provider::with_keys()
            .map(|provider| {
                // Masked: a key never shows on screen, even while typed.
                let input = cx.new(|cx| InputState::new(window, cx).masked(true));
                subscriptions.push(cx.subscribe(&input, move |this, _, event, cx| {
                    if matches!(event, InputEvent::Change) {
                        this.row_mut(provider).error = None;
                        cx.notify();
                    }
                }));
                let row = KeyRow {
                    input,
                    error: None,
                    testing: None,
                };
                (provider, row)
            })
            .collect();
        let inputs = BytePlusField::ALL
            .into_iter()
            .map(|field| {
                let input = cx.new(|cx| {
                    // The secrets never show on screen, even while typed.
                    let mut input = InputState::new(window, cx).masked(field.is_secret());
                    if field == BytePlusField::Region {
                        input.set_value(BYTEPLUS_DEFAULT_REGION, window, cx);
                    }
                    input
                });
                subscriptions.push(cx.subscribe(&input, move |this, _, event, cx| {
                    if matches!(event, InputEvent::Change) {
                        this.byteplus.errors.retain(|error| error.field() != field);
                        this.row_mut(Provider::BytePlus).error = None;
                        cx.notify();
                    }
                }));
                (field, input)
            })
            .collect();
        let byteplus = BytePlusFields {
            inputs,
            errors: Vec::new(),
        };
        let credentials = Network::sign_in_networks()
            .map(|network| {
                let client_id = cx.new(|cx| InputState::new(window, cx));
                // Masked like an API key: the secret never shows on screen.
                let client_secret = cx.new(|cx| InputState::new(window, cx).masked(true));
                for (input, fields) in [
                    (&client_id, CLIENT_ID_ERRORS),
                    (&client_secret, CLIENT_SECRET_ERRORS),
                ] {
                    subscriptions.push(cx.subscribe(input, move |this, _, event, cx| {
                        if matches!(event, InputEvent::Change) {
                            let row = this.credentials_mut(network);
                            row.field_errors.retain(|error| !fields.contains(error));
                            row.error = None;
                            cx.notify();
                        }
                    }));
                }
                let row = CredentialsRow {
                    client_id,
                    client_secret,
                    field_errors: Vec::new(),
                    error: None,
                };
                (network, row)
            })
            .collect();
        let metrics_sync = {
            let bardo = bardo.read(cx);
            let choices = sync_choices(bardo);
            let at = MetricsSyncOnStart::ALL
                .iter()
                .position(|setting| *setting == bardo.metrics_sync_setting())
                .unwrap_or(0);
            cx.new(|cx| SelectState::new(choices, Some(IndexPath::new(at)), window, cx))
        };
        subscriptions.push(cx.subscribe_in(
            &metrics_sync,
            window,
            |this, _, event: &SelectEvent<SearchableVec<SyncChoice>>, _, cx| {
                if let SelectEvent::Confirm(Some(setting)) = event {
                    this.set_metrics_sync(*setting, cx);
                }
            },
        ));
        let analysis_limit = {
            let minutes = bardo.read(cx).analysis_limit().minutes().to_string();
            cx.new(|cx| InputState::new(window, cx).default_value(minutes))
        };
        subscriptions.push(cx.subscribe_in(
            &analysis_limit,
            window,
            |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    this.set_analysis_limit(window, cx);
                }
            },
        ));
        let decision_engine = {
            let bardo = bardo.read(cx);
            let choices = engine_choices(bardo);
            let at = bardo
                .decision_engines()
                .iter()
                .position(|engine| *engine == bardo.decision_engine())
                .unwrap_or(0);
            cx.new(|cx| SelectState::new(choices, Some(IndexPath::new(at)), window, cx))
        };
        subscriptions.push(cx.subscribe_in(
            &decision_engine,
            window,
            |this, _, event: &SelectEvent<SearchableVec<EngineChoice>>, _, cx| {
                if let SelectEvent::Confirm(Some(engine)) = event {
                    this.set_decision_engine(*engine, cx);
                }
            },
        ));
        let checks = checks::CheckFields::new(&bardo, &mut subscriptions, window, cx);
        let scroll = ScrollHandle::new();
        let settings_file = {
            let (bardo, scroll) = (bardo.clone(), scroll.clone());
            cx.new(|cx| crate::settings_transfer::SettingsFilePanel::new(bardo, scroll, window, cx))
        };
        let backup = {
            let (bardo, scroll, settings_file) =
                (bardo.clone(), scroll.clone(), settings_file.clone());
            cx.new(|cx| crate::backup::BackupPanel::new(bardo, scroll, settings_file, cx))
        };
        let updates = {
            let (bardo, scroll) = (bardo.clone(), scroll.clone());
            cx.new(|cx| crate::updates::UpdatePanel::new(bardo, scroll, cx))
        };
        let privacy = {
            let (bardo, scroll) = (bardo.clone(), scroll.clone());
            cx.new(|cx| crate::privacy::PrivacyPanel::new(bardo, scroll, cx))
        };
        let storage = {
            let (bardo, scroll) = (bardo.clone(), scroll.clone());
            cx.new(|cx| crate::storage::StoragePanel::new(bardo, scroll, cx))
        };
        let media_banks = {
            let (bardo, scroll) = (bardo.clone(), scroll.clone());
            cx.new(|cx| crate::media_banks::MediaBanksPanel::new(bardo, scroll, window, cx))
        };
        let project_keys = {
            let (bardo, scroll) = (bardo.clone(), scroll.clone());
            cx.new(|cx| crate::project_keys::ProjectKeysPanel::new(bardo, scroll, window, cx))
        };
        // Blender or a driver may have been installed from another window.
        subscriptions.push(cx.observe_window_activation(window, |this, window, cx| {
            let open = this.tab == SettingsTab::ThreeD && window.is_window_active();
            if open && !this.bardo.read(cx).blender_room().is_testing() {
                this.look_for_blender(cx);
            }
        }));
        let places = places::Places::new(&mut subscriptions, window, cx);
        let key_rows = keys::Rows::new(cx);
        let mut screen = Self {
            bardo,
            tab: SettingsTab::Keys,
            places,
            key_rows,
            setup: None,
            copied: false,
            rows,
            plan_rows: HashMap::new(),
            claude_check: None,
            claude_said: None,
            google_check: None,
            google_said: None,
            route_said: None,
            choice_said: None,
            checker_said: None,
            scene_writing_said: None,
            browser_said: None,
            blender_said: None,
            blender_report_copied: false,
            research_said: None,
            transcription_said: None,
            narration_said: None,
            video_analysis_said: None,
            picture_said: None,
            per_video_said: None,
            switches_said: None,
            openai_route_said: None,
            openai_switches_said: None,
            google_route_said: None,
            google_switches_said: None,
            byteplus,
            credentials,
            metrics_sync,
            metrics_error: None,
            depth_error: None,
            guides_error: None,
            guide_default_error: None,
            share_alike_error: None,
            index_lead_error: None,
            review_model_error: None,
            picture_check_error: None,
            checks,
            licences_open: HashSet::new(),
            decision_engine,
            engine_error: None,
            analysis_limit,
            limit_error: None,
            appearance_error: None,
            agent_error: None,
            agent_work: None,
            diagnostics: None,
            diagnostics_notice: None,
            test_job_failed: false,
            labeled: None,
            scroll,
            backup,
            settings_file,
            updates,
            privacy,
            storage,
            media_banks,
            project_keys,
            _subscriptions: subscriptions,
        };
        screen.relabel(window, cx);
        screen.check_plans_at_start(cx);
        screen
    }

    /// Bardo's own reads of the plans that ask for one when it starts (the
    /// ChatGPT plan): what the account reaches, none of the plan used. Off
    /// the UI thread; the card shows what each found.
    fn check_plans_at_start(&mut self, cx: &mut Context<Self>) {
        for check in self.bardo.read(cx).plan_checks_at_start() {
            let provider = check.provider();
            let bardo = self.bardo.clone();
            let task = cx.spawn(async move |this, cx| {
                let result = cx
                    .background_executor()
                    .spawn(async move { check.run() })
                    .await;
                let outcome = bardo.update(cx, |bardo, cx| {
                    let outcome = bardo.record_plan_check(result);
                    cx.notify();
                    outcome
                });
                let _ = this.update(cx, |this, cx| {
                    this.plan_row(provider).work = None;
                    if let Err(error) = outcome {
                        this.plan_failed(provider, &error, cx);
                    }
                    cx.notify();
                });
            });
            self.plan_row(provider).work = Some(task);
        }
    }

    fn row_mut(&mut self, provider: Provider) -> &mut KeyRow {
        self.rows.get_mut(&provider).expect("a row per provider")
    }

    fn credentials_mut(&mut self, network: Network) -> &mut CredentialsRow {
        self.credentials
            .get_mut(&network)
            .expect("a row per sign-in network")
    }

    #[cfg(test)]
    pub(crate) fn project_keys_for_tests(&self) -> Entity<crate::project_keys::ProjectKeysPanel> {
        self.project_keys.clone()
    }

    /// The tab on screen.
    pub fn tab(&self) -> SettingsTab {
        self.tab
    }

    /// Goes to the privacy policy, on *About* ([`crate::privacy::PrivacyPanel::seek`]).
    pub fn seek_privacy(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.privacy.update(cx, |panel, cx| panel.seek(window, cx));
    }

    /// The tab's form, with no setup screen over them.
    pub fn show_tab(&mut self, tab: SettingsTab, cx: &mut Context<Self>) {
        if tab == SettingsTab::Keys && self.tab != tab {
            // Claude Code or the Antigravity command line may have been
            // installed since: look again.
            self.bardo.update(cx, |bardo, _| {
                bardo.find_claude_code();
                bardo.find_antigravity();
            });
        }
        if tab == SettingsTab::ThreeD {
            // Blender or a driver may have been installed since.
            self.blender_report_copied = false;
            self.look_for_blender(cx);
        }
        if self.tab != tab || self.setup.is_some() {
            self.to_top();
        }
        self.tab = tab;
        self.setup = None;
        self.copied = false;
        self.key_rows.close();
        self.project_keys.update(cx, |keys, cx| keys.close_row(cx));
        self.open_over_list();
        cx.notify();
    }

    /// Another project opened: its keys and budgets, with nothing typed for
    /// the one before.
    pub fn project_switched(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.project_keys
            .update(cx, |keys, cx| keys.follow_project(window, cx));
    }

    /// Opens the Backup tab on importing a settings file: `file`'s
    /// password, or the file dialog.
    pub fn import_settings(
        &mut self,
        file: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_tab(SettingsTab::Backup, cx);
        self.settings_file.update(cx, |panel, cx| match file {
            Some(file) => panel.inspect(file, window, cx),
            None => panel.pick_file(window, cx),
        });
    }

    /// Opens the setup screen for a key or a network's app, at its top.
    pub fn open_setup(&mut self, target: SetupTarget, cx: &mut Context<Self>) {
        self.tab = target.tab();
        self.setup = Some(target);
        self.copied = false;
        self.open_over_list();
        self.to_top();
        cx.notify();
    }

    /// Back from a setup screen to its tab's form.
    fn close_setup(&mut self, cx: &mut Context<Self>) {
        self.setup = None;
        self.copied = false;
        self.to_top();
        cx.notify();
    }

    /// Copies the setup screen's block, to paste into the network's form.
    fn copy_block(&mut self, text: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.copied = true;
        cx.notify();
    }

    /// Follows a link in a setup screen's steps: the web opens in the
    /// browser, a Settings tab opens here. A guide test keeps other links
    /// out of the steps.
    fn follow_setup_link(&mut self, url: &str, page: &str, cx: &mut Context<Self>) {
        match GuideLink::parse(url, page) {
            Some(GuideLink::External(url)) => cx.open_url(&url),
            Some(GuideLink::Go(GuidePlace::Settings(tab))) => self.show_tab(tab, cx),
            _ => tracing::warn!(url, page, "a setup link leads nowhere"),
        }
    }

    /// Placeholders follow the interface language.
    fn relabel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        let now = bardo.ui_language();
        if self.labeled == Some(now) {
            return;
        }
        self.labeled = Some(now);
        for provider in Provider::with_keys() {
            let placeholder = tr(self.bardo.read(cx), Text::ProviderKeyPlaceholder(provider));
            self.rows[&provider].input.update(cx, |input, cx| {
                input.set_placeholder(placeholder, window, cx)
            });
        }
        for network in Network::sign_in_networks() {
            let bardo = self.bardo.read(cx);
            let id = tr(bardo, Text::ClientIdPlaceholder(network));
            let secret = tr(bardo, Text::ClientSecretPlaceholder(network));
            let row = &self.credentials[&network];
            row.client_id
                .update(cx, |input, cx| input.set_placeholder(id, window, cx));
            row.client_secret
                .update(cx, |input, cx| input.set_placeholder(secret, window, cx));
        }
        self.relabel_search(window, cx);
        self.checks.relabel(&self.bardo, window, cx);
        let bardo = self.bardo.read(cx);
        let (choices, setting) = (sync_choices(bardo), bardo.metrics_sync_setting());
        self.metrics_sync.update(cx, |select, cx| {
            select.set_items(choices, window, cx);
            select.set_selected_value(&setting, window, cx);
        });
        let bardo = self.bardo.read(cx);
        let (choices, engine) = (engine_choices(bardo), bardo.decision_engine());
        self.decision_engine.update(cx, |select, cx| {
            select.set_items(choices, window, cx);
            select.set_selected_value(&engine, window, cx);
        });
        cx.notify();
    }

    /// Notes what a change to an Appearance choice came to: nothing to
    /// say when it was saved, why when it was not.
    fn changed(&mut self, saved: Result<(), Text>, cx: &mut Context<Self>) {
        self.appearance_error = saved.err();
        cx.notify();
    }

    /// Saves which of the two themes shows and shows it.
    fn set_mode(&mut self, mode: ModeChoice, window: &mut Window, cx: &mut Context<Self>) {
        let saved = appearance_choices::set_mode(&self.bardo, mode, window, cx);
        self.changed(saved, cx);
    }

    /// Saves `theme` as the theme of its own mode; it shows at once when
    /// that mode is the one showing.
    fn set_theme(&mut self, theme: UiTheme, window: &mut Window, cx: &mut Context<Self>) {
        let saved = appearance_choices::set_theme_of_mode(&self.bardo, theme, window, cx);
        self.changed(saved, cx);
    }

    /// Saves the interface style and arranges every screen in it at once.
    fn set_style(&mut self, chosen: UiStyle, cx: &mut Context<Self>) {
        let saved = appearance_choices::set_style(&self.bardo, chosen, cx);
        self.changed(saved, cx);
    }

    fn set_accent(&mut self, accent: Accent, window: &mut Window, cx: &mut Context<Self>) {
        let saved = appearance_choices::set_accent(&self.bardo, accent, window, cx);
        self.changed(saved, cx);
    }

    fn set_density(&mut self, density: Density, window: &mut Window, cx: &mut Context<Self>) {
        let saved = appearance_choices::set_density(&self.bardo, density, window, cx);
        self.changed(saved, cx);
    }

    fn set_size(&mut self, size: InterfaceSize, window: &mut Window, cx: &mut Context<Self>) {
        let saved = appearance_choices::set_size(&self.bardo, size, window, cx);
        self.changed(saved, cx);
    }

    /// Saves how the sidebar shows; the shell fits it on its next frame.
    fn set_sidebar(&mut self, sidebar: SidebarMode, cx: &mut Context<Self>) {
        let result = self.bardo.update(cx, |bardo, cx| {
            let result = bardo.set_ui_sidebar(sidebar);
            cx.notify();
            result
        });
        self.changed(result.map_err(|_| Text::SidebarNotSaved), cx);
    }

    /// Saves what Bardo opens on, from its next start.
    fn set_start_screen(&mut self, start: StartScreen, cx: &mut Context<Self>) {
        let result = self.bardo.update(cx, |bardo, cx| {
            let result = bardo.set_start_screen(start);
            cx.notify();
            result
        });
        self.changed(result.map_err(|_| Text::StartScreenNotSaved), cx);
    }

    /// Saves how a video's scenes are shown; the Scenes and Clips stages
    /// show them that way at once.
    fn set_scenes_view(&mut self, chosen: ScenesView, cx: &mut Context<Self>) {
        let result = self.bardo.update(cx, |bardo, cx| {
            let result = bardo.set_scenes_view(chosen);
            cx.notify();
            result
        });
        match result {
            Ok(()) => {
                self.appearance_error = None;
                let bardo = self.bardo.read(cx);
                let (style, scenes) = (bardo.ui_style(), bardo.scenes_form());
                layout::show(style, scenes, cx);
            }
            Err(_) => self.appearance_error = Some(Text::ScenesViewNotSaved),
        }
        cx.notify();
    }

    /// Saves where the scene chat opens; an open chat moves there at once.
    fn set_chat_placement(&mut self, chosen: ChatPlacement, cx: &mut Context<Self>) {
        let result = self.bardo.update(cx, |bardo, cx| {
            let result = bardo.set_chat_placement(chosen);
            cx.notify();
            result
        });
        self.appearance_error = result.err().map(|_| Text::ChatPlacementNotSaved);
        cx.notify();
    }

    fn set_help_model(&mut self, chosen: HelpModel, cx: &mut Context<Self>) {
        let result = self.bardo.update(cx, |bardo, cx| {
            let result = bardo.set_help_model(chosen);
            cx.notify();
            result
        });
        self.appearance_error = result.err().map(|_| Text::HelpModelNotSaved);
        cx.notify();
    }

    fn set_metrics_sync(&mut self, setting: MetricsSyncOnStart, cx: &mut Context<Self>) {
        let result = self.bardo.update(cx, |bardo, cx| {
            let result = bardo.set_metrics_sync_on_start(setting);
            cx.notify();
            result
        });
        self.metrics_error = result.err().map(|_| Text::MetricsSettingNotSaved);
        cx.notify();
    }

    /// Saves the typed analysis limit, moved to the nearest it can be
    /// (1 to 60 minutes), and shows what was saved. Anything that is not
    /// a number shows the saved limit again.
    fn set_analysis_limit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.analysis_limit.read(cx).value().trim().parse::<i64>();
        let saved = match typed {
            Ok(minutes) => {
                let result = self.bardo.update(cx, |bardo, cx| {
                    let result = bardo.set_analysis_limit(minutes);
                    cx.notify();
                    result
                });
                self.limit_error = result
                    .is_err()
                    .then_some(Text::SettingsAnalysisLimitNotSaved);
                result.is_ok()
            }
            Err(_) => false,
        };
        let shown = self.bardo.read(cx).analysis_limit().minutes().to_string();
        if (saved || typed.is_err()) && *self.analysis_limit.read(cx).value() != *shown {
            self.analysis_limit
                .update(cx, |input, cx| input.set_value(shown, window, cx));
        }
        cx.notify();
    }

    fn set_decision_engine(&mut self, engine: DecisionEngineId, cx: &mut Context<Self>) {
        let result = self.bardo.update(cx, |bardo, cx| {
            let result = bardo.set_decision_engine(engine);
            cx.notify();
            result
        });
        self.engine_error = result.err().map(|_| Text::DecisionEngineNotSaved);
        cx.notify();
    }

    /// "Offer tours on new screens": the "new" mark on screens' tours.
    fn set_offer_tours(&mut self, on: bool, cx: &mut Context<Self>) {
        let result = self.bardo.update(cx, |bardo, cx| {
            let result = bardo.set_offer_screen_tours(on);
            cx.notify();
            result
        });
        self.appearance_error = result.err().map(|_| Text::ToursSettingNotSaved);
        cx.notify();
    }

    /// Turns the background agent on or off: the choice is saved at once,
    /// and the system's task changes on a background thread.
    fn set_background_agent(&mut self, on: bool, cx: &mut Context<Self>) {
        let result = self.bardo.update(cx, |bardo, cx| {
            let result = bardo.set_background_agent(on);
            cx.notify();
            result
        });
        match result {
            Ok(work) => self.run_agent_work(work, cx),
            Err(error) => {
                self.agent_error = Some(error.message());
                cx.notify();
            }
        }
    }

    /// Starts the agent that is on but not running.
    fn start_background_agent(&mut self, cx: &mut Context<Self>) {
        let work = self.bardo.read(cx).start_background_agent();
        self.run_agent_work(work, cx);
    }

    fn run_agent_work(&mut self, work: bardo_app::AgentWork, cx: &mut Context<Self>) {
        let bardo = self.bardo.clone();
        let task = cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { work.run() })
                .await;
            let error = match result {
                Ok(()) => None,
                Err(error) => {
                    tracing::warn!("{error}");
                    let message = error.message();
                    // An agent Windows did not set up stays off.
                    if matches!(error, bardo_app::AgentError::NotSetUp(_)) {
                        let undone = bardo.update(cx, |bardo, cx| {
                            let undone = bardo.background_agent_not_set_up();
                            cx.notify();
                            undone
                        });
                        if let Err(error) = undone {
                            tracing::warn!("{error}");
                        }
                    }
                    Some(message)
                }
            };
            let _ = this.update(cx, |this, cx| {
                this.agent_work = None;
                this.agent_error = error;
                cx.notify();
            });
        });
        self.agent_error = None;
        self.agent_work = Some(task);
        cx.notify();
    }

    fn set_language(&mut self, language: UiLanguage, cx: &mut Context<Self>) {
        let result = self.bardo.update(cx, |bardo, cx| {
            let result = bardo.set_ui_language(language);
            cx.notify();
            result
        });
        self.appearance_error = result.err().map(|_| Text::LanguageNotSaved);
        cx.notify();
    }

    fn save(&mut self, provider: Provider, window: &mut Window, cx: &mut Context<Self>) {
        let input = self.rows[&provider].input.clone();
        let typed = input.read(cx).value();
        let result = self.bardo.update(cx, |bardo, cx| {
            let result = bardo.save_provider_key(provider, &typed);
            cx.notify();
            result
        });
        let row = self.row_mut(provider);
        match result {
            Ok(()) => {
                row.error = None;
                row.testing = None;
                input.update(cx, |input, cx| input.set_value("", window, cx));
            }
            Err(error) => row.error = Some(error.message()),
        }
        cx.notify();
    }

    /// Saves the BytePlus field's fields as its one key; the secrets are
    /// cleared once saved, the bucket and region stay.
    fn save_byteplus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed: Vec<String> = self
            .byteplus
            .inputs
            .iter()
            .map(|(_, input)| input.read(cx).value().to_string())
            .collect();
        let result = self.bardo.update(cx, |bardo, cx| {
            let result =
                bardo.save_byteplus_key(&typed[0], &typed[1], &typed[2], &typed[3], &typed[4]);
            cx.notify();
            result
        });
        match result {
            Ok(()) => {
                self.byteplus.errors.clear();
                for (field, input) in &self.byteplus.inputs {
                    if field.is_secret() {
                        input.update(cx, |input, cx| input.set_value("", window, cx));
                    }
                }
                let row = self.row_mut(Provider::BytePlus);
                row.error = None;
                row.testing = None;
            }
            Err(error) => {
                if let bardo_app::ProviderKeyError::BytePlusFields(fields) = &error {
                    self.byteplus.errors = fields.clone();
                }
                self.row_mut(Provider::BytePlus).error = Some(error.message());
            }
        }
        cx.notify();
    }

    fn remove(&mut self, provider: Provider, window: &mut Window, cx: &mut Context<Self>) {
        let result = self.bardo.update(cx, |bardo, cx| {
            let result = bardo.remove_provider_key(provider);
            cx.notify();
            result
        });
        let row = self.row_mut(provider);
        row.testing = None;
        row.error = result.err().map(|error| error.message());
        // Its button goes with the key: the keyboard stays in the row.
        if let Some(input) = self.key_input(provider).cloned() {
            input.update(cx, |input, cx| input.focus(window, cx));
        }
        cx.notify();
    }

    /// Runs the test on a background thread; the screen stays responsive
    /// and shows the result when it arrives.
    fn test(&mut self, provider: Provider, cx: &mut Context<Self>) {
        let test = match self.bardo.read(cx).key_test(provider) {
            Ok(test) => test,
            Err(error) => {
                self.row_mut(provider).error = Some(error.message());
                cx.notify();
                return;
            }
        };
        let bardo = self.bardo.clone();
        let task = cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { test.run() })
                .await;
            bardo.update(cx, |bardo, cx| {
                bardo.record_key_test(result);
                cx.notify();
            });
            let _ = this.update(cx, |this, cx| {
                this.row_mut(provider).testing = None;
                cx.notify();
            });
        });
        let row = self.row_mut(provider);
        row.error = None;
        row.testing = Some(task);
        cx.notify();
    }

    fn plan_row(&mut self, provider: Provider) -> &mut PlanRow {
        self.plan_rows.entry(provider).or_default()
    }

    fn plan_failed(&mut self, provider: Provider, error: &PlanError, cx: &mut Context<Self>) {
        let text = tr(self.bardo.read(cx), error.message());
        self.plan_row(provider).notice = Some((Tone::Danger, text));
        cx.notify();
    }

    /// Signs in to the plan: registers Bardo off the UI thread, opens the
    /// consent page in the system browser and waits off the UI thread for
    /// the browser to come back.
    fn sign_in_plan(&mut self, provider: Provider, cx: &mut Context<Self>) {
        let connect = self.bardo.update(cx, |bardo, cx| {
            let connect = bardo.connect_plan(provider);
            cx.notify();
            connect
        });
        let connect = match connect {
            Ok(connect) => connect,
            Err(error) => return self.plan_failed(provider, &error, cx),
        };
        let bardo = self.bardo.clone();
        let task = cx.spawn(async move |this, cx| {
            let registered = cx
                .background_executor()
                .spawn(async move { connect.register() })
                .await;
            let result = match registered {
                Ok(consent) => {
                    cx.update(|cx| cx.open_url(consent.consent_url()));
                    cx.background_executor()
                        .spawn(async move { consent.run() })
                        .await
                }
                Err(ended) => ended,
            };
            let outcome = bardo.update(cx, |bardo, cx| {
                let outcome = bardo.record_plan_connect(result);
                cx.notify();
                outcome
            });
            let _ = this.update(cx, |this, cx| {
                this.plan_row(provider).work = None;
                match outcome {
                    // Cancelled or replaced while it ran.
                    None => {}
                    Some(Ok(_)) => this.plan_row(provider).notice = None,
                    Some(Err(error)) => this.plan_failed(provider, &error, cx),
                }
                cx.notify();
            });
        });
        let row = self.plan_row(provider);
        row.notice = None;
        row.checking = false;
        row.work = Some(task);
        cx.notify();
    }

    fn cancel_plan_sign_in(&mut self, provider: Provider, cx: &mut Context<Self>) {
        self.bardo.update(cx, |bardo, cx| {
            bardo.cancel_plan_connect(provider);
            cx.notify();
        });
        let row = self.plan_row(provider);
        row.work = None;
        row.notice = None;
        cx.notify();
    }

    /// Reads the plan and its credits again, off the UI thread.
    fn check_plan(&mut self, provider: Provider, cx: &mut Context<Self>) {
        let check = match self.bardo.read(cx).plan_check(provider) {
            Ok(check) => check,
            Err(error) => return self.plan_failed(provider, &error, cx),
        };
        let bardo = self.bardo.clone();
        let task = cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { check.run() })
                .await;
            let outcome = bardo.update(cx, |bardo, cx| {
                let outcome = bardo.record_plan_check(result);
                cx.notify();
                outcome
            });
            let _ = this.update(cx, |this, cx| {
                let row = this.plan_row(provider);
                row.work = None;
                row.checking = false;
                match outcome {
                    Ok(account) => {
                        let bardo = this.bardo.read(cx);
                        let text = match (account.credits, &account.name) {
                            (Some(credits), _) => bardo.text_with(
                                Text::PlanChecked,
                                &[
                                    ("plan", &bardo.plan_name(&account.plan)),
                                    ("credits", &bardo.credits(credits)),
                                ],
                            ),
                            (None, Some(name)) => {
                                bardo.text_with(Text::PlanCheckedAs, &[("name", name)])
                            }
                            (None, None) => bardo.text(Text::PlanConnectedPlain).into_owned(),
                        };
                        this.plan_row(provider).notice =
                            Some((Tone::Success, SharedString::from(text)));
                    }
                    Err(error) => this.plan_failed(provider, &error, cx),
                }
                cx.notify();
            });
        });
        let row = self.plan_row(provider);
        row.notice = None;
        row.checking = true;
        row.work = Some(task);
        cx.notify();
    }

    /// Signs out at once; a plan whose provider is told (the ChatGPT plan)
    /// then revokes off the UI thread, and the card says so when the
    /// provider could not be told.
    fn sign_out_plan(&mut self, provider: Provider, cx: &mut Context<Self>) {
        let result = self.bardo.update(cx, |bardo, cx| {
            let result = bardo.disconnect_plan(provider);
            cx.notify();
            result
        });
        let row = self.plan_row(provider);
        row.work = None;
        row.checking = false;
        row.notice = None;
        match result {
            Err(error) => self.plan_failed(provider, &error, cx),
            Ok(None) => {}
            Ok(Some(revoke)) => {
                let task = cx.spawn(async move |this, cx| {
                    let revoked = cx
                        .background_executor()
                        .spawn(async move { revoke.run() })
                        .await;
                    let _ = this.update(cx, |this, cx| {
                        if let Err(error) = revoked {
                            let text = tr(this.bardo.read(cx), error.message());
                            this.plan_row(provider).notice = Some((Tone::Warning, text));
                        }
                        cx.notify();
                    });
                });
                // Not the row's work: signing in again need not wait for it.
                task.detach();
            }
        }
        cx.notify();
    }

    /// Lets Bardo use the ChatGPT plan while it works on its own, or not.
    fn set_plan_on_its_own(&mut self, provider: Provider, on: bool, cx: &mut Context<Self>) {
        let saved = self.bardo.update(cx, |bardo, cx| {
            let saved = bardo.set_plan_on_its_own(on);
            cx.notify();
            saved
        });
        if saved.is_err() {
            let text = tr(self.bardo.read(cx), Text::PlanOnItsOwnNotSaved);
            self.plan_row(provider).notice = Some((Tone::Danger, text));
        }
        cx.notify();
    }

    /// Checks the Claude Code in use, off the UI thread (ADR-0060).
    fn check_claude_plan(&mut self, cx: &mut Context<Self>) {
        let Some(check) = self.bardo.update(cx, |bardo, cx| {
            let check = bardo.claude_plan_check();
            cx.notify();
            check
        }) else {
            return;
        };
        self.claude_said = None;
        let bardo = self.bardo.clone();
        self.claude_check = Some(cx.spawn(async move |this, cx| {
            let done = cx
                .background_executor()
                .spawn(async move { check.run() })
                .await;
            bardo.update(cx, |bardo, cx| {
                bardo.record_claude_plan_check(done);
                cx.notify();
            });
            let _ = this.update(cx, |this, cx| {
                this.claude_check = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Asks for Claude Code's file, keeps it as the one to use, and
    /// checks it.
    fn choose_claude_code(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr(self.bardo.read(cx), Text::ClaudePlanChooseFile)),
        });
        cx.spawn_in(window, async move |this, cx| {
            let path = match chosen.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Err(_)) => {
                    let _ = this.update(cx, |this, cx| {
                        this.claude_said = Some(Text::FileDialogFailed);
                        cx.notify();
                    });
                    None
                }
                _ => None,
            };
            let Some(path) = path else { return };
            let _ = this.update(cx, |this, cx| {
                let saved = this.bardo.update(cx, |bardo, cx| {
                    let saved = bardo.choose_claude_code(path);
                    cx.notify();
                    saved
                });
                match saved {
                    Ok(()) => this.check_claude_plan(cx),
                    Err(_) => this.claude_said = Some(Text::ClaudePlanNotSaved),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Forgets the chosen file: the one found is used, and checked.
    fn use_found_claude_code(&mut self, cx: &mut Context<Self>) {
        let saved = self.bardo.update(cx, |bardo, cx| {
            let saved = bardo.use_found_claude_code();
            cx.notify();
            saved
        });
        match saved {
            Ok(()) => {
                self.claude_said = None;
                if self.bardo.read(cx).claude_plan().in_use.is_some() {
                    self.check_claude_plan(cx);
                }
            }
            Err(_) => self.claude_said = Some(Text::ClaudePlanNotSaved),
        }
        cx.notify();
    }

    /// Checks the Antigravity command line in use, off the UI thread
    /// (#577).
    fn check_google_plan(&mut self, cx: &mut Context<Self>) {
        let Some(check) = self.bardo.update(cx, |bardo, cx| {
            let check = bardo.google_plan_check();
            cx.notify();
            check
        }) else {
            return;
        };
        self.google_said = None;
        let bardo = self.bardo.clone();
        self.google_check = Some(cx.spawn(async move |this, cx| {
            let done = cx
                .background_executor()
                .spawn(async move { check.run() })
                .await;
            bardo.update(cx, |bardo, cx| {
                bardo.record_google_plan_check(done);
                cx.notify();
            });
            let _ = this.update(cx, |this, cx| {
                this.google_check = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Asks for the Antigravity command line's file, keeps it as the one
    /// to use, and checks it.
    fn choose_antigravity(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr(self.bardo.read(cx), Text::ClaudePlanChooseFile)),
        });
        cx.spawn_in(window, async move |this, cx| {
            let path = match chosen.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Err(_)) => {
                    let _ = this.update(cx, |this, cx| {
                        this.google_said = Some(Text::FileDialogFailed);
                        cx.notify();
                    });
                    None
                }
                _ => None,
            };
            let Some(path) = path else { return };
            let _ = this.update(cx, |this, cx| {
                let saved = this.bardo.update(cx, |bardo, cx| {
                    let saved = bardo.choose_antigravity(path);
                    cx.notify();
                    saved
                });
                match saved {
                    Ok(()) => this.check_google_plan(cx),
                    Err(_) => this.google_said = Some(Text::ClaudePlanNotSaved),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Forgets the chosen file: the one found is used, and checked.
    fn use_found_antigravity(&mut self, cx: &mut Context<Self>) {
        let saved = self.bardo.update(cx, |bardo, cx| {
            let saved = bardo.use_found_antigravity();
            cx.notify();
            saved
        });
        match saved {
            Ok(()) => {
                self.google_said = None;
                if self.bardo.read(cx).google_plan().in_use.is_some() {
                    self.check_google_plan(cx);
                }
            }
            Err(_) => self.google_said = Some(Text::ClaudePlanNotSaved),
        }
        cx.notify();
    }

    /// Ticks or unticks that the user read Google's terms (#577).
    fn tick_google_plan_terms(&mut self, ticked: bool, cx: &mut Context<Self>) {
        let saved = self.bardo.update(cx, |bardo, cx| {
            let saved = bardo.tick_google_plan_terms(ticked);
            cx.notify();
            saved
        });
        self.google_said = saved.err().map(|_| Text::ClaudePlanNotSaved);
        cx.notify();
    }

    fn save_credentials(&mut self, network: Network, window: &mut Window, cx: &mut Context<Self>) {
        let row = &self.credentials[&network];
        let (id_input, secret_input) = (row.client_id.clone(), row.client_secret.clone());
        let id = id_input.read(cx).value();
        let secret = secret_input.read(cx).value();
        let result = self.bardo.update(cx, |bardo, cx| {
            let result = bardo.save_app_credentials(network, &id, &secret);
            cx.notify();
            result
        });
        let row = self.credentials_mut(network);
        match result {
            Ok(()) => {
                row.field_errors.clear();
                row.error = None;
                id_input.update(cx, |input, cx| input.set_value("", window, cx));
                secret_input.update(cx, |input, cx| input.set_value("", window, cx));
            }
            Err(error) => {
                row.field_errors = error.field_errors().to_vec();
                row.error = error.message();
            }
        }
        cx.notify();
    }

    fn remove_credentials(&mut self, network: Network, cx: &mut Context<Self>) {
        let result = self.bardo.update(cx, |bardo, cx| {
            let result = bardo.remove_app_credentials(network);
            cx.notify();
            result
        });
        let row = self.credentials_mut(network);
        row.field_errors.clear();
        row.error = result.err().and_then(|error| error.message());
        cx.notify();
    }

    /// A network's app as a group of the form: its name with whether its
    /// credentials are saved, what the app is for, the ID and the secret
    /// side by side, then what can be done with them. The tour lights the
    /// first one (`first`). On the setup screen (`in_setup`) the group has
    /// no Step by step, since its steps are right above it.
    fn credentials_group(
        &self,
        status: AppCredentialsStatus,
        first: bool,
        in_setup: bool,
        cx: &mut Context<Self>,
    ) -> FormGroup {
        let network = status.network;
        let steps = (!in_setup).then(|| {
            self.setup_button(
                ("credentials-setup", network as usize),
                SetupTarget::App(network),
                cx,
            )
        });
        let audits = (!in_setup).then(|| {
            kit::button_with_icon(
                ("credentials-audits", network as usize),
                Lucide::ShieldCheck,
                tr(self.bardo.read(cx), Text::SetupAudits),
                kit::Rank::Quiet,
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.open_setup(SetupTarget::Audit(network), cx)
            }))
        });
        let bardo = self.bardo.read(cx);
        let row = &self.credentials[&network];
        let saved = matches!(status.state, KeyState::Saved { .. });

        let state = match &status.state {
            KeyState::NotSet => kit::chip_with(
                Tone::Neutral,
                IconName::Minus,
                tr(bardo, Text::AppCredentialsNotSet),
                cx,
            ),
            KeyState::Saved { hint } => kit::chip(
                Tone::Success,
                bardo.text_with(Text::AppCredentialsSaved, &[("hint", hint)]),
                cx,
            ),
            KeyState::Unreadable => kit::chip(Tone::Danger, tr(bardo, Text::KeyRowUnread), cx),
        };
        // The tour shows the first app's state, and the app itself.
        let scroll = Some(&self.scroll);
        let state = if first {
            kit::anchor_in(
                TourAnchor::Control(Control::CredentialsState),
                state,
                scroll,
            )
            .into_any_element()
        } else {
            state.into_any_element()
        };
        let field =
            |label: Text, input: &Entity<InputState>, fields: &[AppCredentialsFieldError]| {
                let error = row
                    .field_errors
                    .iter()
                    .find(|error| fields.contains(error))
                    .map(|error| tr(bardo, Text::AppCredentialsFieldError(network, *error)));
                FormField::new(tr(bardo, label), kit::input(input)).error(error)
            };
        let save = kit::button(
            ("save-credentials", network as usize),
            tr(
                bardo,
                if saved {
                    Text::ReplaceAppCredentials
                } else {
                    Text::SaveAppCredentials
                },
            ),
            kit::Rank::Secondary,
        )
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            this.save_credentials(network, window, cx)
        }));
        // One group per app: none of them is the screen's primary action.
        let save = save.outline();
        // YouTube's app waits for the privacy policy (ADR-0012).
        let consent = (network == Network::YouTube && !bardo.privacy_accepted())
            .then(|| crate::privacy::consent(&self.bardo, "credentials", cx));
        let save = save.disabled(consent.is_some());
        let error = row
            .error
            .map(|error| kit::said(Tone::Danger, error, bardo, cx));
        let lit = |anchor, button: Option<Button>| {
            button.map(|button| {
                if first {
                    kit::anchor_in(anchor, button, scroll).into_any_element()
                } else {
                    button.into_any_element()
                }
            })
        };
        let actions = h_flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(save)
            .when(status.state != KeyState::NotSet, |actions| {
                actions.child(
                    kit::button(
                        ("remove-credentials", network as usize),
                        tr(bardo, Text::RemoveAppCredentials),
                        kit::Rank::Quiet,
                    )
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, _, cx| this.remove_credentials(network, cx),
                    )),
                )
            })
            .children(lit(TourAnchor::Control(Control::CredentialsSetup), steps))
            .children(lit(TourAnchor::Control(Control::CredentialsAudits), audits));

        let mut group = FormGroup::new(tr(bardo, Text::AppCredentialsName(network)))
            .beside(state)
            .note(FieldHint::always(tr(
                bardo,
                Text::AppCredentialsPurpose(network),
            )))
            .field(field(
                Text::ClientId(network),
                &row.client_id,
                CLIENT_ID_ERRORS,
            ))
            .field(field(
                Text::ClientSecret(network),
                &row.client_secret,
                CLIENT_SECRET_ERRORS,
            ));
        if let Some(consent) = consent {
            group = group.body(consent);
        }
        if status.state == KeyState::Unreadable {
            let error = tr(bardo, Text::AppCredentialsUnreadable);
            group = group.body(kit::field_error(error, cx));
        }
        group = group.body(actions);
        if let Some(error) = error {
            group = group.body(error);
        }
        if first {
            group = group.anchor(TourAnchor::Control(Control::CredentialsCard));
        }
        group
    }

    /// Settings › Networks: where the credentials are kept, then one
    /// group per network's app.
    fn render_networks(&self, cx: &mut Context<Self>) -> AnyElement {
        let statuses = self.bardo.read(cx).app_credentials();
        let apps: Vec<_> = statuses
            .into_iter()
            .enumerate()
            .map(|(index, status)| self.credentials_group(status, index == 0, false, cx))
            .collect();
        let bardo = self.bardo.read(cx);
        // What the mark beside the title said is a sentence of the help
        // menu; the tour lights the title.
        let kept = FormGroup::new(tr(bardo, Text::AppCredentialsTitle))
            .head_anchor(TourAnchor::Control(Control::CredentialsWhy));
        // Half of the networks in each column, under the title of both.
        let second = apps.len().div_ceil(2);
        layout::place_form_under(kept, apps, second, Some(&self.scroll), cx)
    }

    /// A provider's key as a field of the form: the provider's name with
    /// whether its key is saved, the key and what can be done with it,
    /// then what the provider is for. The tour lights the first one
    /// (`first`), and the Test key of the first one with a saved key
    /// (`first_saved`). On the setup screen (`in_setup`) the field has no
    /// Step by step, since its steps are right above it.
    fn key_field(
        &self,
        status: ProviderKeyStatus,
        first: bool,
        first_saved: bool,
        in_setup: bool,
        cx: &mut Context<Self>,
    ) -> FormField {
        let provider = status.provider;
        let steps = (!in_setup).then(|| {
            self.setup_button(
                ("key-setup", provider as usize),
                SetupTarget::Key(provider),
                cx,
            )
        });
        let byteplus = (provider == Provider::BytePlus).then(|| self.render_byteplus_fields(cx));
        let bardo = self.bardo.read(cx);
        let row = &self.rows[&provider];
        let testing = row.testing.is_some();
        let saved = matches!(status.state, KeyState::Saved { .. });

        let state = match &status.state {
            KeyState::NotSet => kit::chip_with(
                Tone::Neutral,
                IconName::Minus,
                tr(bardo, Text::KeyNotSet),
                cx,
            ),
            KeyState::Saved { hint } => kit::chip(
                Tone::Success,
                bardo.text_with(Text::KeySaved, &[("hint", hint)]),
                cx,
            ),
            // What it is in a word; the error is under the field.
            KeyState::Unreadable => kit::chip(Tone::Danger, tr(bardo, Text::KeyRowUnread), cx),
        };
        let scroll = Some(&self.scroll);

        let check =
            (status.last_check.filter(|_| !testing)).map(|check| key_check_line(check, bardo, cx));

        let test_label = if testing {
            Text::TestingKey
        } else {
            Text::TestKey
        };
        // No key yet: saving is the one thing to do here. With a key,
        // replacing and testing are equals, and removing stays quiet.
        let save = kit::button(
            ("save-key", provider as usize),
            tr(
                bardo,
                if saved {
                    Text::ReplaceKey
                } else {
                    Text::SaveKey
                },
            ),
            kit::Rank::Secondary,
        )
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
            if provider == Provider::BytePlus {
                this.save_byteplus(window, cx)
            } else {
                this.save(provider, window, cx)
            }
        }));
        // One field per key: none of them is the screen's primary action.
        let save = save.outline();
        // YouTube's key waits for the privacy policy (ADR-0012).
        let consent = (provider == Provider::YouTubeData && !bardo.privacy_accepted())
            .then(|| crate::privacy::consent(&self.bardo, "key", cx));
        let save = save.disabled(consent.is_some());

        let actions = h_flex()
            .gap_2()
            .flex_wrap()
            .items_center()
            .when(provider != Provider::BytePlus, |actions| {
                actions.child(
                    div()
                        .flex_1()
                        .min_w(kit::scaled(200.))
                        .child(kit::input(&row.input)),
                )
            })
            .child(save)
            // Hidden, not disabled, until there is a key to act on.
            .when(saved, |actions| {
                let test = kit::button(
                    ("test-key", provider as usize),
                    tr(bardo, test_label),
                    kit::Rank::Secondary,
                )
                .loading(testing)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    if this.rows[&provider].testing.is_none() {
                        this.test(provider, cx)
                    }
                }));
                if first_saved {
                    actions.child(kit::anchor_in(
                        TourAnchor::Control(Control::KeyTest),
                        test,
                        scroll,
                    ))
                } else {
                    actions.child(test)
                }
            })
            .when(status.state != KeyState::NotSet, |actions| {
                actions.child(
                    kit::button(
                        ("remove-key", provider as usize),
                        tr(bardo, Text::RemoveKey),
                        kit::Rank::Quiet,
                    )
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, window, cx| this.remove(provider, window, cx),
                    )),
                )
            })
            .children(steps.map(|steps| {
                if first {
                    kit::anchor_in(TourAnchor::Control(Control::KeySetup), steps, scroll)
                        .into_any_element()
                } else {
                    steps.into_any_element()
                }
            }));
        let unread = (status.state == KeyState::Unreadable)
            .then(|| kit::field_error(tr(bardo, Text::KeyUnreadable), cx));
        let control = v_flex()
            .min_w_0()
            .gap_2()
            .children(consent)
            .children(byteplus)
            .child(actions)
            .children(unread)
            .children(check);

        let mut field = FormField::new(tr(bardo, Text::ProviderName(provider)), control)
            .info(state)
            .refused(row.error, bardo)
            .hint(FieldHint::always(tr(
                bardo,
                Text::ProviderPurpose(provider),
            )));
        // Five fields of its own: the whole row.
        if provider == Provider::BytePlus {
            field = field.wide();
        }
        if first {
            field = field.anchor(TourAnchor::Control(Control::KeyCard));
        }
        field
    }

    /// The BytePlus key's fields: the ModelArk key, the access key pair
    /// and the bucket with its region, each with what is wrong with it.
    fn render_byteplus_fields(&self, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let field = |field: BytePlusField| {
            let error = self
                .byteplus
                .errors
                .iter()
                .find(|error| error.field() == field)
                .map(|error| kit::field_error(tr(bardo, Text::BytePlusFieldError(*error)), cx));
            v_flex()
                .flex_1()
                .min_w(kit::scaled(220.))
                .gap_1()
                .child(
                    div()
                        .text_body()
                        .font_semibold()
                        .child(tr(bardo, Text::BytePlusFieldLabel(field))),
                )
                .child(
                    kit::input(self.byteplus.input(field))
                        .called(tr(bardo, Text::BytePlusFieldLabel(field))),
                )
                .children(error)
        };
        v_flex()
            .gap_2()
            .child(
                h_flex()
                    .flex_wrap()
                    .items_start()
                    .gap_3()
                    .children(BytePlusField::ALL.map(field)),
            )
            .child(kit::field_note(tr(bardo, Text::BytePlusCardNote), cx))
            .into_any_element()
    }

    /// A plan as a field of the form (ADR-0028): the provider's name with
    /// whether Bardo is signed in, the plan and its credits, and signing
    /// in, checking and signing out. The tour lights the first one
    /// (`first`).
    fn plan_field(&self, status: PlanStatus, first: bool, cx: &mut Context<Self>) -> FormField {
        let provider = status.provider;
        let bardo = self.bardo.read(cx);
        let row = self.plan_rows.get(&provider);
        let busy = row.is_some_and(|row| row.work.is_some());
        let checking = busy && row.is_some_and(|row| row.checking);
        let signing_in = status.connecting;
        // The chip stays short so it fits a narrow window; the plan and
        // its credits, once read, go on a line of their own.
        let state = match status.state {
            PlanState::NotConnected => kit::chip_with(
                Tone::Neutral,
                IconName::Minus,
                tr(bardo, Text::PlanNotConnected),
                cx,
            ),
            PlanState::Connected => {
                kit::chip(Tone::Success, tr(bardo, Text::PlanConnectedPlain), cx)
            }
            PlanState::ReconnectNeeded => {
                kit::chip(Tone::Warning, tr(bardo, Text::PlanReconnectNeeded), cx)
            }
            PlanState::Unreadable => kit::chip(Tone::Danger, tr(bardo, Text::KeyRowUnread), cx),
        };
        let account = status
            .account
            .as_ref()
            .filter(|_| status.state == PlanState::Connected)
            .and_then(|account| match (account.credits, &account.name) {
                (Some(credits), _) => Some(bardo.text_with(
                    Text::PlanConnected,
                    &[
                        ("plan", &bardo.plan_name(&account.plan)),
                        ("credits", &bardo.credits(credits)),
                    ],
                )),
                (None, Some(name)) => {
                    Some(bardo.text_with(Text::PlanConnectedAs, &[("name", name)]))
                }
                (None, None) => None,
            });
        // A plan without credits to read (the ChatGPT plan) is checked,
        // not counted.
        let check_label = if status.on_its_own.is_some() {
            Text::PlanCheckPlain
        } else {
            Text::PlanCheck
        };
        // The consent OpenAI's terms ask for background use, asked before
        // the browser opens and changeable at any time.
        let on_its_own = status.on_its_own.map(|on| {
            v_flex()
                .min_w_0()
                .gap_1()
                .child(
                    kit::checkbox(
                        ("plan-on-its-own", provider as usize),
                        tr(bardo, Text::PlanOnItsOwn),
                        on,
                    )
                    .on_click(cx.listener(
                        move |this, checked: &bool, _, cx| {
                            this.set_plan_on_its_own(provider, *checked, cx)
                        },
                    )),
                )
                .child(
                    div()
                        .min_w_0()
                        .text_caption()
                        .text_color(look(cx).tokens.text2)
                        .child(tr(bardo, Text::PlanOnItsOwnHint)),
                )
        });
        let signed_in = matches!(status.state, PlanState::Connected);
        let actions = if signing_in {
            h_flex()
                .gap_2()
                .flex_wrap()
                .child(
                    kit::button(
                        ("plan-waiting", provider as usize),
                        tr(bardo, Text::PlanWaiting),
                        kit::Rank::Secondary,
                    )
                    .loading(true)
                    .disabled(true),
                )
                .child(
                    kit::button(
                        ("plan-cancel", provider as usize),
                        tr(bardo, Text::PlanCancel),
                        kit::Rank::Quiet,
                    )
                    .on_click(cx.listener(
                        move |this, _: &ClickEvent, _, cx| this.cancel_plan_sign_in(provider, cx),
                    )),
                )
        } else {
            let sign_in = kit::button(
                ("plan-sign-in", provider as usize),
                tr(
                    bardo,
                    if status.state == PlanState::NotConnected {
                        Text::PlanSignIn
                    } else {
                        Text::PlanSignInAgain
                    },
                ),
                kit::Rank::Secondary,
            )
            .disabled(busy)
            .on_click(
                cx.listener(move |this, _: &ClickEvent, _, cx| this.sign_in_plan(provider, cx)),
            );
            // One field per plan: none is the screen's primary action.
            let sign_in = sign_in.outline();
            h_flex()
                .gap_2()
                .flex_wrap()
                .child(sign_in)
                // Hidden, not disabled, until there is a sign-in to act on.
                .when(signed_in, |actions| {
                    actions.child(
                        kit::button(
                            ("plan-check", provider as usize),
                            tr(
                                bardo,
                                if checking {
                                    Text::PlanChecking
                                } else {
                                    check_label
                                },
                            ),
                            kit::Rank::Secondary,
                        )
                        .loading(checking)
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, _, cx| {
                                if this
                                    .plan_rows
                                    .get(&provider)
                                    .is_none_or(|row| row.work.is_none())
                                {
                                    this.check_plan(provider, cx)
                                }
                            },
                        )),
                    )
                })
                .when(status.state != PlanState::NotConnected, |actions| {
                    actions.child(
                        kit::button(
                            ("plan-sign-out", provider as usize),
                            tr(bardo, Text::PlanSignOut),
                            kit::Rank::Quiet,
                        )
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, _, cx| this.sign_out_plan(provider, cx),
                        )),
                    )
                })
        };
        let notice = row
            .and_then(|row| row.notice.clone())
            .map(|(tone, text)| kit::notice(tone, text, cx));
        let control = v_flex()
            .min_w_0()
            .gap_2()
            .children(account.map(|account| div().text_body().font_semibold().child(account)))
            .children(on_its_own)
            .child(actions)
            .children(notice);
        let unread = (status.state == PlanState::Unreadable)
            .then(|| kit::field_error(tr(bardo, Text::PlanUnreadable), cx));
        let field = FormField::new(tr(bardo, Text::ProviderName(provider)), control)
            .info(state)
            .after(unread)
            .hint(FieldHint::always(tr(
                bardo,
                Text::ProviderPurpose(provider),
            )));
        if first {
            field.anchor(TourAnchor::Control(Control::PlanCard))
        } else if provider == Provider::ChatGptPlan {
            field.anchor(TourAnchor::Control(Control::ChatGptPlanCard))
        } else {
            field
        }
    }

    /// The Claude plan as a field of the form (ADR-0060): which Claude
    /// Code is used and how it was picked, its version and sign-in as the
    /// last check read them, and checking it or choosing another file. No
    /// sign-in or sign-out: those are Claude Code's.
    fn claude_plan_field(&self, cx: &mut Context<Self>) -> FormField {
        let bardo = self.bardo.read(cx);
        let status = bardo.claude_plan();
        let checking = status.checking;
        let outcome = status.outcome.as_ref();
        let state = if checking {
            kit::chip(Tone::Neutral, tr(bardo, Text::ClaudePlanCheckingChip), cx)
        } else if status.in_use.is_none() {
            kit::chip_with(
                Tone::Neutral,
                IconName::Minus,
                tr(bardo, Text::ClaudePlanNotFoundChip),
                cx,
            )
        } else {
            match outcome {
                None => kit::chip_with(
                    Tone::Neutral,
                    IconName::Minus,
                    tr(bardo, Text::ClaudePlanNotChecked),
                    cx,
                ),
                Some(ClaudePlanOutcome::Passed { .. }) => {
                    kit::chip(Tone::Success, tr(bardo, Text::ClaudePlanSignedIn), cx)
                }
                Some(ClaudePlanOutcome::NotSignedIn { .. }) => {
                    kit::chip(Tone::Warning, tr(bardo, Text::ClaudePlanNeedsSignIn), cx)
                }
                // An update fixes it: a warning, as its notice is.
                Some(ClaudePlanOutcome::TooOld { .. }) => {
                    kit::chip(Tone::Warning, tr(bardo, Text::ClaudePlanUnusable), cx)
                }
                Some(_) => kit::chip(Tone::Danger, tr(bardo, Text::ClaudePlanUnusable), cx),
            }
        };
        let mut lines: Vec<SharedString> = Vec::new();
        match &status.in_use {
            Some((path, pick)) => {
                let text = match pick {
                    ClaudeCodePick::Found => Text::ClaudePlanInUseFound,
                    ClaudeCodePick::Chosen => Text::ClaudePlanInUseChosen,
                };
                lines.push(
                    bardo
                        .text_with(text, &[("path", &path.display().to_string())])
                        .into(),
                );
            }
            None => lines.push(tr(bardo, Text::ClaudePlanNotFound)),
        }
        let in_use = status.in_use.as_ref().map(|(path, _)| path);
        let others: Vec<String> = status
            .found
            .iter()
            .filter(|path| Some(*path) != in_use)
            .map(|path| path.display().to_string())
            .collect();
        if !others.is_empty() {
            lines.push(
                bardo
                    .text_with(Text::ClaudePlanAlsoFound, &[("paths", &others.join(", "))])
                    .into(),
            );
        }
        if let Some(version) = outcome.and_then(ClaudePlanOutcome::version) {
            lines.push(
                bardo
                    .text_with(
                        Text::ClaudePlanVersion,
                        &[("version", &version.to_string())],
                    )
                    .into(),
            );
        }
        let auth = match outcome {
            Some(ClaudePlanOutcome::Passed { auth, .. }) => Some(auth),
            Some(ClaudePlanOutcome::Failed { auth, .. }) => auth.as_ref(),
            _ => None,
        };
        if let Some(email) = auth.and_then(|auth| auth.email.as_deref()) {
            lines.push(
                bardo
                    .text_with(Text::ClaudePlanAccount, &[("email", email)])
                    .into(),
            );
        }
        if let Some(ends) = auth.and_then(|auth| auth.ends_at) {
            let date = bardo.claude_sign_in_ends(ends);
            lines.push(
                bardo
                    .text_with(Text::ClaudePlanEndsAt, &[("date", &date)])
                    .into(),
            );
        }
        // The plan's limit as Claude Code last reported it (#549): a fact
        // while within it, a notice once it is near or reached.
        let mut limit_notice: Option<(Tone, Vec<String>)> = None;
        for line in bardo.claude_plan_limit_lines() {
            match line.status {
                PlanLimitStatus::Allowed => lines.push(line.text.into()),
                status => {
                    let tone = if status == PlanLimitStatus::Refused {
                        Tone::Danger
                    } else {
                        Tone::Warning
                    };
                    let (worst, said) = limit_notice.get_or_insert((tone, Vec::new()));
                    if tone == Tone::Danger {
                        *worst = tone;
                    }
                    said.push(line.text);
                }
            }
        }
        // Research on the web stays on the API key whatever the route
        // (#550): said with the plan first, as a warning when no key is
        // ready for it.
        let mut research_notice = None;
        match bardo.claude_plan_research_line() {
            Some(Text::ClaudePlanResearchNeedsKey) => {
                research_notice = Some(Text::ClaudePlanResearchNeedsKey);
            }
            Some(research) => lines.push(tr(bardo, research)),
            None => {}
        }
        // What the check found, or why the file in use cannot be checked.
        let notice = if status.chosen_missing && !checking {
            Some((Tone::Danger, tr(bardo, Text::ClaudePlanChosenMissing)))
        } else if let Some(said) = self.claude_said {
            Some((Tone::Danger, tr(bardo, said)))
        } else if checking {
            None
        } else {
            outcome.map(|outcome| {
                let tone = match outcome {
                    ClaudePlanOutcome::Passed { .. } => Tone::Success,
                    ClaudePlanOutcome::NotSignedIn { .. } | ClaudePlanOutcome::TooOld { .. } => {
                        Tone::Warning
                    }
                    _ => Tone::Danger,
                };
                let text: SharedString = match outcome {
                    ClaudePlanOutcome::TooOld { version } => bardo
                        .text_with(
                            Text::ClaudePlanTooOld,
                            &[
                                ("version", &version.to_string()),
                                (
                                    "minimum",
                                    &bardo_app::bardo_domain::ClaudeCodeVersion::MINIMUM
                                        .to_string(),
                                ),
                            ],
                        )
                        .into(),
                    other => tr(bardo, other.message()),
                };
                (tone, text)
            })
        };
        let chosen = matches!(status.in_use, Some((_, ClaudeCodePick::Chosen)));
        let check = kit::button(
            "claude-plan-check",
            tr(
                bardo,
                if checking {
                    Text::ClaudePlanChecking
                } else {
                    Text::ClaudePlanCheck
                },
            ),
            kit::Rank::Secondary,
        )
        .loading(checking)
        .disabled(status.in_use.is_none() || status.chosen_missing || checking)
        // One field among many: none is the screen's primary action.
        .outline()
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.check_claude_plan(cx)));
        let choose = kit::button(
            "claude-plan-choose",
            tr(bardo, Text::ClaudePlanChooseFile),
            kit::Rank::Quiet,
        )
        .disabled(checking)
        .on_click(
            cx.listener(|this, _: &ClickEvent, window, cx| this.choose_claude_code(window, cx)),
        );
        let actions = h_flex()
            .gap_2()
            .flex_wrap()
            .child(check)
            .child(choose)
            // Hidden, not disabled, until there is a choice to clear.
            .when(chosen, |actions| {
                actions.child(
                    kit::button(
                        "claude-plan-use-found",
                        tr(bardo, Text::ClaudePlanUseFound),
                        kit::Rank::Quiet,
                    )
                    .disabled(checking)
                    .on_click(
                        cx.listener(|this, _: &ClickEvent, _, cx| this.use_found_claude_code(cx)),
                    ),
                )
            });
        // The facts read as the field's notes do, small and close together,
        // so the buttons stay the field's weight.
        let facts = v_flex()
            .min_w_0()
            .gap_1()
            .children(lines.into_iter().map(|line| {
                div()
                    .min_w_0()
                    .text_caption()
                    .text_color(look(cx).tokens.text2)
                    .child(line)
            }));
        let control = v_flex()
            .min_w_0()
            .gap_2()
            .child(facts)
            .child(actions)
            .children(notice.map(|(tone, text)| kit::notice(tone, text, cx)))
            .children(limit_notice.map(|(tone, said)| kit::notice(tone, said.join(" "), cx)))
            .children(research_notice.map(|text| kit::said(Tone::Warning, text, bardo, cx)));
        FormField::new(tr(bardo, Text::ProviderName(Provider::ClaudePlan)), control)
            .info(state)
            .hint(FieldHint::always(tr(
                bardo,
                Text::ProviderPurpose(Provider::ClaudePlan),
            )))
            // Paths and the steps to sign in say more than a column holds.
            .wide()
            .anchor(TourAnchor::Control(Control::ClaudePlanCard))
    }

    /// The Google AI plan as a field of the form (#577): which Antigravity
    /// command line is used and how it was picked, what the last check
    /// read (version, models, quota, AI credits), what Google's terms say
    /// with the tick, and checking it or choosing another file. No sign-in
    /// or sign-out: those are the program's.
    fn google_plan_field(&self, cx: &mut Context<Self>) -> FormField {
        let bardo = self.bardo.read(cx);
        let status = bardo.google_plan();
        let checking = status.checking || self.google_check.is_some();
        let outcome = status.outcome.as_ref();
        let ticked = status.terms_ticked_at.is_some();
        let state = if checking {
            kit::chip(Tone::Neutral, tr(bardo, Text::ClaudePlanCheckingChip), cx)
        } else if status.in_use.is_none() {
            kit::chip_with(
                Tone::Neutral,
                IconName::Minus,
                tr(bardo, Text::ClaudePlanNotFoundChip),
                cx,
            )
        } else {
            match outcome {
                None => kit::chip_with(
                    Tone::Neutral,
                    IconName::Minus,
                    tr(bardo, Text::ClaudePlanNotChecked),
                    cx,
                ),
                Some(GooglePlanOutcome::Passed { .. }) if ticked => {
                    kit::chip(Tone::Success, tr(bardo, Text::ClaudePlanSignedIn), cx)
                }
                // Passed once, then unticked: it waits for the tick again.
                Some(
                    GooglePlanOutcome::Passed { .. } | GooglePlanOutcome::WaitsForTerms { .. },
                ) => kit::chip(Tone::Warning, tr(bardo, Text::GooglePlanTermsChip), cx),
                Some(
                    GooglePlanOutcome::NotSignedIn { .. }
                    | GooglePlanOutcome::Failed {
                        kind: AntigravityFailureKind::NotSignedIn,
                        ..
                    },
                ) => kit::chip(Tone::Warning, tr(bardo, Text::ClaudePlanNeedsSignIn), cx),
                Some(GooglePlanOutcome::TooOld { .. }) => {
                    kit::chip(Tone::Warning, tr(bardo, Text::ClaudePlanUnusable), cx)
                }
                Some(_) => kit::chip(Tone::Danger, tr(bardo, Text::ClaudePlanUnusable), cx),
            }
        };
        let mut lines: Vec<SharedString> = Vec::new();
        match &status.in_use {
            Some((path, pick)) => {
                let text = match pick {
                    ClaudeCodePick::Found => Text::GooglePlanInUseFound,
                    ClaudeCodePick::Chosen => Text::GooglePlanInUseChosen,
                };
                lines.push(
                    bardo
                        .text_with(text, &[("path", &path.display().to_string())])
                        .into(),
                );
            }
            None => lines.push(tr(bardo, Text::GooglePlanNotFound)),
        }
        let in_use = status.in_use.as_ref().map(|(path, _)| path);
        let others: Vec<String> = status
            .found
            .iter()
            .filter(|path| Some(*path) != in_use)
            .map(|path| path.display().to_string())
            .collect();
        if !others.is_empty() {
            lines.push(
                bardo
                    .text_with(Text::ClaudePlanAlsoFound, &[("paths", &others.join(", "))])
                    .into(),
            );
        }
        if let Some(version) = outcome.and_then(GooglePlanOutcome::version) {
            lines.push(
                bardo
                    .text_with(
                        Text::ClaudePlanVersion,
                        &[("version", &version.to_string())],
                    )
                    .into(),
            );
        }
        if let Some(models) = outcome
            .map(GooglePlanOutcome::models)
            .filter(|models| !models.is_empty())
        {
            lines.push(
                bardo
                    .text_with(Text::GooglePlanModels, &[("models", &models.join(", "))])
                    .into(),
            );
        }
        // The quota as the program last said it: a fact while some is
        // left, a warning once a part is used up.
        let mut used_up: Vec<String> = Vec::new();
        for (empty, line) in bardo.google_plan_quota_lines() {
            if empty {
                used_up.push(line);
            } else {
                lines.push(line.into());
            }
        }
        if status.ai_credits_on {
            lines.push(tr(bardo, Text::GooglePlanAiCreditsOn));
        }
        // What the check found, or why the file in use cannot be checked.
        let notice = if status.chosen_missing && !checking {
            Some((Tone::Danger, tr(bardo, Text::GooglePlanChosenMissing)))
        } else if let Some(said) = self.google_said {
            Some((Tone::Danger, tr(bardo, said)))
        } else if checking {
            None
        } else {
            outcome.map(|outcome| {
                let tone = match outcome {
                    GooglePlanOutcome::Passed { .. } if ticked => Tone::Success,
                    GooglePlanOutcome::Passed { .. }
                    | GooglePlanOutcome::WaitsForTerms { .. }
                    | GooglePlanOutcome::NotSignedIn { .. }
                    | GooglePlanOutcome::Failed {
                        kind: AntigravityFailureKind::NotSignedIn,
                        ..
                    }
                    | GooglePlanOutcome::TooOld { .. } => Tone::Warning,
                    _ => Tone::Danger,
                };
                let text: SharedString = match outcome {
                    GooglePlanOutcome::TooOld { version } => bardo
                        .text_with(
                            Text::GooglePlanTooOld,
                            &[
                                ("version", &version.to_string()),
                                (
                                    "minimum",
                                    &bardo_app::bardo_domain::AntigravityVersion::MINIMUM
                                        .to_string(),
                                ),
                            ],
                        )
                        .into(),
                    // Unticked after it passed: the tick is what is missing.
                    GooglePlanOutcome::Passed { .. } if !ticked => {
                        tr(bardo, Text::GooglePlanWaitsForTerms)
                    }
                    other => tr(bardo, other.message()),
                };
                (tone, text)
            })
        };
        let chosen = matches!(status.in_use, Some((_, ClaudeCodePick::Chosen)));
        let check = kit::button(
            "google-plan-check",
            tr(
                bardo,
                if checking {
                    Text::ClaudePlanChecking
                } else {
                    Text::ClaudePlanCheck
                },
            ),
            kit::Rank::Secondary,
        )
        .loading(checking)
        .disabled(status.in_use.is_none() || status.chosen_missing || checking)
        // One field among many: none is the screen's primary action.
        .outline()
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.check_google_plan(cx)));
        let choose = kit::button(
            "google-plan-choose",
            tr(bardo, Text::ClaudePlanChooseFile),
            kit::Rank::Quiet,
        )
        .disabled(checking)
        .on_click(
            cx.listener(|this, _: &ClickEvent, window, cx| this.choose_antigravity(window, cx)),
        );
        let actions = h_flex()
            .gap_2()
            .flex_wrap()
            .child(check)
            .child(choose)
            .when(chosen, |actions| {
                actions.child(
                    kit::button(
                        "google-plan-use-found",
                        tr(bardo, Text::ClaudePlanUseFound),
                        kit::Rank::Quiet,
                    )
                    .disabled(checking)
                    .on_click(
                        cx.listener(|this, _: &ClickEvent, _, cx| this.use_found_antigravity(cx)),
                    ),
                )
            });
        let caption = |text: SharedString, cx: &App| {
            div()
                .min_w_0()
                .text_caption()
                .text_color(look(cx).tokens.text2)
                .child(text)
        };
        let facts = v_flex()
            .min_w_0()
            .gap_1()
            .children(lines.into_iter().map(|line| caption(line, cx)));
        // What Google's terms say, Bardo's reading of the risk, what is
        // sent and kept, and the tick: read before the plan is ever used.
        let ticked_on = status.terms_ticked_at.map(|at| {
            let date = bardo.google_plan_terms_day(at);
            caption(
                bardo
                    .text_with(Text::GooglePlanTickedOn, &[("date", &date)])
                    .into(),
                cx,
            )
        });
        let terms = v_flex()
            .min_w_0()
            .gap_1()
            .child(caption(tr(bardo, Text::GooglePlanTermsPermit), cx))
            .child(caption(tr(bardo, Text::GooglePlanTermsRisk), cx))
            .child(caption(tr(bardo, Text::GooglePlanTermsData), cx))
            .child(caption(tr(bardo, Text::GooglePlanTermsAccounts), cx))
            .child(
                kit::checkbox("google-plan-tick", tr(bardo, Text::GooglePlanTick), ticked)
                    .disabled(checking)
                    .on_click(cx.listener(|this, checked: &bool, _, cx| {
                        this.tick_google_plan_terms(*checked, cx)
                    })),
            )
            .children(ticked_on);
        let control = v_flex()
            .min_w_0()
            .gap_2()
            .child(facts)
            .child(terms)
            .child(actions)
            .children(notice.map(|(tone, text)| kit::notice(tone, text, cx)))
            .when(!used_up.is_empty(), |control| {
                control.child(kit::notice(Tone::Warning, used_up.join(" "), cx))
            });
        FormField::new(tr(bardo, Text::ProviderName(Provider::GooglePlan)), control)
            .info(state)
            .hint(FieldHint::always(tr(
                bardo,
                Text::ProviderPurpose(Provider::GooglePlan),
            )))
            .wide()
            .anchor(TourAnchor::Control(Control::GooglePlanCard))
    }

    /// Which way Claude text goes (#548): the API key, or the Claude plan
    /// once a check of the card above passed.
    fn claude_route_field(&self, cx: &mut Context<Self>) -> FormField {
        let bardo = self.bardo.read(cx);
        let route = bardo.claude_route();
        let can_plan = bardo.claude_plan_can_be_chosen() || route == ClaudeRoute::Plan;
        let segments = ClaudeRoute::ALL.map(|option| {
            kit::Segment::from(tr(bardo, Text::ClaudeRouteOption(option)))
                .disabled(option == ClaudeRoute::Plan && !can_plan)
        });
        let picker = kit::segmented(
            "claude-route",
            segments,
            ClaudeRoute::ALL.iter().position(|option| *option == route),
            cx.listener(|this, picked: &usize, _, cx| {
                let Some(route) = ClaudeRoute::ALL.get(*picked).copied() else {
                    return;
                };
                let set = this.bardo.update(cx, |bardo, cx| {
                    let set = bardo.set_claude_route(route);
                    cx.notify();
                    set
                });
                this.route_said = set.err().map(|error| error.message());
                cx.notify();
            }),
            cx,
        );
        // Why the plan cannot be picked yet, said where the choice is.
        let note = (!can_plan).then(|| kit::note_said(Text::ClaudeRoutePlanNeedsCheck, bardo, cx));
        let control = v_flex()
            .min_w_0()
            .gap_1()
            .child(h_flex().child(picker))
            .children(note);
        FormField::new(tr(bardo, Text::ClaudeRouteLabel), control)
            .tip(tr(bardo, Text::ClaudeRouteHint))
            .refused(self.route_said, bardo)
            .hint(FieldHint::always(tr(
                bardo,
                match route {
                    ClaudeRoute::ApiKey => Text::ClaudeRouteKeyHint,
                    ClaudeRoute::Plan => Text::ClaudeRoutePlanHint,
                },
            )))
            .anchor(TourAnchor::Control(Control::ClaudeRoute))
    }

    /// Who writes Bardo's text (#570): Claude, OpenAI or Gemini. Another
    /// provider can be picked once its key is saved.
    fn text_provider_field(&self, cx: &mut Context<Self>) -> FormField {
        let bardo = self.bardo.read(cx);
        let chosen = bardo.ai_choice().text;
        let segments = TextProvider::ALL.map(|option| {
            kit::Segment::from(tr(bardo, Text::TextProviderOption(option))).held_because(
                (option != chosen && !bardo.text_provider_ready(option))
                    .then(|| crate::priced_picker::needs_key(bardo, option.provider())),
            )
        });
        let picker = kit::segmented(
            "text-provider",
            segments,
            TextProvider::ALL
                .iter()
                .position(|option| *option == chosen),
            cx.listener(|this, picked: &usize, _, cx| {
                let Some(provider) = TextProvider::ALL.get(*picked).copied() else {
                    return;
                };
                let set = this.bardo.update(cx, |bardo, cx| {
                    let set = bardo.set_text_provider(provider);
                    cx.notify();
                    set
                });
                this.choice_said = set.err();
                cx.notify();
            }),
            cx,
        );
        FormField::new(tr(bardo, Text::TextProviderLabel), h_flex().child(picker))
            .choice(self.choice_said, bardo)
            .hint(FieldHint::always(tr(
                bardo,
                match chosen {
                    TextProvider::Claude => Text::TextProviderHint,
                    TextProvider::OpenAi | TextProvider::Google => Text::TextProviderOtherHint,
                },
            )))
            .anchor(TourAnchor::Control(Control::TextProvider))
    }

    /// The main model of the chosen text provider, shown for OpenAI and
    /// Gemini (Claude's model is Bardo's own).
    fn text_model_field(&self, cx: &mut Context<Self>) -> Option<FormField> {
        let bardo = self.bardo.read(cx);
        let choice = bardo.ai_choice();
        if !bardo.picks_main_model() {
            return None;
        }
        let models = bardo_app::main_models(choice.text);
        let current = choice.main_model();
        let segments: Vec<kit::Segment> = models
            .iter()
            .map(|model| {
                kit::Segment::from(SharedString::from(bardo_app::model_name(model).to_owned()))
            })
            .collect();
        let picker = kit::segmented(
            "text-model",
            segments,
            models.iter().position(|model| *model == current),
            cx.listener(move |this, picked: &usize, _, cx| {
                let Some(model) = models.get(*picked).copied() else {
                    return;
                };
                let set = this.bardo.update(cx, |bardo, cx| {
                    let set = bardo.set_text_model(model);
                    cx.notify();
                    set
                });
                this.choice_said = set.err();
                cx.notify();
            }),
            cx,
        );
        Some(
            FormField::new(tr(bardo, Text::TextModelLabel), h_flex().child(picker))
                .hint(FieldHint::always(tr(bardo, Text::TextModelHint))),
        )
    }

    /// Who does the AI checks (#787): whoever writes, or a model of its own.
    fn checker_field(&self, cx: &mut Context<Self>) -> FormField {
        let screen = cx.entity().downgrade();
        let bardo = self.bardo.read(cx);
        let chosen = bardo.settings_checker();
        let options = bardo.checker_options();
        let held = bardo
            .checker_held(&chosen, &options)
            .map(|held| held.message());
        let picker = crate::priced_picker::checker_picker(
            bardo,
            "checker",
            options,
            Some(chosen),
            None,
            &bardo.settings_text_model(),
            Rc::new(move |checker, _, cx| {
                let Some(checker) = checker else {
                    return;
                };
                let _ = screen.update(cx, |this, cx| {
                    let set = this.bardo.update(cx, |bardo, cx| {
                        let set = bardo.set_checker(checker);
                        cx.notify();
                        set
                    });
                    this.checker_said = set.err();
                    cx.notify();
                });
            }),
        );
        FormField::new(tr(bardo, Text::CheckerLabel), picker)
            .tip(tr(bardo, Text::CheckerAbout))
            .refused(held.filter(|_| self.checker_said.is_none()), bardo)
            .choice(self.checker_said, bardo)
            .hint(FieldHint::always(tr(bardo, Text::CheckerHint)))
            .anchor(TourAnchor::Control(Control::AiChecks))
    }

    /// Who writes custom scenes (#742): whoever writes the text, or a model
    /// of its own, each with what a scene usually costs.
    fn scene_writing_field(&self, cx: &mut Context<Self>) -> FormField {
        let screen = cx.entity().downgrade();
        let bardo = self.bardo.read(cx);
        let picker = crate::priced_picker::scene_writer_picker(
            bardo,
            "scene-writing",
            bardo.ai_choice().scene_writing.clone(),
            Rc::new(move |model, _, cx| {
                let _ = screen.update(cx, |this, cx| {
                    let set = this.bardo.update(cx, |bardo, cx| {
                        let set = bardo.set_scene_writing(model);
                        cx.notify();
                        set
                    });
                    this.scene_writing_said = set.err();
                    cx.notify();
                });
            }),
        );
        FormField::new(tr(bardo, Text::SceneWritingLabel), picker)
            .choice(self.scene_writing_said, bardo)
            .hint(FieldHint::always(tr(bardo, Text::SceneWritingHint)))
            .anchor(TourAnchor::Control(Control::SceneWriting))
    }

    /// Which of the checker's models looks at the scenes' pictures (#791).
    fn picture_checker_field(&self, cx: &mut Context<Self>) -> FormField {
        let bardo = self.bardo.read(cx);
        let chosen = bardo.picture_review_model();
        let segments = kit::segmented(
            "picture-check-model",
            ReviewModel::ALL.map(|choice| tr(bardo, Text::ReviewModelName(choice))),
            ReviewModel::ALL
                .into_iter()
                .position(|choice| choice == chosen),
            cx.listener(|this, picked: &usize, _, cx| {
                if let Some(choice) = ReviewModel::ALL.get(*picked) {
                    let choice = *choice;
                    let saved = this.bardo.update(cx, |bardo, cx| {
                        let saved = bardo.set_picture_review_model(choice);
                        cx.notify();
                        saved
                    });
                    this.picture_check_error = saved.err().map(|_| Text::ReviewModelNotSaved);
                    cx.notify();
                }
            }),
            cx,
        );
        FormField::new(
            tr(bardo, Text::PictureReviewModelTitle),
            h_flex().flex_wrap().child(segments),
        )
        .info(guide::info(
            bardo,
            "settings-picture-check-model-info",
            tr(bardo, Text::PictureReviewModelHint),
            guide::refs::AI_REVIEWS_PICTURES,
        ))
        .refused(self.picture_check_error, bardo)
        .hint(FieldHint::always(tr(
            bardo,
            Text::PictureReviewModelDescription(chosen),
        )))
        .anchor(TourAnchor::Control(Control::PictureCheckModel))
    }

    /// Who researches on the web (#570): its own setting, unchanged by
    /// the text provider's. Gemini is listed and cannot be picked.
    fn research_provider_field(&self, cx: &mut Context<Self>) -> FormField {
        let bardo = self.bardo.read(cx);
        let chosen = bardo.ai_choice().research;
        let segments = ResearchProvider::ALL.map(|option| {
            kit::Segment::from(tr(bardo, Text::ResearchProviderOption(option)))
                // The line under the field says why it never researches.
                .disabled(option != chosen && !option.offered())
                .held_because(
                    (option != chosen
                        && option.offered()
                        && !bardo.research_provider_ready(option))
                    .then(|| crate::priced_picker::needs_key(bardo, option.provider())),
                )
        });
        let picker = kit::segmented(
            "research-provider",
            segments,
            ResearchProvider::ALL
                .iter()
                .position(|option| *option == chosen),
            cx.listener(|this, picked: &usize, _, cx| {
                let Some(provider) = ResearchProvider::ALL.get(*picked).copied() else {
                    return;
                };
                let set = this.bardo.update(cx, |bardo, cx| {
                    let set = bardo.set_research_provider(provider);
                    cx.notify();
                    set
                });
                this.research_said = set.err();
                cx.notify();
            }),
            cx,
        );
        FormField::new(
            tr(bardo, Text::ResearchProviderLabel),
            h_flex().child(picker),
        )
        .choice(self.research_said, bardo)
        // Why Gemini is never offered stays in sight: a tooltip would hide
        // the reason of a choice that is always gray.
        .hint(FieldHint::always(format!(
            "{} {}",
            bardo.text(Text::ResearchProviderHint),
            bardo.text(Text::ResearchGoogleNotOffered)
        )))
        .anchor(TourAnchor::Control(Control::ResearchProvider))
    }

    /// Who writes down a recording's words (#574): ElevenLabs until the
    /// user picks Google, which needs the Gemini key.
    fn transcription_provider_field(&self, cx: &mut Context<Self>) -> FormField {
        let bardo = self.bardo.read(cx);
        let chosen = bardo.ai_choice().transcription;
        let segments = TranscriptionProvider::ALL.map(|option| {
            kit::Segment::from(tr(bardo, Text::TranscriptionProviderOption(option))).held_because(
                (option != chosen && !bardo.transcription_provider_ready(option))
                    .then(|| crate::priced_picker::needs_key(bardo, option.provider())),
            )
        });
        let picker = kit::segmented(
            "transcription-provider",
            segments,
            TranscriptionProvider::ALL
                .iter()
                .position(|option| *option == chosen),
            cx.listener(|this, picked: &usize, _, cx| {
                let Some(provider) = TranscriptionProvider::ALL.get(*picked).copied() else {
                    return;
                };
                let set = this.bardo.update(cx, |bardo, cx| {
                    let set = bardo.set_transcription_provider(provider);
                    cx.notify();
                    set
                });
                this.transcription_said = set.err();
                cx.notify();
            }),
            cx,
        );
        FormField::new(
            tr(bardo, Text::TranscriptionProviderLabel),
            h_flex().child(picker),
        )
        .choice(self.transcription_said, bardo)
        .hint(FieldHint::always(tr(
            bardo,
            Text::TranscriptionProviderHint,
        )))
        .anchor(TourAnchor::Control(Control::TranscriptionProvider))
    }

    /// The model ElevenLabs' voices read with (#732): Multilingual v2 until
    /// the user picks Eleven v4. Both use the same key.
    fn narration_model_field(&self, cx: &mut Context<Self>) -> FormField {
        let bardo = self.bardo.read(cx);
        let chosen = bardo.ai_choice().narration;
        let segments = NarrationModel::ALL
            .map(|option| kit::Segment::from(tr(bardo, Text::NarrationModelOption(option))));
        let picker = kit::segmented(
            "narration-model",
            segments,
            NarrationModel::ALL
                .iter()
                .position(|option| *option == chosen),
            cx.listener(|this, picked: &usize, _, cx| {
                let Some(model) = NarrationModel::ALL.get(*picked).copied() else {
                    return;
                };
                let set = this.bardo.update(cx, |bardo, cx| {
                    let set = bardo.set_narration_model(model);
                    cx.notify();
                    set
                });
                this.narration_said = set.err();
                cx.notify();
            }),
            cx,
        );
        FormField::new(tr(bardo, Text::NarrationModelLabel), h_flex().child(picker))
            .choice(self.narration_said, bardo)
            .hint(FieldHint::always(tr(
                bardo,
                match chosen {
                    NarrationModel::MultilingualV2 => Text::NarrationModelHint,
                    NarrationModel::V4 => Text::NarrationModelV4Hint,
                },
            )))
            .anchor(TourAnchor::Control(Control::NarrationModel))
    }

    /// Who analyses reference videos' files (#588): Google until the user
    /// picks OpenAI, which needs the OpenAI key. Links stay with Google,
    /// which the hint says.
    fn video_analysis_provider_field(&self, cx: &mut Context<Self>) -> FormField {
        let bardo = self.bardo.read(cx);
        let chosen = bardo.ai_choice().video_analysis;
        let segments = VideoAnalysisProvider::ALL.map(|option| {
            kit::Segment::from(tr(bardo, Text::VideoAnalysisProviderOption(option))).held_because(
                (option != chosen && !bardo.video_analysis_provider_ready(option))
                    .then(|| crate::priced_picker::needs_key(bardo, option.provider())),
            )
        });
        let picker = kit::segmented(
            "video-analysis-provider",
            segments,
            VideoAnalysisProvider::ALL
                .iter()
                .position(|option| *option == chosen),
            cx.listener(|this, picked: &usize, _, cx| {
                let Some(provider) = VideoAnalysisProvider::ALL.get(*picked).copied() else {
                    return;
                };
                let set = this.bardo.update(cx, |bardo, cx| {
                    let set = bardo.set_video_analysis_provider(provider);
                    cx.notify();
                    set
                });
                this.video_analysis_said = set.err();
                cx.notify();
            }),
            cx,
        );
        FormField::new(
            tr(bardo, Text::VideoAnalysisProviderLabel),
            h_flex().child(picker),
        )
        .choice(self.video_analysis_said, bardo)
        .hint(FieldHint::always(tr(
            bardo,
            Text::VideoAnalysisProviderHint,
        )))
        .anchor(TourAnchor::Control(Control::VideoAnalysisProvider))
    }

    /// The model that draws every picture (#573): the catalog's default
    /// until another is picked; a model whose provider has no key is
    /// listed and says which key it needs.
    fn picture_model_field(&self, cx: &mut Context<Self>) -> FormField {
        let screen = cx.entity().downgrade();
        let bardo = self.bardo.read(cx);
        // A saved choice nobody offers shows as itself; the jobs say why
        // they stop.
        let options = bardo.picture_options();
        let current = match bardo.picture_model() {
            Ok(model) | Err(bardo_app::PictureModelError::NotOffered(model)) => Some(model),
            Err(_) => options.first().map(|option| option.model.id.clone()),
        };
        let picker = crate::picture_picker::PicturePicker::new(
            "picture-model",
            options,
            current,
            Rc::new(move |model, _, cx| {
                let Some(model) = model else {
                    return;
                };
                let _ = screen.update(cx, |this, cx| {
                    let set = this.bardo.update(cx, |bardo, cx| {
                        let set = bardo.set_picture_model(&model);
                        cx.notify();
                        set
                    });
                    this.picture_said = set.err();
                    cx.notify();
                });
            }),
        )
        .render(bardo);
        FormField::new(tr(bardo, Text::PictureModelLabel), picker)
            .choice(self.picture_said, bardo)
            .hint(FieldHint::always(tr(bardo, Text::PictureModelHint)))
            .anchor(TourAnchor::Control(Control::PictureModel))
    }

    /// Whether each video can have its own models, or every video is made
    /// with its channel's (#607).
    fn models_per_video_field(&self, cx: &mut Context<Self>) -> FormField {
        let bardo = self.bardo.read(cx);
        let picker = kit::segmented(
            "models-per-video",
            [Text::ModelsPerVideoOn, Text::ModelsPerVideoOff]
                .map(|label| kit::Segment::from(tr(bardo, label))),
            Some(usize::from(!bardo.models_per_video())),
            cx.listener(|this, picked: &usize, _, cx| {
                let on = *picked == 0;
                let set = this.bardo.update(cx, |bardo, cx| {
                    let set = bardo.set_models_per_video(on);
                    cx.notify();
                    set
                });
                this.per_video_said = set.err();
                cx.notify();
            }),
            cx,
        );
        FormField::new(tr(bardo, Text::ModelsPerVideoLabel), h_flex().child(picker))
            .choice(self.per_video_said, bardo)
            .hint(FieldHint::always(tr(
                bardo,
                if bardo.models_per_video() {
                    Text::ModelsPerVideoHint
                } else {
                    Text::ModelsPerVideoOffHint
                },
            )))
            .anchor(TourAnchor::Control(Control::ModelsPerVideo))
    }

    /// When the other Claude route takes over a request the first one
    /// refused (#549): one switch for each direction, both off until the
    /// user turns them on.
    fn claude_switches_field(&self, cx: &mut Context<Self>) -> FormField {
        let bardo = self.bardo.read(cx);
        let switches = bardo.claude_switches();
        let switch = |id: &'static str, label: Text, on: bool, to_key: bool| {
            kit::checkbox(id, tr(bardo, label), on).on_click(cx.listener(
                move |this, checked: &bool, _, cx| {
                    let on = *checked;
                    let set = this.bardo.update(cx, |bardo, cx| {
                        let mut switches = bardo.claude_switches();
                        if to_key {
                            switches.to_key = on;
                        } else {
                            switches.to_plan = on;
                        }
                        let set = bardo.set_claude_switches(switches);
                        cx.notify();
                        set
                    });
                    this.switches_said = set.err().map(|error| error.message());
                    cx.notify();
                },
            ))
        };
        let control = v_flex()
            .min_w_0()
            .gap_2()
            .child(switch(
                "claude-switch-to-plan",
                Text::ClaudeSwitchToPlan,
                switches.to_plan,
                false,
            ))
            .child(switch(
                "claude-switch-to-key",
                Text::ClaudeSwitchToKey,
                switches.to_key,
                true,
            ));
        FormField::new(tr(bardo, Text::ClaudeSwitchesLabel), control)
            .tip(tr(bardo, Text::ClaudeSwitchesAbout))
            .refused(self.switches_said, bardo)
            .hint(FieldHint::always(tr(bardo, Text::ClaudeSwitchesHint)))
            .wide()
    }

    /// The OpenAI route and its switches (#572), drawn only in a build
    /// that offers the ChatGPT plan (`CHATGPT_PLAN_ROUTE_ON`): which way
    /// OpenAI's text goes first, and when the other route takes a refused
    /// request.
    fn openai_route_fields(&self, cx: &mut Context<Self>) -> Vec<FormField> {
        let bardo = self.bardo.read(cx);
        let Some(view) = bardo.openai_route() else {
            return Vec::new();
        };
        let can_plan = view.plan_ready || view.first == ClaudeRoute::Plan;
        let segments = ClaudeRoute::ALL.map(|option| {
            kit::Segment::from(tr(bardo, Text::OpenAiRouteOption(option)))
                .disabled(option == ClaudeRoute::Plan && !can_plan)
        });
        let picker = kit::segmented(
            "openai-route",
            segments,
            ClaudeRoute::ALL
                .iter()
                .position(|option| *option == view.first),
            cx.listener(|this, picked: &usize, _, cx| {
                let Some(first) = ClaudeRoute::ALL.get(*picked).copied() else {
                    return;
                };
                let set = this.bardo.update(cx, |bardo, cx| {
                    let set = bardo.set_openai_route(first);
                    cx.notify();
                    set
                });
                this.openai_route_said = set.err().map(|error| error.message());
                cx.notify();
            }),
            cx,
        );
        // Why the plan cannot be picked, or (picked, then its sign-in
        // asked to be made again) why its jobs fail until it is.
        let note =
            (!view.plan_ready).then(|| kit::note_said(Text::OpenAiRoutePlanNeedsSignIn, bardo, cx));
        let route = v_flex()
            .min_w_0()
            .gap_1()
            .child(h_flex().child(picker))
            .children(note);
        let switch = |id: &'static str, label: Text, on: bool, to_key: bool| {
            kit::checkbox(id, tr(bardo, label), on).on_click(cx.listener(
                move |this, checked: &bool, _, cx| {
                    let on = *checked;
                    let set = this.bardo.update(cx, |bardo, cx| {
                        let Some(view) = bardo.openai_route() else {
                            return Ok(());
                        };
                        let mut switches = view.switches;
                        if to_key {
                            switches.to_key = on;
                        } else {
                            switches.to_plan = on;
                        }
                        let set = bardo.set_openai_switches(switches);
                        cx.notify();
                        set
                    });
                    this.openai_switches_said = set.err().map(|error| error.message());
                    cx.notify();
                },
            ))
        };
        let switches = v_flex()
            .min_w_0()
            .gap_2()
            .child(switch(
                "openai-switch-to-plan",
                Text::OpenAiSwitchToPlan,
                view.switches.to_plan,
                false,
            ))
            .child(switch(
                "openai-switch-to-key",
                Text::OpenAiSwitchToKey,
                view.switches.to_key,
                true,
            ));
        vec![
            FormField::new(tr(bardo, Text::OpenAiRouteLabel), route)
                .tip(tr(bardo, Text::OpenAiRouteHint))
                .refused(self.openai_route_said, bardo)
                .hint(FieldHint::always(tr(
                    bardo,
                    match view.first {
                        ClaudeRoute::ApiKey => Text::OpenAiRouteKeyHint,
                        ClaudeRoute::Plan => Text::OpenAiRoutePlanHint,
                    },
                )))
                .anchor(TourAnchor::Control(Control::OpenAiRoute)),
            FormField::new(tr(bardo, Text::ClaudeSwitchesLabel), switches)
                .tip(tr(bardo, Text::ClaudeSwitchesAbout))
                .refused(self.openai_switches_said, bardo)
                .hint(FieldHint::always(tr(bardo, Text::ClaudeSwitchesHint)))
                .wide(),
        ]
    }

    /// The Google route and its switches (#578), under the Google AI
    /// plan's card: which way Google's text goes first, and when the other
    /// route takes a refused request.
    fn google_route_fields(&self, cx: &mut Context<Self>) -> Vec<FormField> {
        let bardo = self.bardo.read(cx);
        let view = bardo.google_route();
        let can_plan = view.plan_ready || view.first == ClaudeRoute::Plan;
        let segments = ClaudeRoute::ALL.map(|option| {
            kit::Segment::from(tr(bardo, Text::GoogleRouteOption(option)))
                .disabled(option == ClaudeRoute::Plan && !can_plan)
        });
        let picker = kit::segmented(
            "google-route",
            segments,
            ClaudeRoute::ALL
                .iter()
                .position(|option| *option == view.first),
            cx.listener(|this, picked: &usize, _, cx| {
                let Some(first) = ClaudeRoute::ALL.get(*picked).copied() else {
                    return;
                };
                let set = this.bardo.update(cx, |bardo, cx| {
                    let set = bardo.set_google_route(first);
                    cx.notify();
                    set
                });
                this.google_route_said = set.err().map(|error| error.message());
                cx.notify();
            }),
            cx,
        );
        // Why the plan cannot be picked, or (picked, then unready) why its
        // jobs are checked again before they run.
        let note =
            (!view.plan_ready).then(|| kit::note_said(Text::GoogleRoutePlanNotReady, bardo, cx));
        let route = v_flex()
            .min_w_0()
            .gap_1()
            .child(h_flex().child(picker))
            .children(note);
        let switch = |id: &'static str, label: Text, on: bool, to_key: bool| {
            kit::checkbox(id, tr(bardo, label), on).on_click(cx.listener(
                move |this, checked: &bool, _, cx| {
                    let on = *checked;
                    let set = this.bardo.update(cx, |bardo, cx| {
                        let mut switches = bardo.google_route().switches;
                        if to_key {
                            switches.to_key = on;
                        } else {
                            switches.to_plan = on;
                        }
                        let set = bardo.set_google_switches(switches);
                        cx.notify();
                        set
                    });
                    this.google_switches_said = set.err().map(|error| error.message());
                    cx.notify();
                },
            ))
        };
        let switches = v_flex()
            .min_w_0()
            .gap_2()
            .child(switch(
                "google-switch-to-plan",
                Text::GoogleSwitchToPlan,
                view.switches.to_plan,
                false,
            ))
            .child(switch(
                "google-switch-to-key",
                Text::GoogleSwitchToKey,
                view.switches.to_key,
                true,
            ));
        vec![
            FormField::new(tr(bardo, Text::GoogleRouteLabel), route)
                .tip(tr(bardo, Text::GoogleRouteHint))
                .refused(self.google_route_said, bardo)
                .hint(FieldHint::always(tr(
                    bardo,
                    match view.first {
                        ClaudeRoute::ApiKey => Text::GoogleRouteKeyHint,
                        ClaudeRoute::Plan => Text::GoogleRoutePlanHint,
                    },
                )))
                .anchor(TourAnchor::Control(Control::GoogleRoute)),
            FormField::new(tr(bardo, Text::ClaudeSwitchesLabel), switches)
                .tip(tr(bardo, Text::ClaudeSwitchesAbout))
                .refused(self.google_switches_said, bardo)
                .hint(FieldHint::always(tr(bardo, Text::ClaudeSwitchesHint)))
                .wide(),
        ]
    }

    /// Settings › Who does the work: which provider or model does each
    /// part of the AI work, and which of a key and a plan pays for it.
    fn render_work(&self, cx: &mut Context<Self>) -> AnyElement {
        let engine = {
            let bardo = self.bardo.read(cx);
            FormField::new(
                tr(bardo, Text::DecisionEngineLabel),
                kit::select(&self.decision_engine),
            )
            .refused(self.engine_error, bardo)
            .hint(guide::hint(
                bardo,
                tr(bardo, Text::DecisionEngineHint),
                guide::refs::DECISION_ENGINE,
                true,
            ))
            .anchor(TourAnchor::Control(Control::DecisionEngine))
        };
        let limit = {
            let bardo = self.bardo.read(cx);
            FormField::new(
                tr(bardo, Text::SettingsAnalysisLimit),
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().w_20().child(kit::input(&self.analysis_limit)))
                    .child(
                        div()
                            .text_body()
                            .text_color(look(cx).tokens.text2)
                            .child(tr(bardo, Text::SettingsAnalysisLimitMinutes)),
                    ),
            )
            .tip(tr(bardo, Text::SettingsAnalysisLimitAbout))
            .refused(self.limit_error, bardo)
            .hint(FieldHint::always(tr(
                bardo,
                Text::SettingsAnalysisLimitHint,
            )))
            .anchor(TourAnchor::Control(Control::AnalysisLimit))
        };
        let named = |text: Text, cx: &App| FormGroup::new(tr(self.bardo.read(cx), text));
        let mut writing = named(Text::WorkGroupWriting, cx)
            .more(guide::more(self.bardo.read(cx), guide::refs::TEXT_PROVIDER))
            .field(self.text_provider_field(cx));
        if let Some(model) = self.text_model_field(cx) {
            writing = writing.field(model);
        }
        let writing = writing
            .field(self.checker_field(cx))
            .field(self.picture_checker_field(cx))
            .field(self.scene_writing_field(cx));
        let research = named(Text::WorkGroupResearch, cx)
            .field(self.research_provider_field(cx))
            .field(engine);
        let pictures = named(Text::WorkGroupPictures, cx)
            .field(self.picture_model_field(cx))
            .field(self.models_per_video_field(cx));
        let recordings = named(Text::WorkGroupRecordings, cx)
            .field(self.transcription_provider_field(cx))
            .field(self.narration_model_field(cx))
            .field(self.video_analysis_provider_field(cx))
            .field(limit);
        let mut routes = named(Text::WorkGroupRoutes, cx)
            .more(guide::more(self.bardo.read(cx), guide::refs::AI_ROUTES))
            .field(self.claude_route_field(cx))
            .field(self.claude_switches_field(cx))
            .fields(self.google_route_fields(cx));
        let openai = self.openai_route_fields(cx);
        if !openai.is_empty() {
            routes = routes.fields(openai);
        }
        self.tab_form_split(vec![writing, research, pictures, recordings, routes], 3, cx)
    }

    /// A tab as a form (#551): its groups, in the columns the page has
    /// room for.
    fn tab_form(&self, groups: Vec<FormGroup>, cx: &App) -> AnyElement {
        kit::form(
            Form {
                heading: None,
                notices: Vec::new(),
                groups,
            },
            layout::page_form_columns(cx),
            Some(&self.scroll),
            cx,
        )
        .into_any_element()
    }

    /// A tab as a form whose groups from `second` on go in a second column
    /// where the window has room for two (#901). One of [`splits`].
    fn tab_form_split(&self, groups: Vec<FormGroup>, second: usize, cx: &App) -> AnyElement {
        layout::place_form(groups, second, Some(&self.scroll), cx)
    }

    fn render_tab(
        &self,
        tab: SettingsTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match tab {
            SettingsTab::Keys => self.render_keys(window, cx),
            SettingsTab::Work => self.render_work(cx),
            SettingsTab::Language => self.render_language(cx),
            SettingsTab::Networks => self.render_networks(cx),
            SettingsTab::Publishing => self.render_publishing(cx),
            SettingsTab::Appearance => self.render_appearance(window, cx),
            SettingsTab::Metrics => self.render_metrics(cx),
            SettingsTab::Dossier => self.render_dossier(cx),
            SettingsTab::Checks => self.render_checks(cx),
            SettingsTab::MediaBanks => self.media_banks.clone().into_any_element(),
            SettingsTab::MotionGuides => self.render_motion_guides(cx),
            SettingsTab::CustomScenes => self.render_custom_scenes(cx),
            SettingsTab::ThreeD => self.render_three_d(cx),
            SettingsTab::Storage => self.storage.clone().into_any_element(),
            SettingsTab::Project => self.project_keys.clone().into_any_element(),
            SettingsTab::Backup => self.backup.clone().into_any_element(),
            SettingsTab::About => self.render_about(cx),
        }
    }

    /// A key's or an app's Step by step, which opens its setup screen.
    fn setup_button(
        &self,
        id: impl Into<ElementId>,
        target: SetupTarget,
        cx: &mut Context<Self>,
    ) -> Button {
        kit::button_with_icon(
            id,
            Lucide::BookOpen,
            tr(self.bardo.read(cx), Text::SetupStepByStep),
            kit::Rank::Quiet,
        )
        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.open_setup(target, cx)))
    }

    /// The setup screen: back to the tab, the guide's steps for getting
    /// the key or registering the app, and the fields to paste into.
    fn render_setup(&self, target: SetupTarget, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let tokens = look(cx).tokens;
        let language = bardo.ui_language();
        let (page, section_ids) = target.steps();
        let (title, tab_name) = match target {
            SetupTarget::Key(provider) => (
                bardo.text_with(
                    Text::SetupTitle,
                    &[("name", &bardo.text(Text::ProviderName(provider)))],
                ),
                tr(bardo, Text::SettingsKeysTab),
            ),
            SetupTarget::App(network) => (
                bardo.text_with(
                    Text::SetupTitle,
                    &[("name", &bardo.text(Text::AppCredentialsName(network)))],
                ),
                tr(bardo, Text::SettingsNetworksTab),
            ),
            SetupTarget::Audit(network) => (
                bardo.text_with(
                    Text::SetupAuditTitle,
                    &[("network", &bardo.text(Text::NetworkName(network)))],
                ),
                tr(bardo, Text::SettingsNetworksTab),
            ),
        };
        let steps = bardo.guide().setup(target);
        let back = kit::line_start(
            kit::button_with_icon(
                "setup-back",
                IconName::ChevronLeft,
                SharedString::from(bardo.text_with(Text::SetupBack, &[("tab", &tab_name)])),
                kit::Rank::Quiet,
            )
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.close_setup(cx))),
        );
        let first_section = section_ids.first().copied();
        let in_guide = first_section.map(|section| {
            kit::button_with_icon(
                "setup-in-guide",
                Lucide::BookOpen,
                tr(bardo, Text::SetupOpenInGuide),
                kit::Rank::Quiet,
            )
            .on_click(move |_, window, cx| {
                guide::open_section(GuideRef { page, section }, window, cx)
            })
        });
        let this = cx.entity().downgrade();
        let copy = steps
            .as_ref()
            .and_then(|steps| steps.copy_block())
            .map(|block| {
                let copy = kit::button_with_icon(
                    "setup-copy",
                    Lucide::Copy,
                    tr(bardo, Text::SetupCopyBlock),
                    kit::Rank::Secondary,
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.copy_block(block.clone(), cx)
                }));
                h_flex()
                    .flex_wrap()
                    .items_center()
                    .gap_3()
                    .child(copy)
                    .when(self.copied, |row| {
                        row.child(kit::notice(Tone::Success, tr(bardo, Text::SetupCopied), cx))
                    })
            });
        let sections = steps.map(|steps| steps.sections).unwrap_or_default();
        // One section is the key's own: its heading would repeat the title.
        let headed = sections.len() > 1;
        let sections = sections.into_iter().map(|section| {
            let this = this.clone();
            let body = TextView::markdown(
                ElementId::Name(format!("setup-{language}-{page}-{}", section.id).into()),
                section.body,
            )
            .selectable(true)
            .style(TextViewStyle::default().paragraph_gap(rems(0.75)))
            .on_link_click(move |url, _, _, cx| {
                let url = url.to_string();
                let _ = this.update(cx, |this, cx| this.follow_setup_link(&url, page, cx));
            });
            v_flex()
                .w_full()
                .gap(kit::scaled(6.))
                .when(headed, |column| {
                    column.child(div().text_heading().font_semibold().child(section.title))
                })
                // List items are indented but wrap at the full width; the
                // padding keeps their line ends from being cut off.
                .child(div().w_full().pr(kit::scaled(40.)).child(body))
        });
        let fields = match target {
            SetupTarget::Key(provider) => self
                .bardo
                .read(cx)
                .provider_keys()
                .into_iter()
                .find(|status| status.provider == provider)
                .map(|status| {
                    let field = self.key_field(status, false, false, true, cx);
                    kit::form_field(field, (0, 0), Some(&self.scroll), cx).into_any_element()
                }),
            SetupTarget::App(network) => self
                .bardo
                .read(cx)
                .app_credentials()
                .into_iter()
                .find(|status| status.network == network)
                .map(|status| {
                    let group = self.credentials_group(status, false, true, cx);
                    kit::form_group(
                        group,
                        0,
                        layout::page_form_columns(cx),
                        Some(&self.scroll),
                        cx,
                    )
                }),
            // Nothing to paste: the audit happens on the network's site.
            SetupTarget::Audit(_) => None,
        };
        let bardo = self.bardo.read(cx);
        v_flex()
            .w_full()
            .max_w(kit::scaled(820.))
            .gap_4()
            .child(
                h_flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(back)
                    .child(div().flex_1())
                    .children(in_guide),
            )
            .child(
                div()
                    .text_heading()
                    .font_semibold()
                    .text_color(tokens.text)
                    .child(SharedString::from(title)),
            )
            .child(v_flex().w_full().gap_4().text_body().children(sections))
            .children(copy)
            .when(target.has_card(), |screen| {
                screen.child(kit::section_heading(tr(bardo, Text::SetupPasteHere)))
            })
            .children(fields)
            .into_any_element()
    }

    /// Settings › Appearance, in the order of the interface styles spec:
    /// the interface style; the mode and the theme for light and for
    /// dark; the accent; the density; the sidebar; the scenes view; the
    /// start screen; the chat placement.
    fn render_appearance(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        // One card per interface style, however many there are.
        let styles = {
            let this = this.clone();
            let on_pick: appearance_choices::OnPick<UiStyle> = Rc::new(move |style, _, cx| {
                let _ = this.update(cx, |this, cx| this.set_style(style, cx));
            });
            appearance_choices::style_cards(
                &self.bardo,
                appearance_choices::CardFor::Settings,
                on_pick,
                window,
                cx,
            )
        };
        let preference = self.bardo.read(cx).ui_theme();
        // The themes of each mode, as cards in their own colors: the one
        // of each slot is chosen, whichever mode shows.
        let mut theme_cards = |mode: ThemeMode, cx: &mut Context<Self>| -> Vec<AnyElement> {
            let themes: Vec<UiTheme> = UiTheme::of_mode(mode).collect();
            let count = themes.len();
            themes
                .into_iter()
                .enumerate()
                .map(|(ix, theme)| {
                    let chosen = preference.of_mode(mode) == theme;
                    let card = self.theme_card(theme, chosen, window, cx);
                    kit::in_group(card.w_full(), ix, count)
                        .flex_1()
                        .min_w_0()
                        .into_any_element()
                })
                .collect()
        };
        let light_cards = theme_cards(ThemeMode::Light, cx);
        let dark_cards = theme_cards(ThemeMode::Dark, cx);
        let accent_control = {
            let this = this.clone();
            let on_pick: appearance_choices::OnPick<Accent> = Rc::new(move |accent, window, cx| {
                let _ = this.update(cx, |this, cx| this.set_accent(accent, window, cx));
            });
            appearance_choices::accent_control(&self.bardo, "accent", on_pick, window, cx)
        };
        let system = appearance::system_mode(window);
        let bardo = self.bardo.read(cx);

        let style_group = FormGroup::new(tr(bardo, Text::AppearanceStyle))
            .more(guide::more(bardo, guide::refs::SETTINGS_INTERFACE_STYLE))
            .body(styles)
            .anchor(TourAnchor::Control(Control::AppearanceStyle));

        // The segments of a choice; what the chosen one does is the
        // field's hint, and what the setting is, its label's tooltip.
        let row = |segments: gpui_kit::Div| h_flex().flex_wrap().child(segments);
        // Which of the two themes shows, and what Windows is in now when
        // it is Windows that says.
        let mode_says = tr(bardo, Text::ModeChoiceDescription(preference.mode));
        let mode_says = match preference.mode {
            ModeChoice::System => {
                format!("{mode_says} {}", bardo.text(Text::ModeOfSystem(system))).into()
            }
            ModeChoice::Light | ModeChoice::Dark => mode_says,
        };
        let mode_field = FormField::new(
            tr(bardo, Text::AppearanceMode),
            row(kit::segmented(
                "theme-mode",
                ModeChoice::ALL.map(|mode| tr(bardo, Text::ModeChoiceName(mode))),
                ModeChoice::ALL
                    .into_iter()
                    .position(|mode| mode == preference.mode),
                cx.listener(|this, picked: &usize, window, cx| {
                    if let Some(mode) = ModeChoice::ALL.get(*picked) {
                        this.set_mode(*mode, window, cx);
                    }
                }),
                cx,
            )),
        )
        .tip(tr(bardo, Text::AppearanceModeHint))
        .hint(FieldHint::always(mode_says))
        .wide()
        .anchor(TourAnchor::Control(Control::AppearanceFollow));
        // Every row has as many places as the first, so a card is as wide
        // in a row it does not fill, and as tall as one whose name wraps.
        let cards = |cards: Vec<AnyElement>| {
            let across = layout::page_cards_in_row(THEME_GAP, cards.len(), cx);
            let mut cards = cards.into_iter().peekable();
            let mut rows = v_flex().w_full().min_w_0().gap(kit::scaled(THEME_GAP));
            while cards.peek().is_some() {
                rows = rows.child(
                    h_flex()
                        .w_full()
                        .items_stretch()
                        .min_w_0()
                        .gap(kit::scaled(THEME_GAP))
                        .children((0..across).map(|_| {
                            h_flex()
                                .items_stretch()
                                .flex_1()
                                .min_w_0()
                                .max_w(kit::scaled(THEME_AT_MOST))
                                .children(cards.next())
                        })),
                );
            }
            rows
        };
        // The control itself says what no theme or project leaves to say,
        // and names a color picked by hand.
        let accent_says = match bardo.ui_accent() {
            _ if look(cx).theme.family() != ThemeFamily::Base => None,
            Accent::Automatic => Some(Text::AppearanceAccentAutomaticSays),
            Accent::Project if bardo.open_project_color().is_some() => {
                Some(Text::AppearanceAccentProjectSays)
            }
            Accent::Project | Accent::Color(_) => None,
        };
        let theme_group = FormGroup::new(tr(bardo, Text::AppearanceTheme))
            .more(guide::more(bardo, guide::refs::SETTINGS_FOLLOW))
            .field(mode_field)
            // One theme per mode, the light ones over the dark ones.
            .field(
                FormField::unlabeled(
                    v_flex()
                        .w_full()
                        .gap_3()
                        .child(
                            kit::field(
                                tr(bardo, Text::AppearanceLight),
                                None,
                                cards(light_cards).into_any_element(),
                                None,
                            )
                            .w_full(),
                        )
                        .child(
                            kit::field(
                                tr(bardo, Text::AppearanceDark),
                                None,
                                cards(dark_cards).into_any_element(),
                                None,
                            )
                            .w_full(),
                        ),
                )
                .wide()
                .anchor(TourAnchor::Control(Control::AppearanceTheme)),
            )
            .field(
                FormField::new(tr(bardo, Text::AppearanceAccent), accent_control)
                    .tip(tr(bardo, Text::AppearanceAccentHint))
                    .hint(accent_says.map(|says| FieldHint::always(tr(bardo, says))))
                    .wide()
                    .anchor(TourAnchor::Control(Control::AppearanceAccent)),
            );

        // How much fits on screen, and how the sidebar shows.
        let density = bardo.ui_density();
        let density_field = FormField::new(
            tr(bardo, Text::AppearanceDensity),
            h_flex().flex_wrap().child(kit::segmented(
                "density",
                Density::ALL.map(|choice| tr(bardo, Text::DensityName(choice))),
                Density::ALL
                    .into_iter()
                    .position(|choice| choice == density),
                cx.listener(|this, picked: &usize, window, cx| {
                    if let Some(choice) = Density::ALL.get(*picked) {
                        this.set_density(*choice, window, cx);
                    }
                }),
                cx,
            )),
        )
        .tip(tr(bardo, Text::AppearanceDensityHint))
        .hint(FieldHint::always(tr(
            bardo,
            match density {
                Density::Compact => Text::DensityCompactSays,
                Density::Comfortable => Text::DensityComfortableSays,
                Density::Spacious => Text::DensitySpaciousSays,
            },
        )))
        .wide()
        .anchor(TourAnchor::Control(Control::AppearanceDensity));
        // How large type and spacing are drawn; under it, what shows
        // while the window is too small for the choice (#408).
        let size = bardo.ui_size();
        let size_shown = crate::appearance::look(cx).size_shown;
        let sizes = kit::segmented(
            "interface-size",
            InterfaceSize::ALL.map(|choice| tr(bardo, Text::InterfaceSizeName(choice))),
            InterfaceSize::ALL
                .into_iter()
                .position(|choice| choice == size),
            cx.listener(|this, picked: &usize, window, cx| {
                if let Some(choice) = InterfaceSize::ALL.get(*picked) {
                    this.set_size(*choice, window, cx);
                }
            }),
            cx,
        );
        let size_says = if size_shown == size {
            tr(bardo, Text::AppearanceSizeHint)
        } else {
            SharedString::from(bardo.text_with(
                Text::AppearanceSizeGivesWay,
                &[
                    ("chosen", &bardo.text(Text::InterfaceSizeName(size))),
                    ("shown", &bardo.text(Text::InterfaceSizeName(size_shown))),
                ],
            ))
        };
        let size_field = FormField::new(tr(bardo, Text::AppearanceSize), row(sizes))
            .tip(tr(bardo, Text::AppearanceSizeAbout))
            .hint(FieldHint::always(size_says))
            .wide()
            .anchor(TourAnchor::Control(Control::AppearanceSize));
        let sidebar = bardo.ui_sidebar();
        let sidebar_field = FormField::new(
            tr(bardo, Text::AppearanceSidebar),
            row(kit::segmented(
                "sidebar-mode",
                SidebarMode::ALL.map(|choice| tr(bardo, Text::SidebarModeName(choice))),
                SidebarMode::ALL
                    .into_iter()
                    .position(|choice| choice == sidebar),
                cx.listener(|this, picked: &usize, _, cx| {
                    if let Some(choice) = SidebarMode::ALL.get(*picked) {
                        this.set_sidebar(*choice, cx);
                    }
                }),
                cx,
            )),
        )
        .tip(tr(bardo, Text::AppearanceSidebarHint))
        .hint(FieldHint::always(tr(
            bardo,
            Text::SidebarModeDescription(sidebar),
        )))
        .wide()
        .anchor(TourAnchor::Control(Control::AppearanceSidebar));
        let room_group = FormGroup::new(tr(bardo, Text::FormGroupRoom))
            .more(guide::more(bardo, guide::refs::SETTINGS_DENSITY))
            .field(density_field)
            .field(size_field)
            .field(sidebar_field);

        // What Bardo opens on.
        let start = bardo.start_screen();
        let start_field = FormField::new(
            tr(bardo, Text::AppearanceStartScreen),
            row(kit::segmented(
                "start-screen",
                StartScreen::ALL.map(|choice| tr(bardo, Text::StartScreenName(choice))),
                StartScreen::ALL
                    .into_iter()
                    .position(|choice| choice == start),
                cx.listener(|this, picked: &usize, _, cx| {
                    if let Some(choice) = StartScreen::ALL.get(*picked) {
                        this.set_start_screen(*choice, cx);
                    }
                }),
                cx,
            )),
        )
        .tip(tr(bardo, Text::AppearanceStartScreenHint))
        .hint(FieldHint::always(tr(
            bardo,
            Text::StartScreenDescription(start),
        )))
        .wide()
        .anchor(TourAnchor::Control(Control::AppearanceStartScreen));

        // How a video's scenes are shown: the choice, and what it shows.
        let scenes_view = bardo.scenes_view();
        let scenes_says = tr(bardo, Text::ScenesViewDescription(scenes_view));
        // The style's own view says which one that is now.
        let scenes_says = match scenes_view {
            ScenesView::Style => format!(
                "{scenes_says} {}",
                bardo.text(Text::ScenesViewOfStyle(bardo.scenes_form()))
            )
            .into(),
            _ => scenes_says,
        };
        let scenes_field = FormField::new(
            tr(bardo, Text::AppearanceScenesView),
            row(kit::segmented(
                "scenes-view",
                ScenesView::ALL
                    .iter()
                    .map(|choice| tr(bardo, Text::ScenesViewName(*choice))),
                ScenesView::ALL
                    .iter()
                    .position(|choice| *choice == scenes_view),
                cx.listener(|this, picked: &usize, _, cx| {
                    if let Some(choice) = ScenesView::ALL.get(*picked) {
                        this.set_scenes_view(*choice, cx);
                    }
                }),
                cx,
            )),
        )
        .tip(tr(bardo, Text::AppearanceScenesViewHint))
        .hint(FieldHint::always(scenes_says))
        // Three choices in a row: the whole row, in every language.
        .wide()
        .anchor(TourAnchor::Control(Control::AppearanceScenesView));
        // Where the scene chat opens (#371): the choice, and what it does.
        let placement = bardo.chat_placement();
        let chat_field = FormField::new(
            tr(bardo, Text::AppearanceChatPlacement),
            row(kit::segmented(
                "chat-placement",
                ChatPlacement::ALL.map(|choice| tr(bardo, Text::ChatPlacementName(choice))),
                ChatPlacement::ALL
                    .into_iter()
                    .position(|choice| choice == placement),
                cx.listener(|this, picked: &usize, _, cx| {
                    if let Some(choice) = ChatPlacement::ALL.get(*picked) {
                        this.set_chat_placement(*choice, cx);
                    }
                }),
                cx,
            )),
        )
        .tip(tr(bardo, Text::AppearanceChatPlacementHint))
        .hint(FieldHint::always(tr(
            bardo,
            Text::ChatPlacementDescription(placement),
        )))
        .wide()
        .anchor(TourAnchor::Control(Control::AppearanceChatPlacement));

        let working_group = FormGroup::new(tr(bardo, Text::FormGroupScenesChat))
            .more(guide::more(bardo, guide::refs::SETTINGS_SCENES_VIEW))
            .field(scenes_field)
            .field(start_field)
            .field(chat_field);
        let form = self.tab_form_split(
            vec![style_group, theme_group, room_group, working_group],
            2,
            cx,
        );
        v_flex()
            .gap_3()
            .children(
                self.appearance_error
                    .map(|error| kit::said(Tone::Danger, error, bardo, cx)),
            )
            .child(form)
            .into_any_element()
    }

    /// Settings › Language and help: Bardo's own language, which model
    /// answers Ask Bardo, and whether new screens offer their tour.
    fn render_language(&self, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let row = |segments: gpui_kit::Div| h_flex().flex_wrap().child(segments);
        let current_language = bardo.ui_language();
        let language_switch = kit::segmented(
            "ui-language",
            UiLanguage::ALL.map(|language| tr(bardo, Text::LanguageName(language))),
            UiLanguage::ALL
                .into_iter()
                .position(|language| language == current_language),
            cx.listener(|this, picked: &usize, _, cx| {
                if let Some(language) = UiLanguage::ALL.get(*picked) {
                    this.set_language(*language, cx);
                }
            }),
            cx,
        );

        let language_field = FormField::new(
            tr(bardo, Text::UiLanguageLabel),
            h_flex().flex_wrap().child(language_switch),
        )
        .anchor(TourAnchor::Control(Control::AppearanceLanguage));
        let tours_field = FormField::new(
            tr(bardo, Text::ToursSettingTitle),
            kit::checkbox(
                "offer-screen-tours",
                tr(bardo, Text::ToursSettingOffer),
                bardo.offers_screen_tours(),
            )
            .on_click(cx.listener(|this, checked: &bool, _, cx| {
                this.set_offer_tours(*checked, cx);
            })),
        )
        .tip(tr(bardo, Text::ToursSettingAbout))
        .hint(guide::hint(
            bardo,
            tr(
                bardo,
                if bardo.offers_screen_tours() {
                    Text::ToursSettingHint
                } else {
                    Text::ToursSettingOffHint
                },
            ),
            guide::refs::LANGUAGE_TOURS,
            true,
        ))
        .anchor(TourAnchor::Control(Control::AppearanceTours));
        // Which model answers Ask Bardo (#422): the choice, and what it
        // costs.
        let help_model = bardo.help_model();
        let help_field = FormField::new(
            tr(bardo, Text::HelpModelTitle),
            row(kit::segmented(
                "help-model",
                HelpModel::ALL.map(|choice| tr(bardo, Text::HelpModelName(choice))),
                HelpModel::ALL
                    .into_iter()
                    .position(|choice| choice == help_model),
                cx.listener(|this, picked: &usize, _, cx| {
                    if let Some(choice) = HelpModel::ALL.get(*picked) {
                        this.set_help_model(*choice, cx);
                    }
                }),
                cx,
            )),
        )
        .hint(FieldHint::always(SharedString::from(bardo.text_with(
            Text::HelpModelDescription(help_model),
            &[("model", &bardo.help_quick_model())],
        ))))
        // What each question costs: the mark stays.
        .info(guide::info(
            bardo,
            "help-model-info",
            tr(bardo, Text::HelpModelHint),
            guide::refs::LANGUAGE_HELP_MODEL,
        ))
        .wide()
        .anchor(TourAnchor::Control(Control::AppearanceHelpModel));
        let form = self.tab_form(
            vec![
                FormGroup::unnamed()
                    .field(language_field)
                    .field(help_field)
                    .field(tours_field),
            ],
            cx,
        );
        v_flex()
            .gap_3()
            .children(
                self.appearance_error
                    .map(|error| kit::said(Tone::Danger, error, bardo, cx)),
            )
            .child(form)
            .into_any_element()
    }

    /// Settings › Publishing: the background agent, whether it runs, and
    /// what it sends.
    fn render_publishing(&self, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let working = self.agent_work.is_some();
        let status = bardo.background_agent();
        let (tone, label) = match status {
            AgentStatus::Off => (Tone::Neutral, Text::AgentStatusOff),
            AgentStatus::Running => (Tone::Success, Text::AgentStatusRunning),
            AgentStatus::NotRunning => (Tone::Warning, Text::AgentStatusNotRunning),
        };
        let switch = FormField::unlabeled(
            kit::checkbox(
                "background-agent",
                tr(bardo, Text::AgentSwitch),
                status != AgentStatus::Off,
            )
            .disabled(working)
            .on_click(cx.listener(|this, checked: &bool, _, cx| {
                this.set_background_agent(*checked, cx);
            })),
        )
        .refused(self.agent_error, bardo)
        .hint(FieldHint::always(tr(bardo, Text::AgentExplanation)))
        .wide()
        .anchor(TourAnchor::Control(Control::AgentSwitch));
        let state = if working {
            kit::notice(Tone::Info, tr(bardo, Text::AgentWorking), cx)
        } else {
            kit::said(tone, label, bardo, cx)
        };
        let status_field = FormField::unlabeled(
            h_flex()
                .flex_wrap()
                .gap_3()
                .items_center()
                .child(state)
                .when(status == AgentStatus::NotRunning && !working, |row| {
                    row.child(
                        kit::button(
                            "start-background-agent",
                            tr(bardo, Text::AgentStartNow),
                            kit::Rank::Secondary,
                        )
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| {
                                this.start_background_agent(cx);
                            },
                        )),
                    )
                }),
        )
        .wide()
        .anchor(TourAnchor::Control(Control::AgentStatus));
        let agent = FormGroup::new(tr(bardo, Text::AgentTitle))
            .more(guide::more(bardo, guide::refs::AGENT_ON))
            .field(switch)
            .field(status_field)
            .body(kit::field_note(tr(bardo, Text::AgentSends), cx))
            .body(kit::field_note(tr(bardo, Text::AgentLimits), cx));
        self.tab_form(vec![agent], cx)
    }

    /// Asks where to save a diagnostics export, then writes it on a
    /// background thread (issue #140).
    fn export_diagnostics(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(logs) = bardo_app::logging::logs_dir() else {
            self.diagnostics_notice = Some(DiagnosticsNotice::Failed);
            cx.notify();
            return;
        };
        let display = display_info(window, cx);
        let name = bardo_app::diagnostics_file_name(bardo_app::now());
        let chosen = cx.prompt_for_new_path(&bardo_app::diagnostics_folder(), Some(&name));
        self.diagnostics_notice = None;
        self.diagnostics = Some(cx.spawn(async move |this, cx| {
            let notice = match chosen.await {
                Ok(Ok(Some(path))) => {
                    // Gathered once a file is chosen: it reads the secret
                    // store, for nothing when the dialog is cancelled.
                    let Ok(export) = this.update(cx, |this, cx| {
                        this.bardo.read(cx).diagnostics(&logs, &display)
                    }) else {
                        return;
                    };
                    let written = cx
                        .background_executor()
                        .spawn({
                            let path = path.clone();
                            async move { export.write_to(&path) }
                        })
                        .await;
                    match written {
                        Ok(()) => Some(DiagnosticsNotice::Saved(path)),
                        Err(error) => {
                            tracing::warn!(%error, "diagnostics export failed");
                            Some(DiagnosticsNotice::Failed)
                        }
                    }
                }
                // Cancelled.
                Ok(Ok(None)) | Err(_) => None,
                Ok(Err(_)) => Some(DiagnosticsNotice::DialogFailed),
            };
            let _ = this.update(cx, |this, cx| {
                this.diagnostics = None;
                this.diagnostics_notice = notice;
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Starts a test job; the shell opens the Jobs panel on it.
    fn start_test_job(&mut self, job: TestJob, cx: &mut Context<Self>) {
        let started = self.bardo.read(cx).start_test_job(job).is_ok();
        self.test_job_failed = !started;
        if started {
            cx.emit(TestJobStarted);
        }
        cx.notify();
    }

    /// Bardo's version, the FFmpeg it ships with its license and source,
    /// the third-party notices (issue #135), the diagnostics export (issue
    /// #140) and the test jobs (#880), as groups of one form; the updates and the privacy
    /// policy draw their own group between them.
    fn render_about(&self, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let look = look(cx);
        let t = look.tokens;
        let columns = layout::page_form_columns(cx);
        let scroll = Some(&self.scroll);
        let about = bardo.about();
        let version = FormGroup::unnamed()
            .body(
                v_flex()
                    .gap_2()
                    .child(crate::brand::Lockup::new(
                        kit::scaled_px(40.),
                        crate::brand::Ink::interface(look.theme, t.accent_text),
                        t.text,
                    ))
                    .child(
                        div().text_body().font_semibold().child(
                            bardo.text_with(Text::AboutVersion, &[("version", about.version)]),
                        ),
                    )
                    .child(
                        div()
                            .text_body()
                            .text_color(t.text2)
                            .child(tr(bardo, Text::AboutSummary)),
                    )
                    .when(
                        bardo_storage::data_home() == bardo_storage::DataHome::Development,
                        |about| {
                            about.child(kit::notice(Tone::Info, tr(bardo, Text::AboutDevCopy), cx))
                        },
                    ),
            )
            .anchor(TourAnchor::Control(Control::AboutVersion));
        let source = about.ffmpeg_source.clone();
        let license = about.ffmpeg_license.clone();
        let ffmpeg = FormGroup::new(tr(bardo, Text::AboutFfmpegTitle))
            .note(FieldHint::always(bardo.text_with(
                Text::AboutFfmpeg,
                &[("version", about.ffmpeg_version.as_str())],
            )))
            .body(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        kit::button(
                            "about-ffmpeg-source",
                            tr(bardo, Text::AboutFfmpegSource),
                            kit::Rank::Secondary,
                        )
                        .on_click(move |_, _, cx| cx.open_url(&source)),
                    )
                    .child(
                        kit::button(
                            "about-ffmpeg-license",
                            tr(bardo, Text::AboutFfmpegLicense),
                            kit::Rank::Secondary,
                        )
                        .on_click(move |_, _, cx| match &license {
                            Some(path) => cx.open_with_system(path),
                            None => cx.open_url(bardo_app::LGPL_URL),
                        }),
                    ),
            )
            .anchor(TourAnchor::Control(Control::AboutFfmpeg));
        let notices_path = about.notices.clone();
        let notices = FormGroup::new(tr(bardo, Text::AboutNoticesTitle))
            .note(FieldHint::always(
                bardo.text(Text::AboutNotices).into_owned(),
            ))
            .body(match notices_path {
                Some(path) => h_flex()
                    .child(
                        kit::button(
                            "about-notices",
                            tr(bardo, Text::AboutOpenNotices),
                            kit::Rank::Secondary,
                        )
                        .on_click(move |_, _, cx| cx.open_with_system(&path)),
                    )
                    .into_any_element(),
                None => kit::field_note(tr(bardo, Text::AboutNoNotices), cx).into_any_element(),
            })
            .anchor(TourAnchor::Control(Control::AboutNotices));
        let exporting = self.diagnostics.is_some();
        let mut diagnostics = FormGroup::new(tr(bardo, Text::AboutDiagnosticsTitle))
            .note(FieldHint::always(
                bardo.text(Text::AboutDiagnostics).into_owned(),
            ))
            .body(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        kit::button(
                            "about-export-diagnostics",
                            tr(
                                bardo,
                                if exporting {
                                    Text::AboutExportingDiagnostics
                                } else {
                                    Text::AboutExportDiagnostics
                                },
                            ),
                            kit::Rank::Secondary,
                        )
                        .loading(exporting)
                        .disabled(exporting)
                        .on_click(cx.listener(
                            |this, _: &ClickEvent, window, cx| this.export_diagnostics(window, cx),
                        )),
                    )
                    .child(
                        kit::button(
                            "about-open-logs",
                            tr(bardo, Text::AboutOpenLogs),
                            kit::Rank::Secondary,
                        )
                        .on_click(|_, _, cx| {
                            if let Some(logs) = bardo_app::logging::logs_dir() {
                                // A fresh install may not have logged yet.
                                let _ = std::fs::create_dir_all(&logs);
                                cx.open_with_system(&logs);
                            }
                        }),
                    ),
            )
            .anchor(TourAnchor::Control(Control::AboutDiagnostics));
        if let Some(notice) = self.diagnostics_notice.as_ref() {
            diagnostics = diagnostics.body(match notice {
                DiagnosticsNotice::Saved(path) => {
                    let reveal = path.clone();
                    h_flex()
                        .flex_wrap()
                        .gap_2()
                        .child(kit::notice(
                            Tone::Success,
                            bardo.text_with(
                                Text::AboutDiagnosticsSaved,
                                &[("path", path.display().to_string().as_str())],
                            ),
                            cx,
                        ))
                        .child(
                            kit::button(
                                "about-show-diagnostics",
                                tr(bardo, Text::AboutShowDiagnostics),
                                kit::Rank::Quiet,
                            )
                            .on_click(move |_, _, cx| cx.reveal_path(&reveal)),
                        )
                        .into_any_element()
                }
                DiagnosticsNotice::Failed => {
                    kit::notice(Tone::Danger, tr(bardo, Text::AboutDiagnosticsFailed), cx)
                        .into_any_element()
                }
                DiagnosticsNotice::DialogFailed => {
                    kit::notice(Tone::Danger, tr(bardo, Text::FileDialogFailed), cx)
                        .into_any_element()
                }
            });
        }
        let test = |id: &'static str, name: Text, job: fn() -> TestJob| {
            kit::button(id, tr(bardo, name), kit::Rank::Secondary)
                .max_w_full()
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.start_test_job(job(), cx);
                }))
        };
        let mut test_jobs = FormGroup::new(tr(bardo, Text::TestJobsTitle))
            .note(FieldHint::always(
                bardo.text(Text::TestJobsHint).into_owned(),
            ))
            .more(guide::more(bardo, guide::refs::JOBS_TEST))
            .body(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .child(test(
                        "start-test-job",
                        Text::StartTestJob,
                        TestJob::succeeding,
                    ))
                    .child(test(
                        "start-failing-test-job",
                        Text::StartFailingTestJob,
                        TestJob::failing,
                    )),
            );
        if self.test_job_failed {
            test_jobs = test_jobs.body(kit::notice(
                Tone::Danger,
                tr(bardo, Text::JobNotStarted),
                cx,
            ));
        }
        // One form: the groups before and after the two panels that draw
        // their own, each set apart by its hairline.
        let group =
            |group: FormGroup, index: usize| kit::form_group(group, index, columns, scroll, cx);
        layout::place_columns(
            vec![
                group(version, 0),
                self.updates.clone().into_any_element(),
                self.privacy.clone().into_any_element(),
            ],
            vec![
                layout::page_group_second(ffmpeg, 3, scroll, cx),
                group(notices, 4),
                group(diagnostics, 5),
                group(test_jobs, 6),
            ],
            cx,
        )
    }

    /// Settings › Dossier: the default research depth (#436), the
    /// channels with a depth of their own, what a dossier sends, the
    /// indexes looked up for leads, the licences found media may have and
    /// the review's model.
    fn render_dossier(&self, cx: &mut Context<Self>) -> AnyElement {
        let leads = self.index_leads_group(cx);
        let licences = self.licences_group(cx);
        let review = self.review_model_group(cx);
        let bardo = self.bardo.read(cx);
        let current = bardo.research_depth();
        // Channels of every project that research at a depth of their own.
        let overrides: Vec<(String, ResearchDepth)> = bardo
            .all_channels()
            .unwrap_or_default()
            .into_iter()
            .filter_map(|channel| {
                let depth = channel.details.research_depth()?;
                Some((channel.details.name().to_owned(), depth))
            })
            .collect();
        let depths = kit::choices(
            "settings-research-depth",
            ResearchDepth::ALL.map(|depth| tr(bardo, Text::DossierDepthName(depth))),
            ResearchDepth::ALL
                .into_iter()
                .position(|depth| depth == current),
            cx.listener(|this, picked: &usize, _, cx| {
                let Some(depth) = ResearchDepth::ALL.get(*picked).copied() else {
                    return;
                };
                let saved = this
                    .bardo
                    .update(cx, |bardo, _| bardo.set_research_depth(depth));
                this.depth_error = saved.err().map(|_| Text::SettingsResearchDepthNotSaved);
                cx.notify();
            }),
            cx,
        );
        let research = FormGroup::unnamed().field(
            FormField::new(tr(bardo, Text::SettingsResearchDepth), depths)
                .refused(self.depth_error, bardo)
                // More passes cost more: the mark stays, as on a channel.
                .info(guide::info(
                    bardo,
                    "settings-research-depth-info",
                    tr(bardo, Text::SettingsResearchDepthHint),
                    guide::refs::DOSSIER_RESEARCH_DEPTH,
                ))
                .hint(FieldHint::always(tr(
                    bardo,
                    Text::SettingsResearchDepthSays,
                )))
                .wide()
                .anchor(TourAnchor::Control(Control::SettingsResearchDepth)),
        );
        let mut channels = FormGroup::new(tr(bardo, Text::SettingsDossierChannelsTitle))
            .more(guide::more(bardo, guide::refs::DOSSIER_SETTINGS_CHANNELS))
            .note(FieldHint::always(tr(
                bardo,
                if overrides.is_empty() {
                    Text::SettingsDossierChannelsNone
                } else {
                    Text::SettingsDossierChannelsHint
                },
            )))
            .anchor(TourAnchor::Control(Control::SettingsDossierChannels));
        for (name, depth) in overrides {
            channels = channels.body(div().text_body().child(bardo.text_with(
                Text::SettingsDossierChannelLine,
                &[
                    ("channel", &name),
                    ("depth", &bardo.text(Text::DossierDepthName(depth))),
                ],
            )));
        }
        let channels = channels.body(
            h_flex().child(
                kit::button(
                    "settings-dossier-channels-open",
                    tr(bardo, Text::SettingsDossierChannelsOpen),
                    kit::Rank::Secondary,
                )
                .on_click(|_, window, cx| {
                    guide::go(GuidePlace::Screen(Destination::Channels), window, cx)
                }),
            ),
        );
        let sent = FormGroup::new(tr(bardo, Text::SettingsDossierSentTitle))
            .note(FieldHint::always(tr(bardo, Text::SettingsDossierSentBody)))
            .body(
                h_flex().child(kit::line_start(
                    kit::button(
                        "settings-dossier-sent-read",
                        tr(bardo, Text::SettingsDossierSentRead),
                        kit::Rank::Quiet,
                    )
                    .on_click(|_, window, cx| {
                        guide::open_section(guide::refs::PRIVACY_SHARED, window, cx)
                    }),
                )),
            )
            .anchor(TourAnchor::Control(Control::SettingsDossierSent));
        self.tab_form_split(
            vec![research, channels, sent, leads, licences, review],
            3,
            cx,
        )
    }

    /// Settings › Dossier: which indexes of primary sources a research
    /// looks up for leads before each pass (#672, ADR-0063). The lookups
    /// are Firecrawl's and free; without a Firecrawl key the switches
    /// read off and cannot be turned, and the group says where the key
    /// goes.
    fn index_leads_group(&self, cx: &mut Context<Self>) -> FormGroup {
        let bardo = self.bardo.read(cx);
        let has_key = bardo.index_leads_key_saved();
        let mut group = FormGroup::new(tr(bardo, Text::SettingsIndexLeadsTitle))
            .more(guide::more(
                bardo,
                guide::refs::DOSSIER_SETTINGS_INDEX_LEADS,
            ))
            .note(FieldHint::always(tr(bardo, Text::SettingsIndexLeadsHint)))
            .anchor(TourAnchor::Control(Control::SettingsIndexLeads));
        for index in IndexKind::ALL {
            let switch = kit::checkbox(
                ("settings-index-lead", index as usize),
                tr(bardo, Text::IndexKindName(index)),
                bardo.index_lead_on(index),
            )
            .disabled(!has_key)
            .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                let on = *checked;
                let saved = this
                    .bardo
                    .update(cx, |bardo, _| bardo.set_index_lead(index, on));
                this.index_lead_error = saved.err().map(|_| Text::SettingsIndexLeadNotSaved);
                cx.notify();
            }));
            group = group.field(
                FormField::unlabeled(switch)
                    .hint(FieldHint::always(tr(bardo, Text::IndexKindHint(index))))
                    .wide(),
            );
        }
        if let Some(error) = self.index_lead_error {
            group = group.body(kit::note_said(error, bardo, cx));
        }
        if !has_key {
            group = group
                .body(kit::field_note(
                    tr(bardo, Text::SettingsIndexLeadsNoKey),
                    cx,
                ))
                .body(
                    h_flex().child(
                        kit::button(
                            "settings-index-leads-keys",
                            tr(bardo, Text::SettingsIndexLeadsOpenKeys),
                            kit::Rank::Secondary,
                        )
                        .on_click(|_, window, cx| {
                            guide::go(GuidePlace::Settings(SettingsTab::Keys), window, cx)
                        }),
                    ),
                );
        }
        group
    }

    /// Settings › Dossier: which model the media review reads thumbnails
    /// with (#441).
    fn review_model_group(&self, cx: &mut Context<Self>) -> FormGroup {
        let bardo = self.bardo.read(cx);
        let chosen = bardo.media_review_model();
        let segments = kit::segmented(
            "review-model",
            ReviewModel::ALL.map(|choice| tr(bardo, Text::ReviewModelName(choice))),
            ReviewModel::ALL
                .into_iter()
                .position(|choice| choice == chosen),
            cx.listener(|this, picked: &usize, _, cx| {
                if let Some(choice) = ReviewModel::ALL.get(*picked) {
                    let choice = *choice;
                    let saved = this.bardo.update(cx, |bardo, cx| {
                        let saved = bardo.set_media_review_model(choice);
                        cx.notify();
                        saved
                    });
                    this.review_model_error = saved.err().map(|_| Text::ReviewModelNotSaved);
                    cx.notify();
                }
            }),
            cx,
        );
        // What a review costs follows the model: the mark stays.
        FormGroup::new(tr(bardo, Text::ReviewModelTitle))
            .beside(guide::info(
                bardo,
                "settings-review-model-info",
                tr(bardo, Text::ReviewModelHint),
                guide::refs::DOSSIER_SETTINGS_REVIEW_MODEL,
            ))
            .field(
                FormField::unlabeled(h_flex().flex_wrap().child(segments))
                    .refused(self.review_model_error, bardo)
                    .hint(FieldHint::always(tr(
                        bardo,
                        Text::ReviewModelDescription(chosen),
                    ))),
            )
            .anchor(TourAnchor::Control(Control::SettingsReviewModel))
    }

    /// Settings › Metrics: when a start syncs the posts' numbers.
    fn render_metrics(&self, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let hint = if bardo.metrics_sync_setting() == MetricsSyncOnStart::Off {
            Text::MetricsSettingOffHint
        } else {
            Text::MetricsSettingHint
        };
        let sync = FormGroup::unnamed().field(
            FormField::new(
                tr(bardo, Text::MetricsSettingLabel),
                kit::select(&self.metrics_sync),
            )
            .refused(self.metrics_error, bardo)
            // What a sync spends of a quota: the mark stays.
            .info(guide::info(
                bardo,
                "metrics-sync-info",
                tr(bardo, Text::MetricsSyncHint),
                guide::refs::METRICS_ON_START,
            ))
            .hint(FieldHint::always(tr(bardo, hint)))
            .anchor(TourAnchor::Control(Control::MetricsSync)),
        );
        self.tab_form(vec![sync], cx)
    }

    /// A theme in its own colors: a small preview, its name and kind, and
    /// the contrast level its text meets.
    fn theme_card(
        &self,
        theme: UiTheme,
        chosen: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        let bardo = self.bardo.read(cx);
        let t = look(cx).tokens;
        let p = bardo_app::palette(theme);
        let c = |value: bardo_app::Rgb| -> Hsla { rgb(value.0).into() };
        // The corners the theme draws with under the style on screen: its
        // own for a terminal or high contrast theme, the style's otherwise.
        let now = look(cx);
        let radius =
            kit::fixed(bardo_app::resolve(now.style, theme, now.accent, now.density).radius);
        let bar = |width: f32, color: Hsla| {
            div()
                .h(kit::scaled(5.))
                .w(kit::scaled(width))
                .rounded(radius)
                .bg(color)
        };
        let corner = crate::appearance_choices::sample_corner(chosen, cx);
        let preview = h_flex()
            .w_full()
            .h(kit::scaled(70.))
            .rounded_t(corner)
            .bg(c(p.app))
            .child(
                v_flex()
                    .w(kit::scaled(40.))
                    .h_full()
                    .gap_1()
                    .p_2()
                    .rounded_tl(corner)
                    .bg(c(p.surface))
                    .border_r_1()
                    .border_color(c(p.border))
                    .child(bar(22., c(p.text3)))
                    .child(bar(22., c(p.accent)))
                    .child(bar(22., c(p.text3))),
            )
            .child(
                v_flex()
                    .flex_1()
                    .gap_1()
                    .p_2()
                    .child(bar(46., c(p.text)))
                    .child(bar(80., c(p.text2)))
                    .child(bar(60., c(p.text3)))
                    .child(
                        h_flex()
                            .gap(kit::scaled(6.))
                            .mt_1()
                            .child(
                                div()
                                    .h(kit::scaled(12.))
                                    .w(kit::scaled(36.))
                                    .rounded(radius)
                                    .bg(c(p.accent))
                                    .border_1()
                                    .border_color(c(p.accent_edge)),
                            )
                            .child(
                                div()
                                    .h(kit::scaled(12.))
                                    .w(kit::scaled(28.))
                                    .rounded(radius)
                                    .bg(c(p.success_bg))
                                    .border_1()
                                    .border_color(c(p.success)),
                            ),
                    ),
            );
        let level = if theme.family() == ThemeFamily::HighContrast {
            "AAA"
        } else {
            "AA"
        };
        let contrast = bardo.text_with(Text::AppearanceContrast, &[("level", level)]);
        let name = tr(bardo, Text::UiThemeName(theme));
        let content = v_flex()
            .size_full()
            .min_w_0()
            .overflow_hidden()
            .rounded(t.radius_lg)
            .border(t.border_width)
            .border_color(if chosen { t.accent_edge } else { t.frame })
            .when(chosen, |card| card.border_2())
            .bg(t.surface)
            .hover(|card| card.border_color(t.accent_edge))
            .child(preview)
            .child(
                v_flex()
                    .w_full()
                    .px(kit::scaled(10.))
                    .py_2()
                    .border_t_1()
                    .border_color(t.border)
                    .child(div().text_body().font_semibold().child(name.clone()))
                    .child(
                        h_flex()
                            .w_full()
                            .gap_2()
                            .justify_between()
                            .child(
                                div()
                                    .text_caption()
                                    .text_color(t.text2)
                                    .child(tr(bardo, Text::UiThemeKind(theme))),
                            )
                            .child(
                                h_flex()
                                    .id(("theme-contrast", theme as usize))
                                    .gap(kit::scaled(2.))
                                    .text_caption()
                                    .text_color(t.success)
                                    .child(Icon::new(IconName::Check).size(kit::scaled(12.)))
                                    .child(level)
                                    .tooltip(crate::kit::tip(contrast.clone())),
                            ),
                    ),
            );
        let this = cx.entity().downgrade();
        kit::choice(
            ("theme-card", theme as usize),
            name,
            chosen,
            content,
            move |window, cx| {
                let _ = this.update(cx, |this, cx| this.set_theme(theme, window, cx));
            },
            window,
            cx,
        )
        .rounded(t.radius_lg)
    }
}

/// How a key's last test ended, with what the provider said of it: its
/// words wrap in the row, however long they are.
pub(crate) fn key_check_line(check: KeyCheck, bardo: &Bardo, cx: &App) -> gpui_kit::Div {
    h_flex()
        .gap_2()
        .flex_wrap()
        .child(kit::chip(
            outcome_tone(check.outcome),
            tr(bardo, Text::KeyCheckOutcome(check.outcome)),
            cx,
        ))
        .children(check.detail.map(|detail| {
            kit::field_note(
                bardo.text_with(Text::KeyCheckDetail, &[("detail", &detail)]),
                cx,
            )
            .min_w_0()
            .max_w_full()
            .debug_selector(|| "key-check-detail".to_owned())
        }))
}

pub(crate) fn outcome_tone(outcome: KeyCheckOutcome) -> Tone {
    match outcome {
        KeyCheckOutcome::Valid => Tone::Success,
        KeyCheckOutcome::LimitReached
        | KeyCheckOutcome::NotAllowed
        | KeyCheckOutcome::ProviderDown
        | KeyCheckOutcome::Unreachable => Tone::Warning,
        KeyCheckOutcome::Rejected | KeyCheckOutcome::Unexpected => Tone::Danger,
    }
}

/// Whether the place of `tab` has groups enough for two columns in a
/// window from 1600 px (#901); the others are one group, or two of which
/// one comes and goes.
fn splits(tab: SettingsTab) -> bool {
    match tab {
        SettingsTab::Keys
        | SettingsTab::Work
        | SettingsTab::Networks
        | SettingsTab::Appearance
        | SettingsTab::Dossier
        | SettingsTab::Checks
        | SettingsTab::MediaBanks
        | SettingsTab::MotionGuides
        | SettingsTab::CustomScenes
        | SettingsTab::Backup
        | SettingsTab::About => true,
        SettingsTab::Publishing
        | SettingsTab::Language
        | SettingsTab::Metrics
        | SettingsTab::ThreeD
        | SettingsTab::Storage
        | SettingsTab::Project => false,
    }
}

/// The open project's keys and budgets, for the question before another
/// project opens (#1007). The keys and apps of Bardo itself are nobody's
/// project and stay typed.
impl leaving::Form for Entity<SettingsScreen> {
    fn unsaved(&self, cx: &App) -> bool {
        self.read(cx).project_keys.read(cx).unsaved(cx)
    }

    fn held(&self, cx: &App) -> Option<Text> {
        self.read(cx).project_keys.read(cx).save_held(cx)
    }

    fn save(&self, window: &mut Window, cx: &mut App) {
        let keys = self.read(cx).project_keys.clone();
        keys.update(cx, |keys, cx| keys.save_typed(window, cx));
    }

    fn drop_words(&self, window: &mut Window, cx: &mut App) {
        let keys = self.read(cx).project_keys.clone();
        keys.update(cx, |keys, cx| keys.drop_typed(window, cx));
    }

    fn show_words(&self, cx: &mut App) {
        self.update(cx, |settings, cx| {
            settings.show_tab(SettingsTab::Project, cx);
            (settings.project_keys).update(cx, |keys, cx| keys.show_typed(cx));
        });
    }

    fn to_fix(&self, cx: &App) -> Option<kit::LeadTo> {
        self.read(cx).project_keys.read(cx).to_fix(cx)
    }

    fn settle(&self, _: &mut App) {}

    fn wait(&self, _: Then, _: &mut App) {}
}

impl Render for SettingsScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // A key's step by step is read in one column.
        let split = self.setup.is_none() && splits(self.tab);
        layout::split_place(split, cx);
        // The list alone draws no place under it.
        let body = (!self.lists_places(cx)).then(|| match (self.tab, self.setup) {
            (tab, Some(target)) if target.tab() == tab => self.render_setup(target, cx),
            (tab, _) => self.render_tab(tab, window, cx),
        });
        let mut header = self.header(cx);
        let bardo = self.bardo.read(cx);
        // What the mark beside a tab's first title said (#551): a
        // sentence of the help menu while that tab is on screen.
        let mut explain = |text: Text, section: GuideRef| {
            header.help.explain(tr(bardo, text), Some(section));
        };
        match self.tab {
            SettingsTab::Keys => {
                explain(Text::ProviderKeysHint, guide::refs::KEYS_KEPT);
                // The group always holds the Claude plan; the Higgsfield
                // plan's section comes first when that plan is offered.
                let section = if bardo.plans().is_empty() {
                    guide::refs::CLAUDE_PLAN
                } else {
                    guide::refs::HIGGSFIELD_PLAN
                };
                explain(Text::PlansHint, section);
            }
            SettingsTab::Networks => {
                explain(Text::AppCredentialsHint, guide::refs::CREDENTIALS_KEPT);
            }
            SettingsTab::Appearance => explain(
                Text::AppearanceStyleHint,
                guide::refs::SETTINGS_INTERFACE_STYLE,
            ),
            _ => {}
        }
        let mut parts = ScreenParts::new(header);
        if layout::place_beside(cx) || self.lists_places(cx) {
            parts.collection = Some(self.places_list(cx));
        }
        parts.content = body.into_iter().collect();
        if split {
            parts.room = PageRoom::Split;
        }
        parts.scroll = Some(self.scroll.clone());
        div()
            .size_full()
            .track_focus(&self.places.screen)
            .on_key_down(cx.listener(|this, event, window, cx| this.on_escape(event, window, cx)))
            .child(layout::screen(parts, cx))
    }
}
