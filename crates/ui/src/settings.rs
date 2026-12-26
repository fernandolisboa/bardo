//! Settings screen. The API keys tab picks the decision engine and has one
//! field per provider to save, replace, test and remove its key; the
//! Networks tab keeps the OAuth app credentials Bardo signs in to networks
//! with; the Publishing tab turns the
//! background agent on and off; the Appearance tab picks the interface style,
//! the theme and the interface language; the Metrics tab picks when a
//! start syncs public post numbers; the Backup tab backs up and restores
//! (`crate::backup`); the About tab shows the version and exports
//! diagnostics. Each key and each app opens a setup
//! screen in its tab (issue #129): the guide's steps for getting it, with
//! links to the provider's pages, then the fields themselves. Rules, storage and
//! the test call live in `bardo_app`; this file maps clicks to use cases and
//! results to text.

use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use bardo_app::bardo_domain::{
    Accent, AntigravityFailureKind, AppCredentialsFieldError, Attribution, BYTEPLUS_DEFAULT_REGION,
    BytePlusField, BytePlusFieldError, ChatPlacement, ClaudeRoute, DecisionEngineId, Density,
    ExcerptLimit, HelpModel, IndexKind, InterfaceSize, KeyCheckOutcome, LicenceCode, LookBack,
    MetricsSyncOnStart, ModeChoice, NarrationModel, Network, PlanLimitStatus, Provider,
    ResearchDepth, ResearchProvider, ReuseThreshold, ReviewModel, ScenesView, SidebarMode,
    StartScreen, StillLimit, TextProvider, ThemeFamily, ThemeMode, TranscriptionProvider,
    UiLanguage, UiStyle, UiTheme, VarietyThreshold, VideoAnalysisProvider, VideoFormat,
};
use bardo_app::{
    AgentStatus, AiChoiceError, AppCredentialsStatus, AppError, Bardo, ClaudeCodePick,
    ClaudePlanOutcome, Control, Destination, DisplayInfo, GooglePlanOutcome, GpuInfo, GuideLink,
    GuidePlace, GuideRef, KeyState, PlanError, PlanState, PlanStatus, ProviderKeyStatus,
    SettingsTab, SetupTarget, Text, TourAnchor,
};
use gpui_kit::component::button::Button;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::searchable_list::{SearchableListItem, SearchableVec};
use gpui_kit::component::select::{SelectEvent, SelectState};
use gpui_kit::component::text::{TextView, TextViewStyle};
use gpui_kit::component::{
    Disableable as _, Icon, IconName, IndexPath, Selectable as _, StyledExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, ClipboardItem, ElementId, Entity, Hsla, PathPromptOptions,
    ScrollHandle, SharedString, Subscription, Task, Window, div, point, px, rems, rgb,
};

use crate::appearance::{self, look};
use crate::appearance_choices;
use crate::icons::Lucide;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::parts::{FieldHint, Form, FormField, FormGroup, Header, PlaceTabs, ScreenParts};
use crate::shell::tr;
use crate::{guide, layout};

#[path = "settings_custom_scenes.rs"]
mod custom_scenes;
#[path = "settings_motion_guides.rs"]
mod motion_guides;
#[path = "settings_three_d.rs"]
mod three_d;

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

    fn value(&self) -> &MetricsSyncOnStart {
        &self.value
    }
}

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
    /// Why the reuse threshold could not be saved (#444).
    reuse_threshold_error: Option<Text>,
    excerpts_error: Option<Text>,
    variety_error: Option<Text>,
    pacing_error: Option<Text>,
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
        let mut subscriptions = vec![cx.observe_in(&bardo, window, |this, _, window, cx| {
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
        let mut screen = Self {
            bardo,
            tab: SettingsTab::Keys,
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
            reuse_threshold_error: None,
            excerpts_error: None,
            variety_error: None,
            pacing_error: None,
            decision_engine,
            engine_error: None,
            analysis_limit,
            limit_error: None,
            appearance_error: None,
            agent_error: None,
            agent_work: None,
            diagnostics: None,
            diagnostics_notice: None,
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

    /// The tab on screen.
    pub fn tab(&self) -> SettingsTab {
        self.tab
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
        self.tab = tab;
        self.setup = None;
        self.copied = false;
        cx.notify();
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

    /// Opens the Networks tab, where a connection's app credentials live.
    pub fn show_networks(&mut self, cx: &mut Context<Self>) {
        self.show_tab(SettingsTab::Networks, cx);
    }

    /// Opens the setup screen for a key or a network's app, at its top.
    pub fn open_setup(&mut self, target: SetupTarget, cx: &mut Context<Self>) {
        self.tab = target.tab();
        self.setup = Some(target);
        self.copied = false;
        self.scroll.set_offset(point(px(0.), px(0.)));
        cx.notify();
    }

    /// Back from a setup screen to its tab's form.
    fn close_setup(&mut self, cx: &mut Context<Self>) {
        self.setup = None;
        self.copied = false;
        self.scroll.set_offset(point(px(0.), px(0.)));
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

    fn remove(&mut self, provider: Provider, cx: &mut Context<Self>) {
        let result = self.bardo.update(cx, |bardo, cx| {
            let result = bardo.remove_provider_key(provider);
            cx.notify();
            result
        });
        let row = self.row_mut(provider);
        row.testing = None;
        row.error = result.err().map(|error| error.message());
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
            KeyState::Unreadable => {
                kit::chip(Tone::Danger, tr(bardo, Text::AppCredentialsUnreadable), cx)
            }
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
            .map(|error| kit::notice(Tone::Danger, tr(bardo, error), cx));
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
        self.tab_form(std::iter::once(kept).chain(apps).collect(), cx)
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
            KeyState::Unreadable => kit::chip(Tone::Danger, tr(bardo, Text::KeyUnreadable), cx),
        };
        let scroll = Some(&self.scroll);

        let check = status.last_check.filter(|_| !testing).map(|check| {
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
                }))
        });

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
                    .on_click(
                        cx.listener(move |this, _: &ClickEvent, _, cx| this.remove(provider, cx)),
                    ),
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
        let control = v_flex()
            .min_w_0()
            .gap_2()
            .children(consent)
            .children(byteplus)
            .child(actions)
            .children(check);

        let mut field = FormField::new(tr(bardo, Text::ProviderName(provider)), control)
            .info(state)
            .failed(row.error.map(|error| tr(bardo, error)))
            .hint(FieldHint::always(tr(
                bardo,
                Text::ProviderPurpose(provider),
            )));
        // Five fields of its own, or a state that says more than a column
        // holds: the whole row.
        if provider == Provider::BytePlus || status.state == KeyState::Unreadable {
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
                .child(kit::input(self.byteplus.input(field)))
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
            PlanState::Unreadable => kit::chip(Tone::Danger, tr(bardo, Text::PlanUnreadable), cx),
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
        let field = FormField::new(tr(bardo, Text::ProviderName(provider)), control)
            .info(state)
            .hint(FieldHint::always(tr(
                bardo,
                Text::ProviderPurpose(provider),
            )));
        // A state that says more than a column holds: the whole row.
        let field = if status.state == PlanState::Unreadable {
            field.wide()
        } else {
            field
        };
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
                research_notice = Some(tr(bardo, Text::ClaudePlanResearchNeedsKey));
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
        .disabled(status.in_use.is_none() || checking)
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
            .children(research_notice.map(|said| kit::notice(Tone::Warning, said, cx)));
        FormField::new(tr(bardo, Text::ProviderName(Provider::ClaudePlan)), control)
            .info(state)
            .hint(FieldHint::while_focused(
                tr(bardo, Text::ProviderPurpose(Provider::ClaudePlan)),
                tr(bardo, Text::GuideMoreInGuide),
                guide::refs::CLAUDE_PLAN,
                true,
            ))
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
        .disabled(status.in_use.is_none() || checking)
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
            .hint(FieldHint::while_focused(
                tr(bardo, Text::ProviderPurpose(Provider::GooglePlan)),
                tr(bardo, Text::GuideMoreInGuide),
                guide::refs::GOOGLE_PLAN,
                true,
            ))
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
        let note = (!can_plan).then(|| tr(bardo, Text::ClaudeRoutePlanNeedsCheck));
        let control = v_flex()
            .min_w_0()
            .gap_1()
            .child(h_flex().child(picker))
            .children(note.map(|note| {
                div()
                    .min_w_0()
                    .text_caption()
                    .text_color(look(cx).tokens.text2)
                    .child(note)
            }));
        FormField::new(tr(bardo, Text::ClaudeRouteLabel), control)
            .failed(self.route_said.map(|said| tr(bardo, said)))
            .hint(FieldHint::while_focused(
                tr(bardo, Text::ClaudeRouteHint),
                tr(bardo, Text::GuideMoreInGuide),
                guide::refs::CLAUDE_ROUTE,
                true,
            ))
            .anchor(TourAnchor::Control(Control::ClaudeRoute))
    }

    /// What a refused choice of who does the AI work says (#570).
    fn choice_message(said: Option<AiChoiceError>, bardo: &Bardo) -> Option<SharedString> {
        said.map(|error| match error {
            AiChoiceError::NeedsKey(provider) => bardo
                .text_with(
                    error.message(),
                    &[("provider", &bardo.text(Text::ProviderName(provider)))],
                )
                .into(),
            _ => tr(bardo, error.message()),
        })
    }

    /// Who writes Bardo's text (#570): Claude, OpenAI or Gemini. Another
    /// provider can be picked once its key is saved.
    fn text_provider_field(&self, cx: &mut Context<Self>) -> FormField {
        let bardo = self.bardo.read(cx);
        let chosen = bardo.ai_choice().text;
        let segments = TextProvider::ALL.map(|option| {
            kit::Segment::from(tr(bardo, Text::TextProviderOption(option)))
                .disabled(option != chosen && !bardo.text_provider_ready(option))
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
            .failed(Self::choice_message(self.choice_said, bardo))
            .hint(FieldHint::while_focused(
                tr(bardo, Text::TextProviderHint),
                tr(bardo, Text::GuideMoreInGuide),
                guide::refs::TEXT_PROVIDER,
                true,
            ))
            .anchor(TourAnchor::Control(Control::TextProvider))
    }

    /// The main model of the chosen text provider, shown for OpenAI and
    /// Gemini (Claude's model is Bardo's own).
    fn text_model_field(&self, cx: &mut Context<Self>) -> Option<FormField> {
        let bardo = self.bardo.read(cx);
        let choice = bardo.ai_choice();
        let models = bardo_app::main_models(choice.text);
        if choice.text == TextProvider::Claude || models.len() < 2 {
            return None;
        }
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
            FormField::new(tr(bardo, Text::TextModelLabel), h_flex().child(picker)).hint(
                FieldHint::while_focused(
                    tr(bardo, Text::TextModelHint),
                    tr(bardo, Text::GuideMoreInGuide),
                    guide::refs::TEXT_MODEL,
                    true,
                ),
            ),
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
            .map(|held| tr(bardo, held.message()));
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
            .failed(Self::choice_message(self.checker_said, bardo).or(held))
            .hint(FieldHint::while_focused(
                tr(bardo, Text::CheckerHint),
                tr(bardo, Text::GuideMoreInGuide),
                guide::refs::AI_CHECKS,
                true,
            ))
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
            .failed(Self::choice_message(self.scene_writing_said, bardo))
            .hint(FieldHint::while_focused(
                tr(bardo, Text::SceneWritingHint),
                tr(bardo, Text::GuideMoreInGuide),
                guide::refs::SCENE_WRITING,
                true,
            ))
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
        .failed(self.picture_check_error.map(|error| tr(bardo, error)))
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
                .disabled(option != chosen && !bardo.research_provider_ready(option))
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
        // Why Gemini cannot be picked, said where the choice is.
        let control = v_flex()
            .min_w_0()
            .gap_1()
            .child(h_flex().child(picker))
            .child(
                div()
                    .min_w_0()
                    .text_caption()
                    .text_color(look(cx).tokens.text2)
                    .child(tr(bardo, Text::ResearchGoogleNotOffered)),
            );
        FormField::new(tr(bardo, Text::ResearchProviderLabel), control)
            .failed(Self::choice_message(self.research_said, bardo))
            .hint(FieldHint::while_focused(
                tr(bardo, Text::ResearchProviderHint),
                tr(bardo, Text::GuideMoreInGuide),
                guide::refs::RESEARCH_PROVIDER,
                true,
            ))
            .anchor(TourAnchor::Control(Control::ResearchProvider))
    }

    /// Who writes down a recording's words (#574): ElevenLabs until the
    /// user picks Google, which needs the Gemini key.
    fn transcription_provider_field(&self, cx: &mut Context<Self>) -> FormField {
        let bardo = self.bardo.read(cx);
        let chosen = bardo.ai_choice().transcription;
        let segments = TranscriptionProvider::ALL.map(|option| {
            kit::Segment::from(tr(bardo, Text::TranscriptionProviderOption(option)))
                .disabled(option != chosen && !bardo.transcription_provider_ready(option))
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
        .failed(Self::choice_message(self.transcription_said, bardo))
        .hint(FieldHint::while_focused(
            tr(bardo, Text::TranscriptionProviderHint),
            tr(bardo, Text::GuideMoreInGuide),
            guide::refs::TRANSCRIPTION_PROVIDER,
            true,
        ))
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
            .failed(Self::choice_message(self.narration_said, bardo))
            .hint(FieldHint::while_focused(
                tr(bardo, Text::NarrationModelHint),
                tr(bardo, Text::GuideMoreInGuide),
                guide::refs::NARRATION_MODEL,
                true,
            ))
            .anchor(TourAnchor::Control(Control::NarrationModel))
    }

    /// Who analyses reference videos' files (#588): Google until the user
    /// picks OpenAI, which needs the OpenAI key. Links stay with Google,
    /// which the hint says.
    fn video_analysis_provider_field(&self, cx: &mut Context<Self>) -> FormField {
        let bardo = self.bardo.read(cx);
        let chosen = bardo.ai_choice().video_analysis;
        let segments = VideoAnalysisProvider::ALL.map(|option| {
            kit::Segment::from(tr(bardo, Text::VideoAnalysisProviderOption(option)))
                .disabled(option != chosen && !bardo.video_analysis_provider_ready(option))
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
        .failed(Self::choice_message(self.video_analysis_said, bardo))
        .hint(FieldHint::while_focused(
            tr(bardo, Text::VideoAnalysisProviderHint),
            tr(bardo, Text::GuideMoreInGuide),
            guide::refs::VIDEO_ANALYSIS_PROVIDER,
            true,
        ))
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
            .failed(Self::choice_message(self.picture_said, bardo))
            .hint(FieldHint::while_focused(
                tr(bardo, Text::PictureModelHint),
                tr(bardo, Text::GuideMoreInGuide),
                guide::refs::PICTURE_MODEL,
                true,
            ))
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
            .failed(Self::choice_message(self.per_video_said, bardo))
            .hint(FieldHint::while_focused(
                tr(bardo, Text::ModelsPerVideoHint),
                tr(bardo, Text::GuideMoreInGuide),
                guide::refs::MODELS_PER_VIDEO,
                true,
            ))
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
            .failed(self.switches_said.map(|said| tr(bardo, said)))
            .hint(FieldHint::while_focused(
                tr(bardo, Text::ClaudeSwitchesHint),
                tr(bardo, Text::GuideMoreInGuide),
                guide::refs::CLAUDE_SWITCHES,
                true,
            ))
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
        let note = (!view.plan_ready).then(|| tr(bardo, Text::OpenAiRoutePlanNeedsSignIn));
        let route = v_flex()
            .min_w_0()
            .gap_1()
            .child(h_flex().child(picker))
            .children(note.map(|note| {
                div()
                    .min_w_0()
                    .text_caption()
                    .text_color(look(cx).tokens.text2)
                    .child(note)
            }));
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
                .failed(self.openai_route_said.map(|said| tr(bardo, said)))
                .hint(FieldHint::while_focused(
                    tr(bardo, Text::OpenAiRouteHint),
                    tr(bardo, Text::GuideMoreInGuide),
                    guide::refs::OPENAI_ROUTE,
                    true,
                ))
                .anchor(TourAnchor::Control(Control::OpenAiRoute)),
            FormField::new(tr(bardo, Text::ClaudeSwitchesLabel), switches)
                .failed(self.openai_switches_said.map(|said| tr(bardo, said)))
                .hint(FieldHint::while_focused(
                    tr(bardo, Text::ClaudeSwitchesHint),
                    tr(bardo, Text::GuideMoreInGuide),
                    guide::refs::OPENAI_SWITCHES,
                    true,
                ))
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
        let note = (!view.plan_ready).then(|| tr(bardo, Text::GoogleRoutePlanNotReady));
        let route = v_flex()
            .min_w_0()
            .gap_1()
            .child(h_flex().child(picker))
            .children(note.map(|note| {
                div()
                    .min_w_0()
                    .text_caption()
                    .text_color(look(cx).tokens.text2)
                    .child(note)
            }));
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
                .failed(self.google_route_said.map(|said| tr(bardo, said)))
                .hint(FieldHint::while_focused(
                    tr(bardo, Text::GoogleRouteHint),
                    tr(bardo, Text::GuideMoreInGuide),
                    guide::refs::GOOGLE_ROUTE,
                    true,
                ))
                .anchor(TourAnchor::Control(Control::GoogleRoute)),
            FormField::new(tr(bardo, Text::ClaudeSwitchesLabel), switches)
                .failed(self.google_switches_said.map(|said| tr(bardo, said)))
                .hint(FieldHint::while_focused(
                    tr(bardo, Text::ClaudeSwitchesHint),
                    tr(bardo, Text::GuideMoreInGuide),
                    guide::refs::GOOGLE_SWITCHES,
                    true,
                ))
                .wide(),
        ]
    }

    /// Settings › API keys: the decision engine and the analysis limit,
    /// then the providers' keys and the plans Bardo signs in to instead
    /// of a key.
    fn render_keys(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let mut plans: Vec<FormField> = self
            .bardo
            .read(cx)
            .plans()
            .into_iter()
            .enumerate()
            .map(|(index, status)| self.plan_field(status, index == 0, cx))
            .collect();
        plans.push(self.claude_plan_field(cx));
        plans.push(self.claude_route_field(cx));
        plans.push(self.claude_switches_field(cx));
        plans.push(self.google_plan_field(cx));
        plans.extend(self.google_route_fields(cx));
        plans.extend(self.openai_route_fields(cx));
        let statuses = self.bardo.read(cx).provider_keys();
        let first_saved = statuses
            .iter()
            .position(|status| matches!(status.state, KeyState::Saved { .. }));
        let keys: Vec<FormField> = statuses
            .into_iter()
            .enumerate()
            .map(|(index, status)| {
                self.key_field(status, index == 0, Some(index) == first_saved, false, cx)
            })
            .collect();
        let bardo = self.bardo.read(cx);
        // What a mark said shows under its field while the field holds
        // the focus; the line that was always there stays at rest.
        let engine_hint = if kit::holds_focus(&self.decision_engine, window, cx) {
            guide::hint(
                bardo,
                format!(
                    "{} {}",
                    bardo.text(Text::DecisionEngineHint),
                    bardo.text(Text::DecisionEngineCaption)
                )
                .into(),
                guide::refs::DECISION_ENGINE,
                true,
            )
        } else {
            FieldHint::always(tr(bardo, Text::DecisionEngineCaption))
        };
        let limit_hint = if kit::holds_focus(&self.analysis_limit, window, cx) {
            guide::hint(
                bardo,
                tr(bardo, Text::SettingsAnalysisLimitHint),
                guide::refs::ANALYSIS_LIMIT,
                true,
            )
        } else {
            FieldHint::always(tr(bardo, Text::SettingsAnalysisLimitCaption))
        };
        let choices = FormGroup::unnamed()
            .field(
                FormField::new(
                    tr(bardo, Text::DecisionEngineLabel),
                    kit::select(&self.decision_engine),
                )
                .failed(self.engine_error.map(|error| tr(bardo, error)))
                .hint(engine_hint)
                .anchor(TourAnchor::Control(Control::DecisionEngine)),
            )
            .field(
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
                .failed(self.limit_error.map(|error| tr(bardo, error)))
                .hint(limit_hint)
                .anchor(TourAnchor::Control(Control::AnalysisLimit)),
            );
        // Where the keys are kept, which the mark beside this title said,
        // is a sentence of the help menu; so is what a plan is.
        let mut work = FormGroup::new(tr(bardo, Text::AiProvidersTitle));
        work = work.field(self.text_provider_field(cx));
        if let Some(model) = self.text_model_field(cx) {
            work = work.field(model);
        }
        work = work.field(self.checker_field(cx));
        work = work.field(self.picture_checker_field(cx));
        work = work.field(self.scene_writing_field(cx));
        work = work.field(self.research_provider_field(cx));
        work = work.field(self.picture_model_field(cx));
        work = work.field(self.models_per_video_field(cx));
        work = work.field(self.transcription_provider_field(cx));
        work = work.field(self.narration_model_field(cx));
        work = work.field(self.video_analysis_provider_field(cx));
        let bardo = self.bardo.read(cx);
        let kept = FormGroup::new(tr(bardo, Text::ProviderKeysTitle))
            .fields(keys)
            .head_anchor(TourAnchor::Control(Control::KeysKept));
        let mut groups = vec![choices, work, kept];
        groups.push(FormGroup::new(tr(bardo, Text::PlansTitle)).fields(plans));
        self.tab_form(groups, cx)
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

    fn render_tab(
        &self,
        tab: SettingsTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match tab {
            SettingsTab::Keys => self.render_keys(window, cx),
            SettingsTab::Networks => self.render_networks(cx),
            SettingsTab::Publishing => self.render_publishing(cx),
            SettingsTab::Appearance => self.render_appearance(window, cx),
            SettingsTab::Metrics => self.render_metrics(window, cx),
            SettingsTab::Dossier => self.render_dossier(cx),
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
    /// dark; the accent; the density; the sidebar; the hints; the scenes
    /// view; the start screen; the chat placement. The interface language
    /// and Ask Bardo's model follow them.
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
                    kit::in_group(self.theme_card(theme, chosen, window, cx), ix, count)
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
        let tokens = look(cx).tokens;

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

        // What a mark beside a title said, under the title or the choice,
        // with the guide's link. A choice of segments holds no focus, so
        // its hint always shows.
        let said =
            |text: Text, section: GuideRef| guide::hint(bardo, tr(bardo, text), section, true);
        // A choice and, under it, what the option chosen does.
        let choice = |segments: gpui_kit::Div, chosen: AnyElement| {
            v_flex()
                .min_w_0()
                .gap_1()
                .child(h_flex().flex_wrap().child(segments))
                .child(chosen)
        };

        let style_group = FormGroup::new(tr(bardo, Text::AppearanceStyle))
            .body(styles)
            .anchor(TourAnchor::Control(Control::AppearanceStyle));

        // Which of the two themes shows, and what Windows is in now when
        // it is Windows that says.
        let mode_field = FormField::new(
            tr(bardo, Text::AppearanceMode),
            choice(
                kit::segmented(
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
                ),
                h_flex()
                    .flex_wrap()
                    .gap_1()
                    .text_caption()
                    .text_color(tokens.text2)
                    .child(
                        div()
                            .min_w_0()
                            .child(tr(bardo, Text::ModeChoiceDescription(preference.mode))),
                    )
                    .when(preference.mode == ModeChoice::System, |line| {
                        line.child(tr(bardo, Text::ModeOfSystem(system)))
                    })
                    .into_any_element(),
            ),
        )
        .hint(said(Text::AppearanceModeHint, guide::refs::SETTINGS_FOLLOW))
        .wide()
        .anchor(TourAnchor::Control(Control::AppearanceFollow));
        let cards = |cards: Vec<AnyElement>| h_flex().flex_wrap().gap_3().children(cards);
        let theme_group = FormGroup::new(tr(bardo, Text::AppearanceTheme))
            .field(mode_field)
            // One theme per mode, the light ones over the dark ones.
            .field(
                FormField::unlabeled(
                    v_flex()
                        .gap_3()
                        .child(kit::field(
                            tr(bardo, Text::AppearanceLight),
                            None,
                            cards(light_cards).into_any_element(),
                            None,
                        ))
                        .child(kit::field(
                            tr(bardo, Text::AppearanceDark),
                            None,
                            cards(dark_cards).into_any_element(),
                            None,
                        )),
                )
                .wide()
                .anchor(TourAnchor::Control(Control::AppearanceTheme)),
            )
            .field(
                FormField::new(tr(bardo, Text::AppearanceAccent), accent_control)
                    .hint(said(
                        Text::AppearanceAccentHint,
                        guide::refs::SETTINGS_ACCENT,
                    ))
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
        .hint(said(
            Text::AppearanceDensityHint,
            guide::refs::SETTINGS_DENSITY,
        ))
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
        let size_field = FormField::new(
            tr(bardo, Text::AppearanceSize),
            if size_shown == size {
                h_flex().flex_wrap().child(sizes).into_any_element()
            } else {
                choice(
                    sizes,
                    kit::field_note(
                        SharedString::from(bardo.text_with(
                            Text::AppearanceSizeGivesWay,
                            &[
                                ("chosen", &bardo.text(Text::InterfaceSizeName(size))),
                                ("shown", &bardo.text(Text::InterfaceSizeName(size_shown))),
                            ],
                        )),
                        cx,
                    )
                    .into_any_element(),
                )
                .into_any_element()
            },
        )
        .hint(said(Text::AppearanceSizeHint, guide::refs::SETTINGS_SIZE))
        .wide()
        .anchor(TourAnchor::Control(Control::AppearanceSize));
        let sidebar = bardo.ui_sidebar();
        let sidebar_field = FormField::new(
            tr(bardo, Text::AppearanceSidebar),
            choice(
                kit::segmented(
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
                ),
                kit::field_note(tr(bardo, Text::SidebarModeDescription(sidebar)), cx)
                    .into_any_element(),
            ),
        )
        .hint(said(
            Text::AppearanceSidebarHint,
            guide::refs::SETTINGS_SIDEBAR,
        ))
        .wide()
        .anchor(TourAnchor::Control(Control::AppearanceSidebar));
        let room_group = FormGroup::new(tr(bardo, Text::FormGroupRoom))
            .field(density_field)
            .field(size_field)
            .field(sidebar_field);

        // What Bardo opens on.
        let start = bardo.start_screen();
        let start_field = FormField::new(
            tr(bardo, Text::AppearanceStartScreen),
            choice(
                kit::segmented(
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
                ),
                kit::field_note(tr(bardo, Text::StartScreenDescription(start)), cx)
                    .into_any_element(),
            ),
        )
        .hint(said(
            Text::AppearanceStartScreenHint,
            guide::refs::SETTINGS_START_SCREEN,
        ))
        .wide()
        .anchor(TourAnchor::Control(Control::AppearanceStartScreen));

        // How a video's scenes are shown: the choice, and what it shows.
        let scenes_view = bardo.scenes_view();
        let scenes_field = FormField::new(
            tr(bardo, Text::AppearanceScenesView),
            choice(
                kit::segmented(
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
                ),
                h_flex()
                    .flex_wrap()
                    .gap_1()
                    .text_caption()
                    .text_color(tokens.text2)
                    .child(
                        div()
                            .min_w_0()
                            .child(tr(bardo, Text::ScenesViewDescription(scenes_view))),
                    )
                    // The style's own view says which one that is now.
                    .when(scenes_view == ScenesView::Style, |line| {
                        line.child(
                            div()
                                .min_w_0()
                                .child(tr(bardo, Text::ScenesViewOfStyle(bardo.scenes_form()))),
                        )
                    })
                    .into_any_element(),
            ),
        )
        .hint(said(
            Text::AppearanceScenesViewHint,
            guide::refs::SETTINGS_SCENES_VIEW,
        ))
        // Three choices in a row: the whole row, in every language.
        .wide()
        .anchor(TourAnchor::Control(Control::AppearanceScenesView));
        // Where the scene chat opens (#371): the choice, and what it does.
        let placement = bardo.chat_placement();
        let chat_field = FormField::new(
            tr(bardo, Text::AppearanceChatPlacement),
            choice(
                kit::segmented(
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
                ),
                kit::field_note(tr(bardo, Text::ChatPlacementDescription(placement)), cx)
                    .into_any_element(),
            ),
        )
        .hint(said(
            Text::AppearanceChatPlacementHint,
            guide::refs::SETTINGS_CHAT_PLACEMENT,
        ))
        .wide()
        .anchor(TourAnchor::Control(Control::AppearanceChatPlacement));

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
        .hint(said(Text::ToursSettingHint, guide::refs::SETTINGS_TOURS))
        .anchor(TourAnchor::Control(Control::AppearanceTours));
        // Which model answers Ask Bardo (#422): the choice, and what it
        // costs.
        let help_model = bardo.help_model();
        let help_field = FormField::new(
            tr(bardo, Text::HelpModelTitle),
            choice(
                kit::segmented(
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
                ),
                kit::field_note(tr(bardo, Text::HelpModelDescription(help_model)), cx)
                    .into_any_element(),
            ),
        )
        // What each question costs: the mark stays.
        .info(guide::info(
            bardo,
            "help-model-info",
            tr(bardo, Text::HelpModelHint),
            guide::refs::SETTINGS_HELP_MODEL,
        ))
        .wide()
        .anchor(TourAnchor::Control(Control::AppearanceHelpModel));
        // The spec's order: the hints, the scenes view, the start screen,
        // the chat placement.
        let working_group = FormGroup::new(tr(bardo, Text::FormGroupScenesChat))
            .field(tours_field)
            .field(scenes_field)
            .field(start_field)
            .field(chat_field);
        let help_group = FormGroup::new(tr(bardo, Text::FormGroupLanguageHelp))
            .field(language_field)
            .field(help_field);

        let form = self.tab_form(
            vec![
                style_group,
                theme_group,
                room_group,
                working_group,
                help_group,
            ],
            cx,
        );
        v_flex()
            .gap_3()
            .children(
                self.appearance_error
                    .map(|error| kit::notice(Tone::Danger, tr(bardo, error), cx)),
            )
            .child(form)
            .into_any_element()
    }

    /// Settings › Publishing: the background agent, whether it runs, and
    /// what it sends.
    fn render_publishing(&self, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let t = look(cx).tokens;
        let working = self.agent_work.is_some();
        let status = bardo.background_agent();
        let (tone, label) = match status {
            AgentStatus::Off => (Tone::Neutral, Text::AgentStatusOff),
            AgentStatus::Running => (Tone::Success, Text::AgentStatusRunning),
            AgentStatus::NotRunning => (Tone::Warning, Text::AgentStatusNotRunning),
        };
        // What the mark beside the switch said, under it, with the
        // guide's link: a checkbox holds no focus.
        let switch = FormField::new(
            tr(bardo, Text::AgentQuestion),
            v_flex()
                .min_w_0()
                .gap_2()
                .child(
                    div()
                        .text_body()
                        .text_color(t.text2)
                        .child(tr(bardo, Text::AgentExplanation)),
                )
                .child(
                    kit::checkbox(
                        "background-agent",
                        tr(bardo, Text::AgentSwitch),
                        status != AgentStatus::Off,
                    )
                    .disabled(working)
                    .on_click(cx.listener(|this, checked: &bool, _, cx| {
                        this.set_background_agent(*checked, cx);
                    })),
                ),
        )
        .failed(self.agent_error.map(|error| tr(bardo, error)))
        .hint(guide::hint(
            bardo,
            tr(bardo, Text::AgentHint),
            guide::refs::AGENT_ON,
            true,
        ))
        .wide()
        .anchor(TourAnchor::Control(Control::AgentSwitch));
        let state = if working {
            kit::notice(Tone::Info, tr(bardo, Text::AgentWorking), cx)
        } else {
            kit::notice(tone, tr(bardo, label), cx)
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
        let name = bardo_app::diagnostics_file_name(std::time::SystemTime::now());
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

    /// Bardo's version, the FFmpeg it ships with its license and source,
    /// the third-party notices (issue #135) and the diagnostics export
    /// (issue #140), as groups of one form; the updates and the privacy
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
        // One form: the groups before and after the two panels that draw
        // their own, each set apart by its hairline.
        let group =
            |group: FormGroup, index: usize| kit::form_group(group, index, columns, scroll, cx);
        v_flex()
            .min_w_0()
            .gap_4()
            .child(group(version, 0))
            .child(self.updates.clone())
            .child(self.privacy.clone())
            .child(group(ffmpeg, 3))
            .child(group(notices, 4))
            .child(group(diagnostics, 5))
            .into_any_element()
    }

    /// Settings › Dossier: the default research depth (#436), the
    /// channels with a depth of their own, what a dossier sends, the
    /// indexes looked up for leads, the licences found media may have,
    /// the review's model, the reuse notice's share, the limits of excerpts
    /// for commentary, what the variety notice compares and the pacing
    /// check's limits.
    fn render_dossier(&self, cx: &mut Context<Self>) -> AnyElement {
        let leads = self.index_leads_group(cx);
        let licences = self.licences_group(cx);
        let review = self.review_model_group(cx);
        let reuse = self.reuse_threshold_group(cx);
        let excerpts = self.excerpts_group(cx);
        let variety = self.variety_group(cx);
        let pacing = self.pacing_group(cx);
        let bardo = self.bardo.read(cx);
        let current = bardo.research_depth();
        // What a mark beside a title or a choice said, under it, with the
        // guide's link.
        let said =
            |text: Text, section: GuideRef| guide::hint(bardo, tr(bardo, text), section, true);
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
        // Each depth is a button of its own, so the row wraps on a narrow
        // window.
        let depths = h_flex()
            .flex_wrap()
            .gap_1()
            .children(ResearchDepth::ALL.into_iter().map(|depth| {
                kit::button(
                    ("settings-research-depth", depth as usize),
                    tr(bardo, Text::DossierDepthName(depth)),
                    kit::Rank::Secondary,
                )
                .selected(depth == current)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    let saved = this
                        .bardo
                        .update(cx, |bardo, _| bardo.set_research_depth(depth));
                    this.depth_error = saved.err().map(|_| Text::SettingsResearchDepthNotSaved);
                    cx.notify();
                }))
            }));
        let research = FormGroup::unnamed().field(
            FormField::new(tr(bardo, Text::SettingsResearchDepth), depths)
                .failed(self.depth_error.map(|error| tr(bardo, error)))
                // More passes cost more: the mark stays, as on a channel.
                .info(guide::info(
                    bardo,
                    "settings-research-depth-info",
                    tr(bardo, Text::SettingsResearchDepthHint),
                    guide::refs::DOSSIER_RESEARCH_DEPTH,
                ))
                .hint(FieldHint::always(tr(
                    bardo,
                    Text::SettingsResearchDepthHint,
                )))
                .wide()
                .anchor(TourAnchor::Control(Control::SettingsResearchDepth)),
        );
        let mut channels = FormGroup::new(tr(bardo, Text::SettingsDossierChannelsTitle))
            .note(said(
                Text::SettingsDossierChannelsHint,
                guide::refs::DOSSIER_SETTINGS_CHANNELS,
            ))
            .anchor(TourAnchor::Control(Control::SettingsDossierChannels));
        if overrides.is_empty() {
            channels = channels.body(kit::field_note(
                tr(bardo, Text::SettingsDossierChannelsNone),
                cx,
            ));
        }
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
        self.tab_form(
            vec![
                research, channels, sent, leads, licences, review, reuse, excerpts, variety, pacing,
            ],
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
            .note(guide::hint(
                bardo,
                tr(bardo, Text::SettingsIndexLeadsHint),
                guide::refs::DOSSIER_SETTINGS_INDEX_LEADS,
                true,
            ))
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
            group = group.body(kit::field_note(tr(bardo, error), cx));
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

    fn set_reuse_threshold(&mut self, percent: i64, cx: &mut Context<Self>) {
        let saved = self.bardo.update(cx, |bardo, cx| {
            let saved = bardo.set_reuse_threshold(percent);
            cx.notify();
            saved
        });
        self.reuse_threshold_error = saved.err().map(|_| Text::SettingsReuseThresholdNotSaved);
        cx.notify();
    }

    /// Settings › Dossier: the share of someone else's material above
    /// which Edit and the reviews show the reuse notice (#444).
    fn reuse_threshold_group(&self, cx: &mut Context<Self>) -> FormGroup {
        let bardo = self.bardo.read(cx);
        let threshold = bardo.reuse_threshold();
        let percent = i64::from(threshold.percent());
        let step = i64::from(ReuseThreshold::STEP);
        let stepper = h_flex()
            .gap_2()
            .items_center()
            .child(
                kit::icon_button(
                    "reuse-threshold-less",
                    IconName::Minus,
                    tr(bardo, Text::SettingsReuseThresholdLess),
                    kit::Rank::Secondary,
                )
                .disabled(threshold.percent() <= ReuseThreshold::MIN)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.set_reuse_threshold(percent - step, cx)
                })),
            )
            .child(
                div()
                    .text_body()
                    .font_semibold()
                    .child(SharedString::from(format!("{percent}%"))),
            )
            .child(
                kit::icon_button(
                    "reuse-threshold-more",
                    IconName::Plus,
                    tr(bardo, Text::SettingsReuseThresholdMore),
                    kit::Rank::Secondary,
                )
                .disabled(threshold.percent() >= ReuseThreshold::MAX)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.set_reuse_threshold(percent + step, cx)
                })),
            );
        FormGroup::new(tr(bardo, Text::SettingsReuseThreshold))
            .note(guide::hint(
                bardo,
                tr(bardo, Text::SettingsReuseThresholdHint),
                guide::refs::DOSSIER_SETTINGS_REUSE,
                true,
            ))
            .field(
                FormField::unlabeled(stepper)
                    .failed(self.reuse_threshold_error.map(|error| tr(bardo, error))),
            )
    }

    fn set_excerpt_limit(
        &mut self,
        limit: ExcerptLimit,
        value: Option<i64>,
        cx: &mut Context<Self>,
    ) {
        let saved = self.bardo.update(cx, |bardo, cx| {
            let saved = bardo.set_excerpt_limit(limit, value);
            cx.notify();
            saved
        });
        self.excerpts_error = saved.err().map(|_| Text::SettingsExcerptsNotSaved);
        cx.notify();
    }

    /// Settings › Dossier: what the excerpts for commentary are compared
    /// with (#479). *No limit* comes after the loosest value of each.
    fn excerpts_group(&self, cx: &mut Context<Self>) -> FormGroup {
        let bardo = self.bardo.read(cx);
        let stepper = |limit: ExcerptLimit| {
            let ids = match limit {
                ExcerptLimit::Length => ["excerpt-length-less", "excerpt-length-more"],
                ExcerptLimit::Share => ["excerpt-share-less", "excerpt-share-more"],
                ExcerptLimit::Commentary => ["excerpt-commentary-less", "excerpt-commentary-more"],
            };
            let mut values: Vec<Option<i64>> =
                limit.choices().map(|value| Some(value.into())).collect();
            match limit {
                ExcerptLimit::Length | ExcerptLimit::Share => values.push(None),
                ExcerptLimit::Commentary => values.insert(0, None),
            }
            let now = bardo.excerpt_limits().get(limit).map(i64::from);
            let at = values.iter().position(|value| *value == now).unwrap_or(0);
            let button = |id, icon, name, to: Option<Option<i64>>| {
                kit::icon_button(id, icon, tr(bardo, name), kit::Rank::Secondary)
                    .disabled(to.is_none())
                    .when_some(to, |button, to| {
                        button.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.set_excerpt_limit(limit, to, cx)
                        }))
                    })
            };
            h_flex()
                .gap_2()
                .items_center()
                .child(button(
                    ids[0],
                    IconName::Minus,
                    Text::SettingsExcerptLimitLess(limit),
                    at.checked_sub(1).map(|before| values[before]),
                ))
                .child(
                    div()
                        .text_body()
                        .font_semibold()
                        .child(SharedString::from(bardo.excerpt_limit_text(limit))),
                )
                .child(button(
                    ids[1],
                    IconName::Plus,
                    Text::SettingsExcerptLimitMore(limit),
                    values.get(at + 1).copied(),
                ))
        };
        let [length, share, commentary] = ExcerptLimit::ALL.map(|limit| {
            FormField::new(tr(bardo, Text::SettingsExcerptLimit(limit)), stepper(limit))
        });
        FormGroup::new(tr(bardo, Text::SettingsExcerpts))
            .note(guide::hint(
                bardo,
                tr(bardo, Text::SettingsExcerptsHint),
                guide::refs::DOSSIER_SETTINGS_EXCERPTS,
                true,
            ))
            .field(length)
            .field(share)
            .field(commentary.failed(self.excerpts_error.map(|error| tr(bardo, error))))
            .anchor(TourAnchor::Control(Control::SettingsExcerpts))
    }

    fn set_variety(
        &mut self,
        set: impl FnOnce(&mut Bardo) -> Result<(), AppError>,
        cx: &mut Context<Self>,
    ) {
        let saved = self.bardo.update(cx, |bardo, cx| {
            let saved = set(bardo);
            cx.notify();
            saved
        });
        self.variety_error = saved.err().map(|_| Text::SettingsVarietyNotSaved);
        cx.notify();
    }

    /// Settings › Dossier: the variety notice's threshold and how many of
    /// the channel's last videos it compares with (#476).
    fn variety_group(&self, cx: &mut Context<Self>) -> FormGroup {
        let bardo = self.bardo.read(cx);
        let threshold = bardo.variety_threshold();
        let percent = i64::from(threshold.percent());
        let step = i64::from(VarietyThreshold::STEP);
        let look_back = bardo.variety_look_back();
        let videos = look_back.videos() as i64;
        let value = |text: String| {
            div()
                .text_body()
                .font_semibold()
                .child(SharedString::from(text))
        };
        let threshold_stepper = h_flex()
            .gap_2()
            .items_center()
            .child(
                kit::icon_button(
                    "variety-threshold-less",
                    IconName::Minus,
                    tr(bardo, Text::SettingsVarietyThresholdLess),
                    kit::Rank::Secondary,
                )
                .disabled(threshold.percent() <= VarietyThreshold::MIN)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.set_variety(|bardo| bardo.set_variety_threshold(percent - step), cx)
                })),
            )
            .child(value(format!("{percent}%")))
            .child(
                kit::icon_button(
                    "variety-threshold-more",
                    IconName::Plus,
                    tr(bardo, Text::SettingsVarietyThresholdMore),
                    kit::Rank::Secondary,
                )
                .disabled(threshold.percent() >= VarietyThreshold::MAX)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.set_variety(|bardo| bardo.set_variety_threshold(percent + step), cx)
                })),
            );
        let look_back_stepper = h_flex()
            .gap_2()
            .items_center()
            .child(
                kit::icon_button(
                    "variety-look-back-less",
                    IconName::Minus,
                    tr(bardo, Text::SettingsVarietyLookBackLess),
                    kit::Rank::Secondary,
                )
                .disabled(look_back.videos() <= usize::from(LookBack::MIN))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.set_variety(|bardo| bardo.set_variety_look_back(videos - 1), cx)
                })),
            )
            .child(value(bardo.text_with(
                Text::SettingsVarietyLookBackValue,
                &[("n", &videos.to_string())],
            )))
            .child(
                kit::icon_button(
                    "variety-look-back-more",
                    IconName::Plus,
                    tr(bardo, Text::SettingsVarietyLookBackMore),
                    kit::Rank::Secondary,
                )
                .disabled(look_back.videos() >= usize::from(LookBack::MAX))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.set_variety(|bardo| bardo.set_variety_look_back(videos + 1), cx)
                })),
            );
        FormGroup::new(tr(bardo, Text::SettingsVariety))
            .note(guide::hint(
                bardo,
                tr(bardo, Text::SettingsVarietyHint),
                guide::refs::DOSSIER_SETTINGS_VARIETY,
                true,
            ))
            .field(FormField::new(
                tr(bardo, Text::SettingsVarietyThreshold),
                threshold_stepper,
            ))
            .field(
                FormField::new(tr(bardo, Text::SettingsVarietyLookBack), look_back_stepper)
                    .failed(self.variety_error.map(|error| tr(bardo, error))),
            )
            .anchor(TourAnchor::Control(Control::SettingsVariety))
    }

    fn set_still_limit(&mut self, format: VideoFormat, seconds: i64, cx: &mut Context<Self>) {
        let saved = self.bardo.update(cx, |bardo, cx| {
            let saved = bardo.set_still_limit(format, seconds);
            cx.notify();
            saved
        });
        self.pacing_error = saved.err().map(|_| Text::SettingsPacingNotSaved);
        cx.notify();
    }

    /// Settings › Dossier: how long one picture may stay unchanged in each
    /// format before the pacing check lists it (#475).
    fn pacing_group(&self, cx: &mut Context<Self>) -> FormGroup {
        let bardo = self.bardo.read(cx);
        let stepper = |format: VideoFormat, ids: [&'static str; 2], names: [Text; 2]| {
            let limit = bardo.still_limits().of(format);
            let seconds = i64::from(limit.seconds());
            let button = |id, icon, name, to: i64, last: bool| {
                kit::icon_button(id, icon, tr(bardo, name), kit::Rank::Secondary)
                    .disabled(last)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.set_still_limit(format, to, cx)
                    }))
            };
            let value = bardo.text_with(Text::SettingsPacingValue, &[("n", &seconds.to_string())]);
            h_flex()
                .gap_2()
                .items_center()
                .child(button(
                    ids[0],
                    IconName::Minus,
                    names[0],
                    seconds - 1,
                    limit.seconds() <= StillLimit::MIN,
                ))
                .child(
                    div()
                        .text_body()
                        .font_semibold()
                        .child(SharedString::from(value)),
                )
                .child(button(
                    ids[1],
                    IconName::Plus,
                    names[1],
                    seconds + 1,
                    limit.seconds() >= StillLimit::MAX,
                ))
        };
        let short = stepper(
            VideoFormat::Short,
            ["still-limit-short-less", "still-limit-short-more"],
            [Text::SettingsPacingShortLess, Text::SettingsPacingShortMore],
        );
        let long = stepper(
            VideoFormat::Long,
            ["still-limit-long-less", "still-limit-long-more"],
            [Text::SettingsPacingLongLess, Text::SettingsPacingLongMore],
        );
        FormGroup::new(tr(bardo, Text::SettingsPacing))
            .note(guide::hint(
                bardo,
                tr(bardo, Text::SettingsPacingHint),
                guide::refs::DOSSIER_SETTINGS_PACING,
                true,
            ))
            .field(FormField::new(tr(bardo, Text::SettingsPacingShort), short))
            .field(
                FormField::new(tr(bardo, Text::SettingsPacingLong), long)
                    .failed(self.pacing_error.map(|error| tr(bardo, error))),
            )
            .anchor(TourAnchor::Control(Control::SettingsPacing))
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
            .note(FieldHint::always(tr(bardo, Text::ReviewModelHint)))
            .field(
                FormField::unlabeled(h_flex().flex_wrap().child(segments))
                    .failed(self.review_model_error.map(|error| tr(bardo, error)))
                    .hint(FieldHint::always(tr(
                        bardo,
                        Text::ReviewModelDescription(chosen),
                    ))),
            )
            .anchor(TourAnchor::Control(Control::SettingsReviewModel))
    }

    /// Settings › Dossier: the licences found media may have, and *Allow
    /// ShareAlike licences* (#439).
    fn licences_group(&self, cx: &mut Context<Self>) -> FormGroup {
        let bardo = self.bardo.read(cx);
        let allowed = bardo.allow_share_alike();
        let tokens = look(cx).tokens;
        // One line per family: the CC versions share theirs.
        let mut families: Vec<LicenceCode> = Vec::new();
        for code in LicenceCode::catalog() {
            let family = |code: LicenceCode| match code {
                LicenceCode::CcBy(_) => 1,
                LicenceCode::CcBySa(_) => 2,
                _ => 0,
            };
            if family(code) == 0 || families.iter().all(|seen| family(*seen) != family(code)) {
                families.push(code);
            }
        }
        let line = |code: LicenceCode| {
            let terms = code.terms();
            let credit = if terms.attribution == Attribution::Required {
                Text::LicenceCreditRequired
            } else {
                Text::LicenceCreditedAnyway
            };
            let offered = if code.offered(allowed) && code.needs_review_to_approve() {
                Text::LicenceOfferedReviewed
            } else if code.offered(allowed) {
                Text::LicenceOffered
            } else {
                Text::LicenceShareAlikeOff
            };
            v_flex()
                .gap(kit::scaled(2.))
                .py_1()
                .border_b_1()
                .border_color(tokens.border)
                .child(
                    h_flex()
                        .flex_wrap()
                        .gap_x_2()
                        .child(
                            div()
                                .min_w_0()
                                .text_body()
                                .child(tr(bardo, Text::LicenceName(code))),
                        )
                        .child(kit::field_note(tr(bardo, offered), cx).min_w_0()),
                )
                .child(kit::field_note(tr(bardo, credit), cx))
                .children(code.conditions().into_iter().map(|condition| {
                    kit::field_note(
                        format!("• {}", bardo.text(Text::LicenceConditionText(condition))),
                        cx,
                    )
                }))
        };
        let share_alike = kit::checkbox(
            "settings-share-alike",
            tr(bardo, Text::SettingsShareAlike),
            allowed,
        )
        .on_click(cx.listener(|this, checked: &bool, _, cx| {
            let on = *checked;
            let saved = this
                .bardo
                .update(cx, |bardo, _| bardo.set_allow_share_alike(on));
            this.share_alike_error = saved.err().map(|_| Text::SettingsShareAlikeNotSaved);
            cx.notify();
        }));
        FormGroup::new(tr(bardo, Text::SettingsLicencesTitle))
            .note(guide::hint(
                bardo,
                tr(bardo, Text::SettingsLicencesHint),
                guide::refs::DOSSIER_SETTINGS_LICENCES,
                true,
            ))
            .field(
                FormField::unlabeled(share_alike)
                    .failed(self.share_alike_error.map(|error| tr(bardo, error)))
                    .hint(guide::hint(
                        bardo,
                        tr(bardo, Text::SettingsShareAlikeHint),
                        guide::refs::DOSSIER_SHARE_ALIKE,
                        true,
                    ))
                    .wide(),
            )
            .body(v_flex().children(families.into_iter().map(line)))
            .body(kit::field_note(
                tr(bardo, Text::SettingsLicencesRefused),
                cx,
            ))
            .anchor(TourAnchor::Control(Control::SettingsLicences))
    }

    /// Settings › Metrics: when a start syncs the posts' numbers.
    fn render_metrics(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        // What the mark said shows before the line that was always there
        // while the picker holds the focus.
        let hint = if kit::holds_focus(&self.metrics_sync, window, cx) {
            guide::hint(
                bardo,
                format!(
                    "{} {}",
                    bardo.text(Text::MetricsSettingHint),
                    bardo.text(Text::MetricsSyncHint)
                )
                .into(),
                guide::refs::METRICS_ON_START,
                true,
            )
        } else {
            FieldHint::always(tr(bardo, Text::MetricsSyncHint))
        };
        let sync = FormGroup::unnamed().field(
            FormField::new(
                tr(bardo, Text::MetricsSettingLabel),
                kit::select(&self.metrics_sync),
            )
            .failed(self.metrics_error.map(|error| tr(bardo, error)))
            .hint(hint)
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
        let preview = h_flex()
            .h(kit::scaled(70.))
            .bg(c(p.app))
            .child(
                v_flex()
                    .w(kit::scaled(40.))
                    .h_full()
                    .gap_1()
                    .p_2()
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
            .w(kit::scaled(186.))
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
                    .px(kit::scaled(10.))
                    .py_2()
                    .border_t_1()
                    .border_color(t.border)
                    .child(
                        div()
                            .text_body()
                            .font_semibold()
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(name.clone()),
                    )
                    .child(
                        h_flex()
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

impl Render for SettingsScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = match (self.tab, self.setup) {
            (tab, Some(target)) if target.tab() == tab => self.render_setup(target, cx),
            (tab, _) => self.render_tab(tab, window, cx),
        };
        let bardo = self.bardo.read(cx);
        // Many tabs on one row: the ones with no room wait in its
        // menu, the one on screen never among them (#399).
        let tabs: Vec<SettingsTab> = SettingsTab::offered().collect();
        let labels = tabs.iter().map(|tab| tr(bardo, tab.label())).collect();
        let this = cx.entity().downgrade();
        let mut header = Header::place(bardo, Destination::Settings, cx);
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
        header.tabs = Some(PlaceTabs {
            items: labels,
            selected: tabs.iter().position(|tab| *tab == self.tab).unwrap_or(0),
            on_pick: Rc::new(move |index, _, cx| {
                if let Some(tab) = tabs.get(index) {
                    let _ = this.update(cx, |this, cx| this.show_tab(*tab, cx));
                }
            }),
            anchor: Some(TourAnchor::Toolbar),
            end: Vec::new(),
        });
        let mut parts = ScreenParts::new(header);
        parts.content = vec![body];
        parts.scroll = Some(self.scroll.clone());
        layout::screen(parts, cx)
    }
}
