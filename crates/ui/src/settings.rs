//! Settings screen. The API keys tab picks the decision engine and has one
//! card per provider to save, replace, test and remove its key; the
//! Networks tab keeps the OAuth app credentials Bardo signs in to networks
//! with; the Publishing tab turns the
//! background agent on and off; the Appearance tab picks the interface style,
//! the theme and the interface language; the Metrics tab picks when a
//! start syncs public post numbers; the Backup tab backs up and restores
//! (`crate::backup`); the About tab shows the version and exports
//! diagnostics. Each key and app card opens a setup
//! screen in its tab (issue #129): the guide's steps for getting it, with
//! links to the provider's pages, then the card itself. Rules, storage and
//! the test call live in `bardo_app`; this file maps clicks to use cases and
//! results to text.

use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use bardo_app::bardo_domain::{
    AppCredentialsFieldError, Attribution, BYTEPLUS_DEFAULT_REGION, BytePlusField,
    BytePlusFieldError, ChatPlacement, DecisionEngineId, HelpModel, KeyCheckOutcome, LicenceCode,
    MetricsSyncOnStart, Network, Provider, ResearchDepth, ReuseThreshold, ReviewModel, ScenesView,
    ThemeFamily, ThemeMode, UiLanguage, UiStyle, UiTheme, UiThemePreference,
};
use bardo_app::{
    AgentStatus, AppCredentialsStatus, Bardo, Control, Destination, DisplayInfo, GpuInfo,
    GuideLink, GuidePlace, GuideRef, KeyState, PlanError, PlanState, PlanStatus, ProviderKeyStatus,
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
    AnyElement, App, ClickEvent, ClipboardItem, ElementId, Entity, Hsla, MouseButton, ScrollHandle,
    SharedString, Subscription, Task, Window, div, point, px, rems, rgb,
};

use crate::appearance::{self, look};
use crate::icons::Lucide;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::parts::{Header, PlaceTabs, ScreenParts};
use crate::shell::tr;
use crate::{guide, layout};

/// One theme in a light or dark picker.
#[derive(Clone)]
struct ThemeChoice {
    value: UiTheme,
    title: SharedString,
}

impl SearchableListItem for ThemeChoice {
    type Value = UiTheme;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn value(&self) -> &UiTheme {
        &self.value
    }
}

type ThemeSelect = Entity<SelectState<SearchableVec<ThemeChoice>>>;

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

fn theme_choices(bardo: &Bardo, mode: ThemeMode) -> SearchableVec<ThemeChoice> {
    SearchableVec::new(
        UiTheme::of_mode(mode)
            .map(|value| ThemeChoice {
                value,
                title: tr(bardo, Text::UiThemeName(value)),
            })
            .collect::<Vec<_>>(),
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

/// What the screen holds for one plan's card (ADR-0028).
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

/// The BytePlus card's five fields, saved together as its one key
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
    /// The setup screen open over its tab's cards.
    setup: Option<SetupTarget>,
    /// The setup screen's block was copied.
    copied: bool,
    rows: HashMap<Provider, KeyRow>,
    plan_rows: HashMap<Provider, PlanRow>,
    byteplus: BytePlusFields,
    credentials: HashMap<Network, CredentialsRow>,
    /// The light and dark slots of "follow Windows".
    light_theme: ThemeSelect,
    dark_theme: ThemeSelect,
    /// When a start syncs metrics.
    metrics_sync: SyncSelect,
    /// Why the last metrics setting was not saved.
    metrics_error: Option<Text>,
    /// Why the default research depth was not saved (#436).
    depth_error: Option<Text>,
    /// Why *Allow ShareAlike licences* could not be saved (#439).
    share_alike_error: Option<Text>,
    /// Why the media review model was not saved (#441).
    review_model_error: Option<Text>,
    /// Why the reuse threshold could not be saved (#444).
    reuse_threshold_error: Option<Text>,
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
    labeled: Option<(UiLanguage, UiThemePreference)>,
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
        let (light, dark) = follow_pair(bardo.read(cx).ui_theme());
        let mut select = |mode, theme: UiTheme| {
            let choices = theme_choices(bardo.read(cx), mode);
            let at = UiTheme::of_mode(mode).position(|t| t == theme).unwrap_or(0);
            cx.new(|cx| SelectState::new(choices, Some(IndexPath::new(at)), window, cx))
        };
        let light_theme = select(ThemeMode::Light, light);
        let dark_theme = select(ThemeMode::Dark, dark);
        for (select, mode) in [
            (&light_theme, ThemeMode::Light),
            (&dark_theme, ThemeMode::Dark),
        ] {
            subscriptions.push(cx.subscribe_in(
                select,
                window,
                move |this, _, event: &SelectEvent<SearchableVec<ThemeChoice>>, window, cx| {
                    let SelectEvent::Confirm(Some(theme)) = event else {
                        return;
                    };
                    let (light, dark) = follow_pair(this.bardo.read(cx).ui_theme());
                    let preference = match mode {
                        ThemeMode::Light => UiThemePreference::FollowSystem {
                            light: *theme,
                            dark,
                        },
                        ThemeMode::Dark => UiThemePreference::FollowSystem {
                            light,
                            dark: *theme,
                        },
                    };
                    this.set_theme(preference, window, cx);
                },
            ));
        }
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
        let mut screen = Self {
            bardo,
            tab: SettingsTab::Keys,
            setup: None,
            copied: false,
            rows,
            plan_rows: HashMap::new(),
            byteplus,
            credentials,
            light_theme,
            dark_theme,
            metrics_sync,
            metrics_error: None,
            depth_error: None,
            share_alike_error: None,
            review_model_error: None,
            reuse_threshold_error: None,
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
        screen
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

    /// The tab's cards, with no setup screen over them.
    pub fn show_tab(&mut self, tab: SettingsTab, cx: &mut Context<Self>) {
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

    /// Back from a setup screen to its tab's cards.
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

    /// Placeholders and theme names follow the interface language.
    fn relabel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        let now = (bardo.ui_language(), bardo.ui_theme());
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
        let (light, dark) = follow_pair(self.bardo.read(cx).ui_theme());
        for (select, mode, theme) in [
            (self.light_theme.clone(), ThemeMode::Light, light),
            (self.dark_theme.clone(), ThemeMode::Dark, dark),
        ] {
            let choices = theme_choices(self.bardo.read(cx), mode);
            select.update(cx, |select, cx| {
                select.set_items(choices, window, cx);
                select.set_selected_value(&theme, window, cx);
            });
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

    /// Saves how the theme is picked and shows the theme it picks now.
    fn set_theme(
        &mut self,
        preference: UiThemePreference,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let result = self.bardo.update(cx, |bardo, cx| {
            let result = bardo.set_ui_theme(preference);
            cx.notify();
            result
        });
        match result {
            Ok(()) => {
                self.appearance_error = None;
                appearance::follow(preference, appearance::system_mode(window), cx);
            }
            Err(_) => self.appearance_error = Some(Text::UiThemeNotSaved),
        }
        cx.notify();
    }

    /// Saves the interface style and arranges every screen in it at once.
    fn set_style(&mut self, chosen: UiStyle, cx: &mut Context<Self>) {
        let result = self.bardo.update(cx, |bardo, cx| {
            let result = bardo.set_ui_style(chosen);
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
            Err(_) => self.appearance_error = Some(Text::UiStyleNotSaved),
        }
        cx.notify();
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

    /// Saves the BytePlus card's fields as its one key; the secrets are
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
                        let text = bardo.text_with(
                            Text::PlanChecked,
                            &[
                                ("plan", &bardo.plan_name(&account.plan)),
                                ("credits", &bardo.credits(account.credits)),
                            ],
                        );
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
        if let Err(error) = result {
            self.plan_failed(provider, &error, cx);
        }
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

    /// A network's app card. The tour lights the first card's parts
    /// (`first`); on the setup screen (`in_setup`) the card has no Step by
    /// step, since its steps are right above it.
    fn render_credentials_card(
        &self,
        status: AppCredentialsStatus,
        first: bool,
        in_setup: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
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
        let tokens = look(cx).tokens;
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
        // The tour shows the first card's state, and the card itself.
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
        let field_error = |fields: &[AppCredentialsFieldError]| {
            let error = row.field_errors.iter().find(|e| fields.contains(e))?;
            Some(
                div()
                    .text_caption()
                    .text_color(tokens.danger)
                    .child(tr(bardo, Text::AppCredentialsFieldError(network, *error))),
            )
        };
        let field = |label: Text, input: &Entity<InputState>, fields| {
            v_flex()
                .flex_1()
                .min_w(kit::scaled(240.))
                .gap_1()
                .child(div().text_body().font_semibold().child(tr(bardo, label)))
                .child(kit::input(input))
                .children(field_error(fields))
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
        // One row per key: none of them is the screen's primary action.
        let save = save.outline();
        // YouTube's app waits for the privacy policy (ADR-0012).
        let consent = (network == Network::YouTube && !bardo.privacy_accepted())
            .then(|| crate::privacy::consent(&self.bardo, "credentials", cx));
        let save = save.disabled(consent.is_some());
        let error = row
            .error
            .map(|error| kit::notice(Tone::Danger, tr(bardo, error), cx));

        let card =
            kit::card(cx)
                .p_4()
                .gap_3()
                .child(
                    h_flex()
                        .flex_wrap()
                        .justify_between()
                        .gap_3()
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w(kit::scaled(240.))
                                .gap(kit::scaled(2.))
                                .child(
                                    div()
                                        .font_semibold()
                                        .child(tr(bardo, Text::AppCredentialsName(network))),
                                )
                                .child(
                                    div()
                                        .text_caption()
                                        .text_color(tokens.text2)
                                        .child(tr(bardo, Text::AppCredentialsPurpose(network))),
                                )
                                .when(!in_setup, |column| {
                                    // Each its own width, at the start of
                                    // the line.
                                    let lit = |anchor, button: Option<Button>| {
                                        button.map(|button| {
                                            if first {
                                                kit::anchor_in(anchor, button, scroll)
                                                    .into_any_element()
                                            } else {
                                                button.into_any_element()
                                            }
                                        })
                                    };
                                    column.child(
                                        h_flex()
                                            .flex_wrap()
                                            .ml(kit::scaled(-6.))
                                            .gap_1()
                                            .children(lit(
                                                TourAnchor::Control(Control::CredentialsSetup),
                                                steps,
                                            ))
                                            .children(lit(
                                                TourAnchor::Control(Control::CredentialsAudits),
                                                audits,
                                            )),
                                    )
                                }),
                        )
                        .child(state),
                )
                .children(consent)
                .child(
                    h_flex()
                        .flex_wrap()
                        .items_start()
                        .gap_3()
                        .child(field(
                            Text::ClientId(network),
                            &row.client_id,
                            CLIENT_ID_ERRORS,
                        ))
                        .child(field(
                            Text::ClientSecret(network),
                            &row.client_secret,
                            CLIENT_SECRET_ERRORS,
                        )),
                )
                .child(h_flex().gap_2().child(save).when(
                    status.state != KeyState::NotSet,
                    |actions| {
                        actions.child(
                            kit::button(
                                ("remove-credentials", network as usize),
                                tr(bardo, Text::RemoveAppCredentials),
                                kit::Rank::Quiet,
                            )
                            .on_click(cx.listener(
                                move |this, _: &ClickEvent, _, cx| {
                                    this.remove_credentials(network, cx)
                                },
                            )),
                        )
                    },
                ))
                .children(error);
        if first {
            kit::anchor_in(TourAnchor::Control(Control::CredentialsCard), card, scroll)
                .into_any_element()
        } else {
            card.into_any_element()
        }
    }

    fn render_networks(&self, cx: &mut Context<Self>) -> AnyElement {
        let statuses = self.bardo.read(cx).app_credentials();
        let cards: Vec<_> = statuses
            .into_iter()
            .enumerate()
            .map(|(index, status)| self.render_credentials_card(status, index == 0, false, cx))
            .collect();
        let bardo = self.bardo.read(cx);
        v_flex()
            .gap_3()
            .child(kit::anchor_in(
                TourAnchor::Control(Control::CredentialsWhy),
                kit::section_heading(tr(bardo, Text::AppCredentialsTitle)).child(
                    guide::labeled_info(
                        bardo,
                        "app-credentials-info",
                        Some(tr(bardo, Text::AppCredentialsInfo)),
                        tr(bardo, Text::AppCredentialsHint),
                        guide::refs::CREDENTIALS_KEPT,
                    ),
                ),
                Some(&self.scroll),
            ))
            .children(cards)
            .into_any_element()
    }

    /// A provider's card. The tour lights the first card (`first`), and the
    /// Test key of the first card with a saved key (`first_saved`). On the setup screen (`in_setup`) the card has no
    /// Step by step, since its steps are right above it.
    fn render_card(
        &self,
        status: ProviderKeyStatus,
        first: bool,
        first_saved: bool,
        in_setup: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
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
        let tokens = look(cx).tokens;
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
                    div()
                        .text_caption()
                        .text_color(tokens.text2)
                        .child(SharedString::from(
                            bardo.text_with(Text::KeyCheckDetail, &[("detail", &detail)]),
                        ))
                }))
        });
        let error = row
            .error
            .map(|error| kit::notice(Tone::Danger, tr(bardo, error), cx));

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
        // One row per key: none of them is the screen's primary action.
        let save = save.outline();
        // YouTube's key waits for the privacy policy (ADR-0012).
        let consent = (provider == Provider::YouTubeData && !bardo.privacy_accepted())
            .then(|| crate::privacy::consent(&self.bardo, "key", cx));
        let save = save.disabled(consent.is_some());

        let card = kit::card(cx)
            .p_4()
            .gap_2()
            .child(
                h_flex()
                    .justify_between()
                    .items_start()
                    .gap_3()
                    .child(
                        // Shrinks so the description wraps beside the state.
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(kit::scaled(2.))
                            .child(
                                div()
                                    .font_semibold()
                                    .child(tr(bardo, Text::ProviderName(provider))),
                            )
                            .child(
                                div()
                                    .text_caption()
                                    .text_color(tokens.text2)
                                    .child(tr(bardo, Text::ProviderPurpose(provider))),
                            )
                            .children(steps.map(|steps| {
                                // Its own width, at the start of the line.
                                h_flex().ml(kit::scaled(-6.)).child(if first {
                                    kit::anchor_in(
                                        TourAnchor::Control(Control::KeySetup),
                                        steps,
                                        scroll,
                                    )
                                    .into_any_element()
                                } else {
                                    steps.into_any_element()
                                })
                            })),
                    )
                    .child(div().flex_none().child(state)),
            )
            .children(consent)
            .children(byteplus)
            .child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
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
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, _, cx| {
                                if this.rows[&provider].testing.is_none() {
                                    this.test(provider, cx)
                                }
                            },
                        ));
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
                                move |this, _: &ClickEvent, _, cx| this.remove(provider, cx),
                            )),
                        )
                    }),
            )
            .children(error)
            .children(check);
        if first {
            kit::anchor_in(TourAnchor::Control(Control::KeyCard), card, scroll).into_any_element()
        } else {
            card.into_any_element()
        }
    }

    /// The BytePlus card's fields: the ModelArk key, the access key pair
    /// and the bucket with its region, each with what is wrong with it.
    fn render_byteplus_fields(&self, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let tokens = look(cx).tokens;
        let field = |field: BytePlusField| {
            let error = self
                .byteplus
                .errors
                .iter()
                .find(|error| error.field() == field)
                .map(|error| {
                    div()
                        .text_caption()
                        .text_color(tokens.danger)
                        .child(tr(bardo, Text::BytePlusFieldError(*error)))
                });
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
            .child(
                div()
                    .text_caption()
                    .text_color(tokens.text2)
                    .child(tr(bardo, Text::BytePlusCardNote)),
            )
            .into_any_element()
    }

    /// A plan's card (ADR-0028): signed in or not, the plan and its
    /// credits, and signing in, checking and signing out. The tour lights
    /// the first one (`first`).
    fn render_plan_card(
        &self,
        status: PlanStatus,
        first: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let provider = status.provider;
        let bardo = self.bardo.read(cx);
        let tokens = look(cx).tokens;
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
            .map(|account| {
                bardo.text_with(
                    Text::PlanConnected,
                    &[
                        ("plan", &bardo.plan_name(&account.plan)),
                        ("credits", &bardo.credits(account.credits)),
                    ],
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
            // One row per plan: none is the screen's primary action.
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
                                    Text::PlanCheck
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
        let card =
            kit::card(cx)
                .p_4()
                .gap_2()
                .child(
                    h_flex()
                        .justify_between()
                        .items_start()
                        .gap_3()
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap(kit::scaled(2.))
                                .child(
                                    div()
                                        .font_semibold()
                                        .child(tr(bardo, Text::ProviderName(provider))),
                                )
                                .child(
                                    div()
                                        .text_caption()
                                        .text_color(tokens.text2)
                                        .child(tr(bardo, Text::ProviderPurpose(provider))),
                                )
                                .children(account.map(|account| {
                                    div().text_body().font_semibold().child(account)
                                })),
                        )
                        .child(div().flex_none().child(state)),
                )
                .child(actions)
                .children(notice);
        if first {
            kit::anchor_in(
                TourAnchor::Control(Control::PlanCard),
                card,
                Some(&self.scroll),
            )
            .into_any_element()
        } else {
            card.into_any_element()
        }
    }

    /// The plans Bardo signs in to instead of a key, under the keys.
    fn render_plans(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let plans = self.bardo.read(cx).plans();
        if plans.is_empty() {
            return None;
        }
        let cards: Vec<_> = plans
            .into_iter()
            .enumerate()
            .map(|(index, status)| self.render_plan_card(status, index == 0, cx))
            .collect();
        let bardo = self.bardo.read(cx);
        Some(
            v_flex()
                .gap_3()
                .child(
                    kit::section_heading(tr(bardo, Text::PlansTitle)).child(guide::info(
                        bardo,
                        "plans-info",
                        tr(bardo, Text::PlansHint),
                        guide::refs::HIGGSFIELD_PLAN,
                    )),
                )
                .children(cards)
                .into_any_element(),
        )
    }

    fn render_keys(&self, cx: &mut Context<Self>) -> AnyElement {
        let plans = self.render_plans(cx);
        let statuses = self.bardo.read(cx).provider_keys();
        let first_saved = statuses
            .iter()
            .position(|status| matches!(status.state, KeyState::Saved { .. }));
        let cards: Vec<_> = statuses
            .into_iter()
            .enumerate()
            .map(|(index, status)| {
                self.render_card(status, index == 0, Some(index) == first_saved, false, cx)
            })
            .collect();
        let bardo = self.bardo.read(cx);
        v_flex()
            .gap_3()
            .children(
                self.engine_error
                    .map(|error| kit::notice(Tone::Danger, tr(bardo, error), cx)),
            )
            .child(kit::anchor_in(
                TourAnchor::Control(Control::DecisionEngine),
                kit::field(
                    tr(bardo, Text::DecisionEngineLabel),
                    Some(guide::info(
                        bardo,
                        "decision-engine-info",
                        tr(bardo, Text::DecisionEngineHint),
                        guide::refs::DECISION_ENGINE,
                    )),
                    div()
                        .w(kit::scaled(280.))
                        .child(kit::select(&self.decision_engine))
                        .into_any_element(),
                    Some(
                        div()
                            .text_caption()
                            .text_color(look(cx).tokens.text2)
                            .child(tr(bardo, Text::DecisionEngineCaption))
                            .into_any_element(),
                    ),
                ),
                Some(&self.scroll),
            ))
            .children(
                self.limit_error
                    .map(|error| kit::notice(Tone::Danger, tr(bardo, error), cx)),
            )
            .child(kit::anchor_in(
                TourAnchor::Control(Control::AnalysisLimit),
                kit::field(
                    tr(bardo, Text::SettingsAnalysisLimit),
                    Some(guide::info(
                        bardo,
                        "analysis-limit-info",
                        tr(bardo, Text::SettingsAnalysisLimitHint),
                        guide::refs::ANALYSIS_LIMIT,
                    )),
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(div().w_20().child(kit::input(&self.analysis_limit)))
                        .child(
                            div()
                                .text_body()
                                .text_color(look(cx).tokens.text2)
                                .child(tr(bardo, Text::SettingsAnalysisLimitMinutes)),
                        )
                        .into_any_element(),
                    Some(
                        div()
                            .text_caption()
                            .text_color(look(cx).tokens.text2)
                            .child(tr(bardo, Text::SettingsAnalysisLimitCaption))
                            .into_any_element(),
                    ),
                ),
                Some(&self.scroll),
            ))
            .child(kit::anchor_in(
                TourAnchor::Control(Control::KeysKept),
                kit::section_heading(tr(bardo, Text::ProviderKeysTitle)).child(
                    guide::labeled_info(
                        bardo,
                        "provider-keys-info",
                        Some(tr(bardo, Text::ProviderKeysInfo)),
                        tr(bardo, Text::ProviderKeysHint),
                        guide::refs::KEYS_KEPT,
                    ),
                ),
                Some(&self.scroll),
            ))
            .children(cards)
            .children(plans)
            .into_any_element()
    }

    fn render_tab(&self, tab: SettingsTab, cx: &mut Context<Self>) -> AnyElement {
        match tab {
            SettingsTab::Keys => self.render_keys(cx),
            SettingsTab::Networks => self.render_networks(cx),
            SettingsTab::Publishing => self.render_publishing(cx),
            SettingsTab::Appearance => self.render_appearance(cx),
            SettingsTab::Metrics => self.render_metrics(cx),
            SettingsTab::Dossier => self.render_dossier(cx),
            SettingsTab::MediaBanks => self.media_banks.clone().into_any_element(),
            SettingsTab::Storage => self.storage.clone().into_any_element(),
            SettingsTab::Project => self.project_keys.clone().into_any_element(),
            SettingsTab::Backup => self.backup.clone().into_any_element(),
            SettingsTab::About => self.render_about(cx),
        }
    }

    /// A card's Step by step, which opens its setup screen.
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
    /// the key or registering the app, and the card to paste into.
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
        let back = kit::button_with_icon(
            "setup-back",
            IconName::ChevronLeft,
            SharedString::from(bardo.text_with(Text::SetupBack, &[("tab", &tab_name)])),
            kit::Rank::Quiet,
        )
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.close_setup(cx)));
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
                    column.child(div().font_semibold().child(section.title))
                })
                // List items are indented but wrap at the full width; the
                // padding keeps their line ends from being cut off.
                .child(div().w_full().pr(kit::scaled(40.)).child(body))
        });
        let card = match target {
            SetupTarget::Key(provider) => self
                .bardo
                .read(cx)
                .provider_keys()
                .into_iter()
                .find(|status| status.provider == provider)
                .map(|status| self.render_card(status, false, false, true, cx)),
            SetupTarget::App(network) => self
                .bardo
                .read(cx)
                .app_credentials()
                .into_iter()
                .find(|status| status.network == network)
                .map(|status| self.render_credentials_card(status, false, true, cx)),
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
            .children(card)
            .into_any_element()
    }

    fn render_appearance(&self, cx: &mut Context<Self>) -> AnyElement {
        // One card per interface style, however many there are.
        let chosen_style = self.bardo.read(cx).ui_style();
        let styles: Vec<AnyElement> = UiStyle::ALL
            .iter()
            .map(|style| self.style_card(*style, *style == chosen_style, cx))
            .collect();
        let cards: Vec<AnyElement> = {
            let fixed = match self.bardo.read(cx).ui_theme() {
                UiThemePreference::Fixed(theme) => Some(theme),
                UiThemePreference::FollowSystem { .. } => None,
            };
            UiTheme::ALL
                .into_iter()
                .map(|theme| self.theme_card(theme, fixed == Some(theme), cx))
                .collect()
        };
        let bardo = self.bardo.read(cx);
        let tokens = look(cx).tokens;
        let preference = bardo.ui_theme();
        let following = matches!(preference, UiThemePreference::FollowSystem { .. });

        let option = |id: &'static str, on: bool, title: Text, hint: Text, cx: &App| {
            let t = look(cx).tokens;
            // Wraps the follow row's pickers under its text when the window
            // (or a monospace theme font) leaves no room beside it.
            h_flex()
                .id(id)
                .flex_wrap()
                .gap_3()
                .p_3()
                .rounded(t.radius_lg)
                .border(t.border_width)
                .border_color(if on { t.accent_edge } else { t.frame })
                .bg(if on { t.selected } else { t.surface })
                .cursor_pointer()
                .child(radio(on, cx))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w(kit::scaled(240.))
                        .child(div().font_semibold().child(tr(bardo, title)))
                        .child(
                            div()
                                .text_caption()
                                .text_color(t.text2)
                                .child(tr(bardo, hint)),
                        ),
                )
        };

        let follow = option(
            "theme-follow",
            following,
            Text::AppearanceFollowSystem,
            Text::AppearanceFollowSystemHint,
            cx,
        )
        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
            let preference = this.bardo.read(cx).ui_theme();
            if let UiThemePreference::Fixed(_) = preference {
                let (light, dark) = follow_pair(preference);
                this.set_theme(UiThemePreference::FollowSystem { light, dark }, window, cx);
            }
        }))
        .child(
            h_flex()
                .gap_2()
                // Opening a picker is not a click on the row: from a fixed
                // theme it would switch to following Windows at once.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .text_body()
                        .text_color(tokens.text2)
                        .child(tr(bardo, Text::AppearanceLight)),
                )
                .child(
                    div()
                        .w(kit::scaled(200.))
                        .child(kit::select(&self.light_theme)),
                )
                .child(
                    div()
                        .text_body()
                        .text_color(tokens.text2)
                        .child(tr(bardo, Text::AppearanceDark)),
                )
                .child(
                    div()
                        .w(kit::scaled(200.))
                        .child(kit::select(&self.dark_theme)),
                ),
        );

        let always = option(
            "theme-fixed",
            !following,
            Text::AppearanceFixed,
            Text::AppearanceFixedHint,
            cx,
        )
        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
            if matches!(
                this.bardo.read(cx).ui_theme(),
                UiThemePreference::FollowSystem { .. }
            ) {
                let current = look(cx).theme;
                this.set_theme(UiThemePreference::Fixed(current), window, cx);
            }
        }));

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

        // Each part the tour lights, in the page's scroll.
        let scroll = Some(&self.scroll);
        let part = |anchor: TourAnchor, children: Vec<AnyElement>| {
            kit::anchor_in(anchor, v_flex().gap_3().children(children), scroll)
        };
        let style_part = part(
            TourAnchor::Control(Control::AppearanceStyle),
            vec![
                kit::section_heading(tr(bardo, Text::AppearanceStyle))
                    .child(guide::info(
                        bardo,
                        "interface-style-info",
                        tr(bardo, Text::AppearanceStyleHint),
                        guide::refs::SETTINGS_INTERFACE_STYLE,
                    ))
                    .into_any_element(),
                h_flex()
                    .flex_wrap()
                    .items_stretch()
                    .gap_3()
                    .children(styles)
                    .into_any_element(),
            ],
        );
        let follow_part = part(
            TourAnchor::Control(Control::AppearanceFollow),
            vec![
                kit::section_heading(tr(bardo, Text::AppearanceTheme)).into_any_element(),
                follow.into_any_element(),
            ],
        );
        let theme_part = part(
            TourAnchor::Control(Control::AppearanceTheme),
            vec![
                always.into_any_element(),
                h_flex()
                    .flex_wrap()
                    .gap_3()
                    .children(cards)
                    .into_any_element(),
            ],
        );
        let language_part = part(
            TourAnchor::Control(Control::AppearanceLanguage),
            vec![
                kit::section_heading(tr(bardo, Text::UiLanguageLabel)).into_any_element(),
                h_flex().child(language_switch).into_any_element(),
            ],
        );
        // How a video's scenes are shown: the choice, and what it shows.
        let scenes_view = bardo.scenes_view();
        let scenes_part = part(
            TourAnchor::Control(Control::AppearanceScenesView),
            vec![
                kit::section_heading(tr(bardo, Text::AppearanceScenesView))
                    .child(guide::info(
                        bardo,
                        "scenes-view-info",
                        tr(bardo, Text::AppearanceScenesViewHint),
                        guide::refs::SETTINGS_SCENES_VIEW,
                    ))
                    .into_any_element(),
                h_flex()
                    .flex_wrap()
                    .child(kit::segmented(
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
                    ))
                    .into_any_element(),
                h_flex()
                    .flex_wrap()
                    .gap_1()
                    .text_caption()
                    .text_color(tokens.text2)
                    .child(tr(bardo, Text::ScenesViewDescription(scenes_view)))
                    // The style's own view says which one that is now.
                    .when(scenes_view == ScenesView::Style, |line| {
                        line.child(tr(bardo, Text::ScenesViewOfStyle(bardo.scenes_form())))
                    })
                    .into_any_element(),
            ],
        );
        // Where the scene chat opens (#371): the choice, and what it does.
        let placement = bardo.chat_placement();
        let chat_part = part(
            TourAnchor::Control(Control::AppearanceChatPlacement),
            vec![
                kit::section_heading(tr(bardo, Text::AppearanceChatPlacement))
                    .child(guide::info(
                        bardo,
                        "chat-placement-info",
                        tr(bardo, Text::AppearanceChatPlacementHint),
                        guide::refs::SETTINGS_CHAT_PLACEMENT,
                    ))
                    .into_any_element(),
                h_flex()
                    .flex_wrap()
                    .child(kit::segmented(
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
                    ))
                    .into_any_element(),
                div()
                    .text_caption()
                    .text_color(tokens.text2)
                    .child(tr(bardo, Text::ChatPlacementDescription(placement)))
                    .into_any_element(),
            ],
        );
        let tours_part = part(
            TourAnchor::Control(Control::AppearanceTours),
            vec![
                kit::section_heading(tr(bardo, Text::ToursSettingTitle)).into_any_element(),
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(
                        kit::checkbox(
                            "offer-screen-tours",
                            tr(bardo, Text::ToursSettingOffer),
                            bardo.offers_screen_tours(),
                        )
                        .on_click(cx.listener(
                            |this, checked: &bool, _, cx| {
                                this.set_offer_tours(*checked, cx);
                            },
                        )),
                    )
                    .child(guide::info(
                        bardo,
                        "offer-screen-tours-info",
                        tr(bardo, Text::ToursSettingHint),
                        guide::refs::SETTINGS_TOURS,
                    ))
                    .into_any_element(),
            ],
        );
        // Which model answers Ask Bardo (#422): the choice, and what it
        // costs.
        let help_model = bardo.help_model();
        let help_part = part(
            TourAnchor::Control(Control::AppearanceHelpModel),
            vec![
                kit::section_heading(tr(bardo, Text::HelpModelTitle))
                    .child(guide::info(
                        bardo,
                        "help-model-info",
                        tr(bardo, Text::HelpModelHint),
                        guide::refs::SETTINGS_HELP_MODEL,
                    ))
                    .into_any_element(),
                h_flex()
                    .flex_wrap()
                    .child(kit::segmented(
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
                    ))
                    .into_any_element(),
                div()
                    .text_caption()
                    .text_color(tokens.text2)
                    .child(tr(bardo, Text::HelpModelDescription(help_model)))
                    .into_any_element(),
            ],
        );

        v_flex()
            .gap_3()
            .children(
                self.appearance_error
                    .map(|error| kit::notice(Tone::Danger, tr(bardo, error), cx)),
            )
            .child(style_part)
            .child(div().h_2())
            .child(follow_part)
            .child(theme_part)
            .child(div().h_2())
            .child(language_part)
            .child(div().h_2())
            .child(scenes_part)
            .child(div().h_2())
            .child(chat_part)
            .child(div().h_2())
            .child(tours_part)
            .child(div().h_2())
            .child(help_part)
            .into_any_element()
    }

    fn render_publishing(&self, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let t = look(cx).tokens;
        let scroll = Some(&self.scroll);
        let working = self.agent_work.is_some();
        let status = bardo.background_agent();
        let (tone, label) = match status {
            AgentStatus::Off => (Tone::Neutral, Text::AgentStatusOff),
            AgentStatus::Running => (Tone::Success, Text::AgentStatusRunning),
            AgentStatus::NotRunning => (Tone::Warning, Text::AgentStatusNotRunning),
        };
        let switch = kit::anchor_in(
            TourAnchor::Control(Control::AgentSwitch),
            v_flex()
                .gap_1()
                .child(
                    div()
                        .text_body()
                        .font_semibold()
                        .child(tr(bardo, Text::AgentQuestion)),
                )
                .child(
                    div()
                        .text_body()
                        .text_color(t.text2)
                        .child(tr(bardo, Text::AgentExplanation)),
                )
                .child(
                    h_flex()
                        .pt_1()
                        .gap_1()
                        .items_center()
                        .child(
                            kit::checkbox(
                                "background-agent",
                                tr(bardo, Text::AgentSwitch),
                                status != AgentStatus::Off,
                            )
                            .disabled(working)
                            .on_click(cx.listener(
                                |this, checked: &bool, _, cx| {
                                    this.set_background_agent(*checked, cx);
                                },
                            )),
                        )
                        .child(guide::info(
                            bardo,
                            "background-agent-info",
                            tr(bardo, Text::AgentHint),
                            guide::refs::AGENT_ON,
                        )),
                ),
            scroll,
        );
        let state = if working {
            kit::notice(Tone::Info, tr(bardo, Text::AgentWorking), cx)
        } else {
            kit::notice(tone, tr(bardo, label), cx)
        };
        let status_part = kit::anchor_in(
            TourAnchor::Control(Control::AgentStatus),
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
            scroll,
        );
        let note = |text: Text| {
            div()
                .text_caption()
                .text_color(t.text2)
                .child(tr(bardo, text))
        };
        v_flex()
            .max_w(kit::scaled(720.))
            .gap_3()
            .children(
                self.agent_error
                    .map(|error| kit::notice(Tone::Danger, tr(bardo, error), cx)),
            )
            .child(kit::section_heading(tr(bardo, Text::AgentTitle)))
            .child(switch)
            .child(status_part)
            .child(div().h_1())
            .child(note(Text::AgentSends))
            .child(note(Text::AgentLimits))
            .into_any_element()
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
    /// (issue #140).
    fn render_about(&self, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let look = look(cx);
        let t = look.tokens;
        let scroll = Some(&self.scroll);
        let about = bardo.about();
        let body = |text: String| div().text_body().text_color(t.text2).child(text);
        let version = kit::anchor_in(
            TourAnchor::Control(Control::AboutVersion),
            v_flex()
                .gap_2()
                .child(crate::brand::Lockup::new(
                    px(40.),
                    crate::brand::Ink::interface(look.theme, t.accent_text),
                    t.text,
                ))
                .child(
                    div()
                        .text_body()
                        .font_semibold()
                        .child(bardo.text_with(Text::AboutVersion, &[("version", about.version)])),
                )
                .child(body(bardo.text(Text::AboutSummary).into_owned()))
                .when(
                    bardo_storage::data_home() == bardo_storage::DataHome::Development,
                    |about| about.child(kit::notice(Tone::Info, tr(bardo, Text::AboutDevCopy), cx)),
                ),
            scroll,
        );
        let source = about.ffmpeg_source.clone();
        let license = about.ffmpeg_license.clone();
        let ffmpeg = kit::anchor_in(
            TourAnchor::Control(Control::AboutFfmpeg),
            v_flex()
                .gap_2()
                .child(kit::section_heading(tr(bardo, Text::AboutFfmpegTitle)))
                .child(body(bardo.text_with(
                    Text::AboutFfmpeg,
                    &[("version", about.ffmpeg_version.as_str())],
                )))
                .child(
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
                ),
            scroll,
        );
        let notices_path = about.notices.clone();
        let notices = kit::anchor_in(
            TourAnchor::Control(Control::AboutNotices),
            v_flex()
                .gap_2()
                .child(kit::section_heading(tr(bardo, Text::AboutNoticesTitle)))
                .child(body(bardo.text(Text::AboutNotices).into_owned()))
                .child(match notices_path {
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
                    None => div()
                        .text_caption()
                        .text_color(t.text2)
                        .child(tr(bardo, Text::AboutNoNotices))
                        .into_any_element(),
                }),
            scroll,
        );
        let exporting = self.diagnostics.is_some();
        let diagnostics = kit::anchor_in(
            TourAnchor::Control(Control::AboutDiagnostics),
            v_flex()
                .gap_2()
                .child(kit::section_heading(tr(bardo, Text::AboutDiagnosticsTitle)))
                .child(body(bardo.text(Text::AboutDiagnostics).into_owned()))
                .child(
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
                                |this, _: &ClickEvent, window, cx| {
                                    this.export_diagnostics(window, cx)
                                },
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
                .children(self.diagnostics_notice.as_ref().map(|notice| {
                    match notice {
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
                    }
                })),
            scroll,
        );
        v_flex()
            .max_w(kit::scaled(720.))
            .gap_5()
            .child(version)
            .child(self.updates.clone())
            .child(self.privacy.clone())
            .child(ffmpeg)
            .child(notices)
            .child(diagnostics)
            .into_any_element()
    }

    /// Settings › Dossier: the default research depth (#436).
    fn render_dossier(&self, cx: &mut Context<Self>) -> AnyElement {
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
        v_flex()
            .gap_3()
            .children(
                self.depth_error
                    .map(|error| kit::notice(Tone::Danger, tr(bardo, error), cx)),
            )
            .child(kit::anchor_in(
                TourAnchor::Control(Control::SettingsResearchDepth),
                kit::field(
                    tr(bardo, Text::SettingsResearchDepth),
                    Some(guide::info(
                        bardo,
                        "settings-research-depth-info",
                        tr(bardo, Text::SettingsResearchDepthHint),
                        guide::refs::DOSSIER_RESEARCH_DEPTH,
                    )),
                    depths.into_any_element(),
                    Some(
                        div()
                            .text_caption()
                            .text_color(look(cx).tokens.text2)
                            .child(tr(bardo, Text::SettingsResearchDepthHint))
                            .into_any_element(),
                    ),
                ),
                Some(&self.scroll),
            ))
            .child(kit::anchor_in(
                TourAnchor::Control(Control::SettingsDossierChannels),
                kit::card(cx)
                    .p_4()
                    .gap_2()
                    .child(
                        h_flex()
                            .gap_1()
                            .items_center()
                            .child(kit::section_heading(tr(
                                bardo,
                                Text::SettingsDossierChannelsTitle,
                            )))
                            .child(guide::info(
                                bardo,
                                "settings-dossier-channels-info",
                                tr(bardo, Text::SettingsDossierChannelsHint),
                                guide::refs::DOSSIER_SETTINGS_CHANNELS,
                            )),
                    )
                    .child(
                        div()
                            .text_caption()
                            .text_color(look(cx).tokens.text2)
                            .child(tr(
                                bardo,
                                if overrides.is_empty() {
                                    Text::SettingsDossierChannelsNone
                                } else {
                                    Text::SettingsDossierChannelsHint
                                },
                            )),
                    )
                    .children(overrides.into_iter().map(|(name, depth)| {
                        div().text_body().child(bardo.text_with(
                            Text::SettingsDossierChannelLine,
                            &[
                                ("channel", &name),
                                ("depth", &bardo.text(Text::DossierDepthName(depth))),
                            ],
                        ))
                    }))
                    .child(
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
                    ),
                Some(&self.scroll),
            ))
            .child(kit::anchor_in(
                TourAnchor::Control(Control::SettingsDossierSent),
                kit::card(cx)
                    .p_4()
                    .gap_2()
                    .child(kit::section_heading(tr(
                        bardo,
                        Text::SettingsDossierSentTitle,
                    )))
                    .child(
                        div()
                            .text_body()
                            .text_color(look(cx).tokens.text2)
                            .child(tr(bardo, Text::SettingsDossierSentBody)),
                    )
                    .child(
                        h_flex().child(
                            kit::button(
                                "settings-dossier-sent-read",
                                tr(bardo, Text::SettingsDossierSentRead),
                                kit::Rank::Quiet,
                            )
                            .on_click(|_, window, cx| {
                                guide::open_section(guide::refs::PRIVACY_SHARED, window, cx)
                            }),
                        ),
                    ),
                Some(&self.scroll),
            ))
            .child(kit::anchor_in(
                TourAnchor::Control(Control::SettingsLicences),
                self.render_licences(cx),
                Some(&self.scroll),
            ))
            .child(kit::anchor_in(
                TourAnchor::Control(Control::SettingsReviewModel),
                self.render_review_model(cx),
                Some(&self.scroll),
            ))
            .child(self.render_reuse_threshold(cx))
            .into_any_element()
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
    fn render_reuse_threshold(&self, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let tokens = look(cx).tokens;
        let threshold = bardo.reuse_threshold();
        let percent = i64::from(threshold.percent());
        let step = i64::from(ReuseThreshold::STEP);
        kit::card(cx)
            .p_4()
            .gap_2()
            .child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(kit::section_heading(tr(
                        bardo,
                        Text::SettingsReuseThreshold,
                    )))
                    .child(guide::info(
                        bardo,
                        "settings-reuse-threshold-info",
                        tr(bardo, Text::SettingsReuseThresholdHint),
                        guide::refs::DOSSIER_SETTINGS_REUSE,
                    )),
            )
            .child(
                div()
                    .text_body()
                    .text_color(tokens.text2)
                    .child(tr(bardo, Text::SettingsReuseThresholdHint)),
            )
            .children(
                self.reuse_threshold_error
                    .map(|error| kit::notice(Tone::Danger, tr(bardo, error), cx)),
            )
            .child(
                h_flex()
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
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, _, cx| {
                                this.set_reuse_threshold(percent - step, cx)
                            },
                        )),
                    )
                    .child(
                        div()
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
                        .on_click(cx.listener(
                            move |this, _: &ClickEvent, _, cx| {
                                this.set_reuse_threshold(percent + step, cx)
                            },
                        )),
                    ),
            )
            .into_any_element()
    }

    /// Settings › Dossier: which model the media review reads thumbnails
    /// with (#441).
    fn render_review_model(&self, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let tokens = look(cx).tokens;
        let chosen = bardo.media_review_model();
        kit::card(cx)
            .p_4()
            .gap_2()
            .child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(kit::section_heading(tr(bardo, Text::ReviewModelTitle)))
                    .child(guide::info(
                        bardo,
                        "settings-review-model-info",
                        tr(bardo, Text::ReviewModelHint),
                        guide::refs::DOSSIER_SETTINGS_REVIEW_MODEL,
                    )),
            )
            .child(
                div()
                    .text_body()
                    .text_color(tokens.text2)
                    .child(tr(bardo, Text::ReviewModelHint)),
            )
            .children(
                self.review_model_error
                    .map(|error| kit::notice(Tone::Danger, tr(bardo, error), cx)),
            )
            .child(
                h_flex().flex_wrap().child(kit::segmented(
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
                            this.review_model_error =
                                saved.err().map(|_| Text::ReviewModelNotSaved);
                            cx.notify();
                        }
                    }),
                    cx,
                )),
            )
            .child(
                div()
                    .text_caption()
                    .text_color(tokens.text2)
                    .child(tr(bardo, Text::ReviewModelDescription(chosen))),
            )
            .into_any_element()
    }

    /// Settings › Dossier: the licences found media may have, and *Allow
    /// ShareAlike licences* (#439).
    fn render_licences(&self, cx: &mut Context<Self>) -> AnyElement {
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
                        .child(div().text_body().child(tr(bardo, Text::LicenceName(code))))
                        .child(
                            div()
                                .text_caption()
                                .text_color(tokens.text2)
                                .child(tr(bardo, offered)),
                        ),
                )
                .child(
                    div()
                        .text_caption()
                        .text_color(tokens.text2)
                        .child(tr(bardo, credit)),
                )
                .children(code.conditions().into_iter().map(|condition| {
                    div().text_caption().text_color(tokens.text2).child(format!(
                        "• {}",
                        bardo.text(Text::LicenceConditionText(condition))
                    ))
                }))
        };
        kit::card(cx)
            .p_4()
            .gap_2()
            .child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(kit::section_heading(tr(bardo, Text::SettingsLicencesTitle)))
                    .child(guide::info(
                        bardo,
                        "settings-licences-info",
                        tr(bardo, Text::SettingsLicencesHint),
                        guide::refs::DOSSIER_SETTINGS_LICENCES,
                    )),
            )
            .child(
                div()
                    .text_body()
                    .text_color(tokens.text2)
                    .child(tr(bardo, Text::SettingsLicencesHint)),
            )
            .children(
                self.share_alike_error
                    .map(|error| kit::notice(Tone::Danger, tr(bardo, error), cx)),
            )
            .child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(
                        kit::checkbox(
                            "settings-share-alike",
                            tr(bardo, Text::SettingsShareAlike),
                            allowed,
                        )
                        .on_click(cx.listener(
                            |this, checked: &bool, _, cx| {
                                let on = *checked;
                                let saved = this
                                    .bardo
                                    .update(cx, |bardo, _| bardo.set_allow_share_alike(on));
                                this.share_alike_error =
                                    saved.err().map(|_| Text::SettingsShareAlikeNotSaved);
                                cx.notify();
                            },
                        )),
                    )
                    .child(guide::info(
                        bardo,
                        "settings-share-alike-info",
                        tr(bardo, Text::SettingsShareAlikeHint),
                        guide::refs::DOSSIER_SHARE_ALIKE,
                    )),
            )
            .child(
                div()
                    .text_caption()
                    .text_color(tokens.text2)
                    .child(tr(bardo, Text::SettingsShareAlikeHint)),
            )
            .child(v_flex().children(families.into_iter().map(line)))
            .child(
                div()
                    .text_caption()
                    .text_color(tokens.text2)
                    .child(tr(bardo, Text::SettingsLicencesRefused)),
            )
            .into_any_element()
    }

    fn render_metrics(&self, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        v_flex()
            .gap_3()
            .children(
                self.metrics_error
                    .map(|error| kit::notice(Tone::Danger, tr(bardo, error), cx)),
            )
            .child(kit::anchor_in(
                TourAnchor::Control(Control::MetricsSync),
                kit::field(
                    tr(bardo, Text::MetricsSettingLabel),
                    Some(guide::info(
                        bardo,
                        "metrics-sync-info",
                        tr(bardo, Text::MetricsSettingHint),
                        guide::refs::METRICS_ON_START,
                    )),
                    div()
                        .w(kit::scaled(280.))
                        .child(kit::select(&self.metrics_sync))
                        .into_any_element(),
                    Some(
                        div()
                            .text_caption()
                            .text_color(look(cx).tokens.text2)
                            .child(tr(bardo, Text::MetricsSyncHint))
                            .into_any_element(),
                    ),
                ),
                Some(&self.scroll),
            ))
            .into_any_element()
    }

    /// An interface style as a sketch of where things go, its name and one
    /// line.
    fn style_card(&self, style: UiStyle, chosen: bool, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let t = look(cx).tokens;
        let block = |color: Hsla| div().rounded(t.radius).bg(color);
        let sketch = match style {
            UiStyle::Bancada => h_flex()
                .size_full()
                .gap(kit::scaled(6.))
                .child(
                    v_flex()
                        .w(kit::scaled(34.))
                        .h_full()
                        .gap_1()
                        .p_1()
                        .bg(t.surface)
                        .child(block(t.accent).w_full().h(kit::scaled(5.)))
                        .child(block(t.border_strong).w_full().h(kit::scaled(5.)))
                        .child(block(t.border_strong).w_full().h(kit::scaled(5.))),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .h_full()
                        .gap_1()
                        .py_1()
                        .child(
                            block(t.border_strong)
                                .w(kit::scaled(60.))
                                .h(kit::scaled(6.)),
                        )
                        .child(div().grid().grid_cols(3).gap_1().children((0..6).map(|ix| {
                            block(if ix == 2 { t.accent } else { t.sunken })
                                .h(kit::scaled(18.))
                                .border(t.border_width)
                                .border_color(t.border)
                        }))),
                )
                .child(block(t.surface).w(kit::scaled(40.)).h_full())
                .into_any_element(),
        };
        v_flex()
            .id(("interface-style-card", style as usize))
            .w(kit::scaled(260.))
            .overflow_hidden()
            .rounded(t.radius_lg)
            .border(t.border_width)
            .border_color(if chosen { t.accent } else { t.frame })
            .when(chosen, |card| card.border_2())
            .bg(t.surface)
            .cursor_pointer()
            .hover(|card| card.border_color(t.accent_edge))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.set_style(style, cx)))
            .child(div().h(kit::scaled(84.)).p_2().bg(t.app).child(sketch))
            .child(
                v_flex()
                    .px(kit::scaled(10.))
                    .py_2()
                    .gap(kit::scaled(2.))
                    .border_t_1()
                    .border_color(t.border)
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(radio(chosen, cx))
                            .child(
                                div()
                                    .text_body()
                                    .font_semibold()
                                    .child(tr(bardo, Text::UiStyleName(style))),
                            ),
                    )
                    .child(
                        div()
                            .text_caption()
                            .text_color(t.text2)
                            .child(tr(bardo, Text::UiStyleDescription(style))),
                    ),
            )
            .into_any_element()
    }

    /// A theme in its own colors: a small preview, its name and kind, and
    /// the contrast level its text meets.
    fn theme_card(&self, theme: UiTheme, chosen: bool, cx: &mut Context<Self>) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let t = look(cx).tokens;
        let p = bardo_app::palette(theme);
        let c = |value: bardo_app::Rgb| -> Hsla { rgb(value.0).into() };
        // The corners the theme draws with under the style on screen: its
        // own for a terminal or high contrast theme, the style's otherwise.
        let now = look(cx);
        let radius = px(bardo_app::resolve(now.style, theme, now.accent, now.density).radius);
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
        v_flex()
            .id(("theme-card", theme as usize))
            .w(kit::scaled(186.))
            .overflow_hidden()
            .rounded(t.radius_lg)
            .border(t.border_width)
            .border_color(if chosen { t.accent } else { t.frame })
            .when(chosen, |card| card.border_2())
            .bg(t.surface)
            .cursor_pointer()
            .hover(|card| card.border_color(t.accent_edge))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.set_theme(UiThemePreference::Fixed(theme), window, cx)
            }))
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
                            .child(tr(bardo, Text::UiThemeName(theme))),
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
            )
            .into_any_element()
    }
}

/// The light and dark themes "follow Windows" uses: the saved pair, or
/// the default pair with the fixed theme in its own slot.
fn follow_pair(preference: UiThemePreference) -> (UiTheme, UiTheme) {
    let (light, dark) = match UiThemePreference::default() {
        UiThemePreference::FollowSystem { light, dark } => (light, dark),
        UiThemePreference::Fixed(theme) => (theme, theme),
    };
    match preference {
        UiThemePreference::FollowSystem { light, dark } => (light, dark),
        UiThemePreference::Fixed(theme) => match theme.mode() {
            ThemeMode::Light => (theme, dark),
            ThemeMode::Dark => (light, theme),
        },
    }
}

fn radio(on: bool, cx: &App) -> impl IntoElement {
    let t = look(cx).tokens;
    div()
        .flex_none()
        .size(kit::scaled(16.))
        .rounded_full()
        .bg(t.raised)
        .border_color(if on { t.accent } else { t.border_strong })
        .map(|dot| {
            if on {
                dot.border(kit::fixed(5.))
            } else {
                dot.border_1()
            }
        })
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
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = match (self.tab, self.setup) {
            (tab, Some(target)) if target.tab() == tab => self.render_setup(target, cx),
            (tab, _) => self.render_tab(tab, cx),
        };
        let bardo = self.bardo.read(cx);
        // Eleven tabs on one row: the ones with no room wait in its
        // menu, the one on screen never among them (#399).
        let labels = SettingsTab::ALL
            .iter()
            .map(|tab| tr(bardo, tab.label()))
            .collect();
        let this = cx.entity().downgrade();
        let mut header = Header::place(bardo, Destination::Settings, cx);
        header.tabs = Some(PlaceTabs {
            items: labels,
            selected: SettingsTab::ALL
                .iter()
                .position(|tab| *tab == self.tab)
                .unwrap_or(0),
            on_pick: Rc::new(move |index, _, cx| {
                if let Some(tab) = SettingsTab::ALL.get(index) {
                    let _ = this.update(cx, |this, cx| this.show_tab(*tab, cx));
                }
            }),
            anchor: Some(TourAnchor::Toolbar),
        });
        let mut parts = ScreenParts::new(header);
        parts.content = vec![body];
        parts.scroll = Some(self.scroll.clone());
        layout::screen(parts, cx)
    }
}
