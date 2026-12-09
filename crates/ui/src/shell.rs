use std::rc::Rc;

use bardo_app::bardo_domain::{BudgetLevel, LibraryItem, ProjectId, TourId, VideoProjectId};
use bardo_app::{
    AnswerStep, Bardo, CatalogPlace, Destination, GuidePlace, GuideRef, PointerMove, PointerTarget,
    ScreenTour, SettingsTab, SetupTarget, SpendSummary, Stage, Text, TourMove, TourPlace,
};
use bardo_app::{LibraryTab, NavEntry};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{IconName, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Entity, FocusHandle, ScrollHandle, SharedString, Subscription,
    Task, Window, div, px,
};

use crate::accounts::AccountsScreen;
use crate::ad_angles::OpenProject;
use crate::appearance::{self, look};
use crate::channels::ChannelsScreen;
use crate::costs::CostsScreen;
use crate::editor::{EditorEvent, EditorScreen};
use crate::guide::{Guide, GuideEvent, GuideHooks};
use crate::guide_screen::{AskBardo, GuideScreen, GuideScreenEvent, OpenGuide, TourThisScreen};
use crate::jobs::JobsPanel;
use crate::kit::Tone;
use crate::layout;
use crate::library::{LibraryScope, ShowGlobal};
use crate::missed::{MissedChanged, MissedPosts};
use crate::network_accounts::OpenNetworkSettings;
use crate::overview::{OpenIdeas, OpenLooseVideos, OpenVideo, OverviewScreen};
use crate::parts::{BudgetMeter, Navigation, ShownPlace};
use crate::performance::{OpenRetention, PerformanceScreen};
use crate::personas::PersonasScreen;
use crate::products::ProductsScreen;
use crate::project_switcher::{ProjectSwitched, ProjectSwitcher};
use crate::projects::{OpenEditor, ProjectsScreen};
use crate::research::ResearchScreen;
use crate::settings::SettingsScreen;
use crate::styles::StylesScreen;
use crate::templates::TemplatesScreen;
use crate::themes::ThemesScreen;
use crate::title_bar::{self, TitleBar};
use crate::world::{WorldScope, WorldScreen};

/// A UI string in the active language.
pub(crate) fn tr(bardo: &Bardo, text: Text) -> SharedString {
    SharedString::from(bardo.text(text).into_owned())
}

/// The main window: the navigation, the current screen, and the jobs panel
/// beside it when open; where each goes is the layout's
/// ([`crate::layout`]). `Bardo` lives in an entity so screens re-render
/// when it changes (e.g. the language, set in Settings).
pub struct Shell {
    bardo: Entity<Bardo>,
    screen: Destination,
    /// The tab the global library shows.
    library_tab: LibraryTab,
    /// The place last shown under Ideas and under Channels and accounts:
    /// their entries open it again.
    ideas_tab: Destination,
    channels_tab: Destination,
    overview: Entity<OverviewScreen>,
    channels: Entity<ChannelsScreen>,
    accounts: Entity<AccountsScreen>,
    personas: Entity<PersonasScreen>,
    products: Entity<ProductsScreen>,
    /// The global library's Narrators, Products and Templates tabs.
    global_personas: Entity<PersonasScreen>,
    global_products: Entity<ProductsScreen>,
    global_templates: Entity<TemplatesScreen>,
    /// The open project's world, on World.
    world: Entity<WorldScreen>,
    /// The global library's world, on its World tab.
    global_world: Entity<WorldScreen>,
    /// The open project's styles, on Styles.
    styles: Entity<StylesScreen>,
    /// The global library's styles, on its Styles tab.
    global_styles: Entity<StylesScreen>,
    research: Entity<ResearchScreen>,
    themes: Entity<ThemesScreen>,
    performance: Entity<PerformanceScreen>,
    projects: Entity<ProjectsScreen>,
    templates: Entity<TemplatesScreen>,
    costs: Entity<CostsScreen>,
    settings: Entity<SettingsScreen>,
    /// The title bar's project switcher.
    switcher: Entity<ProjectSwitcher>,
    /// The project open when the screens last loaded: a first channel or
    /// a settings file can open one without the switcher.
    open_project: Option<ProjectId>,
    /// Kept alive while closed, so the navigation's count stays current.
    jobs: Entity<JobsPanel>,
    jobs_open: bool,
    /// Scheduled posts that missed their time, over the window until the
    /// user decides on each or puts them off.
    missed: Entity<MissedPosts>,
    /// The newer release's notes, over the screens when the banner's "See
    /// what's new" opens them (#359).
    update_notes: Entity<crate::updates::UpdateNotes>,
    /// The first-run offer, the help menu and the guided tour, over the
    /// screens.
    guide: Entity<Guide>,
    /// The user guide, a screen of its own.
    guide_screen: Entity<GuideScreen>,
    /// The navigation's scroll, kept across frames so the tour can bring
    /// a place into view.
    nav_scroll: ScrollHandle,
    /// This month's spend for the navigation, and the job revision it was
    /// read at.
    spend: Option<SpendSummary>,
    spend_revision: u64,
    /// The editor, open over the whole window in place of the screens.
    editor: Option<(Entity<EditorScreen>, Subscription)>,
    /// The Guide screen shows over the open editor (F1, a tour card's
    /// "Learn more"); closing it goes back to the editor as it was.
    guide_over_editor: bool,
    /// Keeps the window's keys reaching the shell (F1) when nothing inside
    /// it has the keyboard.
    focus: FocusHandle,
    /// Checks for a newer release at start and every day.
    _update_checks: Task<()>,
    _privacy_upkeep: Task<()>,
    _subscriptions: Vec<Subscription>,
}

impl Shell {
    pub fn new(bardo: Bardo, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let bardo = cx.new(|_| bardo);
        let overview = cx.new(|cx| OverviewScreen::new(bardo.clone(), cx));
        let channels = cx.new(|cx| ChannelsScreen::new(bardo.clone(), window, cx));
        let accounts = cx.new(|cx| AccountsScreen::new(bardo.clone(), window, cx));
        let personas =
            cx.new(|cx| PersonasScreen::new(bardo.clone(), LibraryScope::Project, window, cx));
        let products =
            cx.new(|cx| ProductsScreen::new(bardo.clone(), LibraryScope::Project, window, cx));
        let global_personas =
            cx.new(|cx| PersonasScreen::new(bardo.clone(), LibraryScope::Global, window, cx));
        let global_products =
            cx.new(|cx| ProductsScreen::new(bardo.clone(), LibraryScope::Global, window, cx));
        let world = cx.new(|cx| WorldScreen::new(bardo.clone(), WorldScope::Project, window, cx));
        let global_world =
            cx.new(|cx| WorldScreen::new(bardo.clone(), WorldScope::Global, window, cx));
        let styles =
            cx.new(|cx| StylesScreen::new(bardo.clone(), LibraryScope::Project, window, cx));
        let global_styles =
            cx.new(|cx| StylesScreen::new(bardo.clone(), LibraryScope::Global, window, cx));
        let research = cx.new(|cx| ResearchScreen::new(bardo.clone(), window, cx));
        let themes = cx.new(|cx| ThemesScreen::new(bardo.clone(), window, cx));
        let performance = cx.new(|cx| PerformanceScreen::new(bardo.clone(), window, cx));
        let projects = cx.new(|cx| ProjectsScreen::new(bardo.clone(), window, cx));
        let templates =
            cx.new(|cx| TemplatesScreen::new(bardo.clone(), LibraryScope::Project, window, cx));
        let global_templates =
            cx.new(|cx| TemplatesScreen::new(bardo.clone(), LibraryScope::Global, window, cx));
        let costs = cx.new(|cx| CostsScreen::new(bardo.clone(), window, cx));
        let settings = cx.new(|cx| SettingsScreen::new(bardo.clone(), window, cx));
        let switcher = cx.new(|cx| ProjectSwitcher::new(bardo.clone(), window, cx));
        let jobs = cx.new(|cx| JobsPanel::new(bardo.clone(), window, cx));
        let missed = cx.new(|cx| MissedPosts::new(bardo.clone(), window, cx));
        let update_notes = cx.new(|cx| crate::updates::UpdateNotes::new(bardo.clone(), cx));
        let guide = cx.new(|cx| Guide::new(bardo.clone(), missed.clone(), cx));
        let guide_screen = cx.new(|cx| GuideScreen::new(bardo.clone(), window, cx));
        // The startup theme guessed the system's appearance before any
        // window existed; this window knows it.
        appearance::follow(
            bardo.read(cx).ui_theme(),
            appearance::system_mode(window),
            cx,
        );
        let subscriptions = vec![
            // Overview's Continue and Open: the video at its next step.
            cx.subscribe_in(
                &overview,
                window,
                |this, _, event: &OpenVideo, window, cx| {
                    this.open_video(event.video, event.stage, window, cx);
                },
            ),
            cx.subscribe_in(&overview, window, |this, _, _: &OpenIdeas, window, cx| {
                this.pick(Destination::Themes, window, cx);
            }),
            cx.subscribe_in(
                &overview,
                window,
                |this, _, _: &OpenLooseVideos, window, cx| {
                    this.pick(Destination::Videos, window, cx);
                },
            ),
            // Another project opened: every screen shows it now.
            cx.subscribe_in(
                &switcher,
                window,
                |this, _, _: &ProjectSwitched, window, cx| {
                    this.project_switched(window, cx);
                },
            ),
            // A job that moved may have spent something.
            cx.observe(&jobs, |this, _, cx| {
                if this.bardo.read(cx).jobs_revision() != this.spend_revision {
                    this.refresh_spend(cx);
                    // Overview on screen follows a job that started or
                    // ended: its video's next step and the month's spend.
                    if this.screen == Destination::Overview {
                        this.overview.update(cx, |overview, cx| overview.reload(cx));
                    }
                }
                // A job that moved may have missed its post's time.
                this.missed.update(cx, |missed, cx| missed.jobs_moved(cx));
                cx.notify();
            }),
            // The Publish stage shows what the list decided.
            cx.subscribe_in(&missed, window, |this, _, _: &MissedChanged, window, cx| {
                this.projects
                    .update(cx, |projects, cx| projects.reload(window, cx));
                cx.notify();
            }),
            cx.observe(&missed, |this, missed, cx| {
                // The list comes first: a pointer on screen goes, rather
                // than wait unseen behind it and come back.
                if missed.read(cx).is_open() {
                    this.bardo.update(cx, |bardo, _| bardo.close_pointer());
                }
                cx.notify()
            }),
            cx.subscribe_in(&guide, window, |this, _, event: &GuideEvent, window, cx| {
                this.guide_event(*event, window, cx);
            }),
            // The Guide place shows whether its menu is open.
            cx.observe(&guide, |_, _, cx| cx.notify()),
            cx.subscribe_in(
                &guide_screen,
                window,
                |this, _, event: &GuideScreenEvent, window, cx| match *event {
                    GuideScreenEvent::Tour(tour) => {
                        this.guide_event(GuideEvent::Start(tour), window, cx);
                    }
                    GuideScreenEvent::Go(place) => this.go(place, window, cx),
                    GuideScreenEvent::Show(target) => {
                        this.show_pointer(target, false, window, cx);
                    }
                    GuideScreenEvent::ShowStep(from) => this.show_answer_step(from, window, cx),
                },
            ),
            // Budgets change on the costs screen.
            cx.observe(&costs, |this, _, cx| {
                this.refresh_spend(cx);
                cx.notify();
            }),
            // The title follows the interface language, and the update
            // bar what the last check found.
            cx.observe_in(&bardo, window, |_, bardo, window, cx| {
                window.set_window_title(&bardo.read(cx).text(Text::AppName));
                cx.notify();
            }),
            // "Follow Windows" switches with the system's light/dark setting.
            cx.observe_window_appearance(window, |this, window, cx| {
                let preference = this.bardo.read(cx).ui_theme();
                appearance::follow(preference, appearance::system_mode(window), cx);
            }),
            cx.subscribe_in(
                &accounts,
                window,
                |this, _, _: &OpenNetworkSettings, window, cx| {
                    this.settings
                        .update(cx, |settings, cx| settings.show_networks(cx));
                    this.pick(Destination::Settings, window, cx);
                },
            ),
            cx.subscribe_in(
                &projects,
                window,
                |this, _, event: &OpenEditor, window, cx| {
                    this.open_editor(event.0, window, cx);
                },
            ),
            cx.subscribe_in(
                &projects,
                window,
                |this, _, event: &OpenRetention, window, cx| {
                    this.open_retention(event, window, cx);
                },
            ),
            cx.subscribe_in(
                &performance,
                window,
                |this, _, event: &OpenRetention, window, cx| {
                    this.open_retention(event, window, cx);
                },
            ),
            // An ad angle's project, asked for on Products.
            cx.subscribe_in(
                &products,
                window,
                |this, _, event: &OpenProject, window, cx| {
                    this.show_ad_video(event.0, window, cx);
                },
            ),
            cx.subscribe_in(
                &global_products,
                window,
                |this, _, event: &OpenProject, window, cx| {
                    this.show_ad_video(event.0, window, cx);
                },
            ),
            // Created in the global library from a project entry with no
            // project open (#411): shown on the Global library's tab.
            cx.subscribe_in(
                &products,
                window,
                |this, _, event: &ShowGlobal, window, cx| {
                    this.show_in_library(event.0, window, cx);
                },
            ),
            cx.subscribe_in(
                &personas,
                window,
                |this, _, event: &ShowGlobal, window, cx| {
                    this.show_in_library(event.0, window, cx);
                },
            ),
            cx.subscribe_in(
                &styles,
                window,
                |this, _, event: &ShowGlobal, window, cx| {
                    this.show_in_library(event.0, window, cx);
                },
            ),
        ];
        // A screen's "Tour this screen" and its ⓘ's "More in the guide".
        let tour_shell = cx.entity().downgrade();
        let section_shell = cx.entity().downgrade();
        let setup_shell = cx.entity().downgrade();
        let go_shell = cx.entity().downgrade();
        cx.set_global(GuideHooks {
            tour: Rc::new(move |tour, window, cx| {
                let _ =
                    tour_shell.update(cx, |shell, cx| shell.start_screen_tour(tour, window, cx));
            }),
            section: Rc::new(move |section, window, cx| {
                let _ =
                    section_shell.update(cx, |shell, cx| shell.open_section(section, window, cx));
            }),
            setup: Rc::new(move |target, window, cx| {
                let _ = setup_shell.update(cx, |shell, cx| shell.open_setup(target, window, cx));
            }),
            go: Rc::new(move |place, window, cx| {
                let _ = go_shell.update(cx, |shell, cx| shell.go(place, window, cx));
            }),
        });
        let update_checks = crate::updates::check_daily(bardo.downgrade(), cx);
        let privacy_upkeep = crate::privacy::upkeep_daily(bardo.downgrade(), cx);
        let open_project = open_project_of(&bardo, cx);
        let mut shell = Self {
            bardo,
            screen: Destination::START,
            library_tab: LibraryTab::Narrators,
            ideas_tab: Destination::Research,
            channels_tab: Destination::Channels,
            overview,
            channels,
            accounts,
            personas,
            products,
            global_personas,
            global_products,
            global_templates,
            world,
            global_world,
            styles,
            global_styles,
            research,
            themes,
            performance,
            projects,
            templates,
            costs,
            settings,
            switcher,
            open_project,
            jobs,
            jobs_open: false,
            missed,
            update_notes,
            guide,
            guide_screen,
            nav_scroll: ScrollHandle::new(),
            spend: None,
            spend_revision: 0,
            editor: None,
            guide_over_editor: false,
            focus: cx.focus_handle(),
            _update_checks: update_checks,
            _privacy_upkeep: privacy_upkeep,
            _subscriptions: subscriptions,
        };
        shell.refresh_spend(cx);
        // Bardo opens on what a restore needs from the user next.
        if shell.bardo.read(cx).backup_view().last_restore.is_some() {
            shell.go(GuidePlace::Settings(SettingsTab::Backup), window, cx);
        }
        shell
    }

    /// Re-reads every screen that shows the open project, and starts Jobs
    /// and Costs on it.
    fn project_switched(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_project = open_project_of(&self.bardo, cx);
        self.overview.update(cx, |overview, cx| overview.reload(cx));
        self.channels
            .update(cx, |channels, cx| channels.reload(window, cx));
        self.accounts
            .update(cx, |accounts, cx| accounts.reload(window, cx));
        self.research
            .update(cx, |research, cx| research.reload_channels(window, cx));
        self.themes
            .update(cx, |themes, cx| themes.reload_channels(window, cx));
        self.performance
            .update(cx, |performance, cx| performance.reload(window, cx));
        self.projects
            .update(cx, |projects, cx| projects.reload(window, cx));
        self.products
            .update(cx, |products, cx| products.reload(window, cx));
        self.personas
            .update(cx, |personas, cx| personas.reload(window, cx));
        self.templates
            .update(cx, |templates, cx| templates.reload(window, cx));
        // The video the Guide was opened over belongs to the other project.
        self.guide_screen
            .update(cx, |guide, cx| guide.forget_video(cx));
        // Their Bring into the project goes to the open project.
        self.global_personas
            .update(cx, |personas, cx| personas.reload(window, cx));
        self.global_products
            .update(cx, |products, cx| products.reload(window, cx));
        self.world.update(cx, |world, cx| world.reload(window, cx));
        // The global world's looks are the open project's channels'.
        self.global_world
            .update(cx, |world, cx| world.reload(window, cx));
        self.styles
            .update(cx, |styles, cx| styles.reload(window, cx));
        self.costs
            .update(cx, |costs, cx| costs.project_switched(window, cx));
        self.jobs
            .update(cx, |jobs, cx| jobs.project_switched(window, cx));
        self.refresh_spend(cx);
        cx.notify();
    }

    fn refresh_spend(&mut self, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        self.spend_revision = bardo.jobs_revision();
        self.spend = bardo
            .costs(bardo.current_month())
            .ok()
            .map(|view| view.summary());
    }

    /// Goes to `place`; Jobs opens or closes its panel beside the screen,
    /// Guide its menu.
    fn pick(&mut self, place: Destination, window: &mut Window, cx: &mut Context<Self>) {
        if open_project_of(&self.bardo, cx) != self.open_project {
            self.project_switched(window, cx);
        } else if matches!(place, Destination::Jobs | Destination::Costs) {
            // Projects made elsewhere (a settings file) join the filters.
            self.jobs
                .update(cx, |jobs, cx| jobs.projects_changed(window, cx));
            self.costs
                .update(cx, |costs, cx| costs.projects_changed(window, cx));
        }
        if place == Destination::Jobs {
            self.jobs_open = !self.jobs_open;
            cx.notify();
            return;
        }
        if place == Destination::Guide {
            let screen_tour = self.screen_tour(cx);
            let stage_tour = self.stage_tour(cx);
            self.guide.update(cx, |guide, cx| {
                guide.toggle_menu(screen_tour, stage_tour, cx)
            });
            return;
        }
        // A video's settings popup stays with its screen (#366).
        if place != self.screen {
            self.bardo
                .update(cx, |bardo, _| bardo.close_video_settings());
        }
        // What a screen lists may have changed on another one: channels,
        // personas, niches, projects started from themes.
        if place != self.screen {
            match place {
                Destination::Overview => {
                    self.overview.update(cx, |overview, cx| overview.reload(cx))
                }
                Destination::Library => self.reload_library(window, cx),
                Destination::Channels => self
                    .channels
                    .update(cx, |channels, cx| channels.reload(window, cx)),
                Destination::Accounts => self
                    .accounts
                    .update(cx, |accounts, cx| accounts.reload(window, cx)),
                Destination::Narrators => self
                    .personas
                    .update(cx, |personas, cx| personas.reload(window, cx)),
                Destination::Products => self
                    .products
                    .update(cx, |products, cx| products.reload(window, cx)),
                Destination::World => self.world.update(cx, |world, cx| world.reload(window, cx)),
                Destination::Styles => self
                    .styles
                    .update(cx, |styles, cx| styles.reload(window, cx)),
                Destination::Research => self
                    .research
                    .update(cx, |research, cx| research.reload_channels(window, cx)),
                Destination::Themes => self
                    .themes
                    .update(cx, |themes, cx| themes.reload_channels(window, cx)),
                Destination::Performance => self
                    .performance
                    .update(cx, |performance, cx| performance.reload(window, cx)),
                Destination::Videos => self
                    .projects
                    .update(cx, |projects, cx| projects.reload(window, cx)),
                Destination::Templates => self
                    .templates
                    .update(cx, |templates, cx| templates.reload(window, cx)),
                Destination::Costs => self.costs.update(cx, |costs, cx| costs.reload(cx)),
                Destination::Settings | Destination::Jobs | Destination::Guide => {}
            }
        }
        match place.entry() {
            Some(NavEntry::Ideas) => self.ideas_tab = place,
            Some(NavEntry::ChannelsAndAccounts) => self.channels_tab = place,
            _ => {}
        }
        self.screen = place;
        self.refresh_spend(cx);
        cx.notify();
    }

    /// An ad angle's video, on Videos.
    fn show_ad_video(
        &mut self,
        video: VideoProjectId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.pick(Destination::Videos, window, cx);
        self.projects
            .update(cx, |projects, cx| projects.show_project(video, window, cx));
    }

    /// A narrator or product on the Global library's tab.
    fn show_in_library(&mut self, item: LibraryItem, window: &mut Window, cx: &mut Context<Self>) {
        let tab = match item {
            LibraryItem::Narrator(_) => LibraryTab::Narrators,
            LibraryItem::Product(_) => LibraryTab::Products,
            LibraryItem::Style(_) => LibraryTab::Styles,
            _ => return,
        };
        self.library_tab = tab;
        self.pick(Destination::Library, window, cx);
        match item {
            LibraryItem::Narrator(id) => self
                .global_personas
                .update(cx, |personas, cx| personas.show(id, window, cx)),
            LibraryItem::Product(id) => self
                .global_products
                .update(cx, |products, cx| products.show(id, window, cx)),
            LibraryItem::Style(id) => self
                .global_styles
                .update(cx, |styles, cx| styles.show(id, window, cx)),
            _ => {}
        }
    }

    /// Re-reads the screen the global library's tab shows.
    fn reload_library(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.library_tab {
            LibraryTab::World => self
                .global_world
                .update(cx, |world, cx| world.reload(window, cx)),
            LibraryTab::Styles => self
                .global_styles
                .update(cx, |styles, cx| styles.reload(window, cx)),
            LibraryTab::Narrators => self
                .global_personas
                .update(cx, |personas, cx| personas.reload(window, cx)),
            LibraryTab::Products => self
                .global_products
                .update(cx, |products, cx| products.reload(window, cx)),
            LibraryTab::Templates => self
                .global_templates
                .update(cx, |templates, cx| templates.reload(window, cx)),
        }
    }

    /// Overview's Continue or Open: the video on Videos, at the stage of
    /// its next step; building the cut opens the editor.
    fn open_video(
        &mut self,
        video: VideoProjectId,
        stage: Option<Stage>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.pick(Destination::Videos, window, cx);
        self.projects
            .update(cx, |projects, cx| projects.show_project(video, window, cx));
        match stage {
            Some(Stage::Edit) => self.open_editor(video, window, cx),
            Some(stage) => self
                .projects
                .update(cx, |projects, cx| projects.show_stage(stage, window, cx)),
            None => {}
        }
    }

    /// Runs what the user asked of the Guide, and opens the place the
    /// tour's step is on.
    fn guide_event(&mut self, event: GuideEvent, window: &mut Window, cx: &mut Context<Self>) {
        // The missed posts are not drawn over the editor, so they hold
        // nothing back there.
        let missed_open = self.editor.is_none() && self.missed.read(cx).is_open();
        let from = self.screen;
        // In the editor, Resume tour is out of reach: its tours go back to
        // the step they closed on.
        let in_editor = self.editor.is_some();
        let moved = self.bardo.update(cx, |bardo, _| match event {
            GuideEvent::Start(tour @ (TourId::Editor | TourId::EditorMore)) if in_editor => {
                bardo.continue_tour(tour, from, missed_open).ok()
            }
            GuideEvent::Start(tour) => bardo.start_tour(tour, from, missed_open).ok(),
            GuideEvent::Resume => bardo.resume_tour(from, missed_open).ok(),
            GuideEvent::Next => Some(bardo.tour_next()),
            GuideEvent::Back => Some(bardo.tour_back()),
            GuideEvent::Skip => Some(bardo.tour_skip()),
            GuideEvent::Close => Some(bardo.tour_close()),
            // A frame drawn twice asks twice; only the step it saw goes.
            GuideEvent::StepOver(number) => bardo
                .tour_step(missed_open)
                .filter(|step| step.number == number)
                .map(|_| bardo.tour_step_over()),
            GuideEvent::Decline { never } => {
                bardo.decline_tour_offer(never);
                None
            }
            GuideEvent::Reset | GuideEvent::OpenGuide | GuideEvent::AskBardo => None,
            GuideEvent::PointerDone | GuideEvent::PointerBack(_) => {
                bardo.close_pointer();
                None
            }
            // Shown below, once the tour's moves are done.
            GuideEvent::PointerFollow(_) => None,
            // The tour closes as Esc closes it, so Resume tour goes back.
            GuideEvent::LearnMore(_) => Some(bardo.tour_close()),
        });
        if event == GuideEvent::Reset {
            let reset = self.bardo.update(cx, |bardo, _| bardo.reset_tours());
            if let Err(error) = reset {
                tracing::warn!(%error, "could not reset the tours");
                // The menu stays open and says so.
                self.guide.update(cx, |guide, cx| guide.reset_failed(cx));
                cx.notify();
                return;
            }
        }
        match moved {
            Some(TourMove::Show(Some(place))) => self.show_tour_place(place, window, cx),
            // A tour of no one place (the welcome) shows over the screens.
            Some(TourMove::Show(None)) if self.editor.is_some() => self.close_editor(window, cx),
            Some(TourMove::Left(origin)) if origin != self.screen => {
                self.show(origin, window, cx);
            }
            _ => {}
        }
        self.guide.update(cx, |guide, cx| guide.moved(cx));
        match event {
            GuideEvent::OpenGuide | GuideEvent::AskBardo => self.open_guide(window, cx),
            GuideEvent::PointerFollow(target) => self.show_pointer(target, true, window, cx),
            GuideEvent::PointerBack(from) => self.back_to_answer(from, window, cx),
            GuideEvent::LearnMore(guide) => {
                // From the missed posts' own tour: the list is put off, as
                // "Decide later" does, so the guide shows.
                if missed_open {
                    self.missed.update(cx, |missed, cx| missed.decide_later(cx));
                }
                self.show_section(guide, cx);
            }
            _ => {}
        }
        cx.notify();
    }

    /// Opens the place a tour's step is on. The editor's steps show over
    /// the editor, which holds still under them (opening it on the open
    /// project when it is closed); any other place sits under the editor,
    /// which closes first.
    fn show_tour_place(&mut self, place: TourPlace, window: &mut Window, cx: &mut Context<Self>) {
        if place == TourPlace::Stage(Stage::Edit) {
            self.guide_over_editor = false;
            match &self.editor {
                Some((editor, _)) => editor.update(cx, |editor, cx| {
                    editor.hold_for_tour(cx);
                    // From the guide over it, the keyboard was in the
                    // guide's search box: the card gives it back here.
                    editor.focus(window, cx);
                }),
                None => {
                    self.pick(Destination::Videos, window, cx);
                    self.projects.update(cx, |projects, cx| {
                        projects.show_stage(Stage::Edit, window, cx)
                    });
                }
            }
            return;
        }
        self.close_editor(window, cx);
        match place {
            TourPlace::Screen(place) => self.reveal(place, window, cx),
            TourPlace::Stage(stage) => {
                self.pick(Destination::Videos, window, cx);
                self.projects
                    .update(cx, |projects, cx| projects.show_stage(stage, window, cx));
            }
            TourPlace::Settings(tab) => {
                self.settings
                    .update(cx, |settings, cx| settings.show_tab(tab, cx));
                self.pick(Destination::Settings, window, cx);
            }
            // The list's tour runs over the list: posts put off come back
            // for it. With none missed, its cards show in the middle.
            TourPlace::Missed => self.missed.update(cx, |missed, cx| missed.reopen(cx)),
        }
    }

    /// Brings `place` on screen for a tour's step: like a pick in the
    /// navigation, except that the Jobs panel opens rather than toggles,
    /// beside the screen the user is on.
    fn reveal(&mut self, place: Destination, window: &mut Window, cx: &mut Context<Self>) {
        if place == Destination::Jobs {
            self.jobs_open = true;
            cx.notify();
        } else {
            self.pick(place, window, cx);
        }
    }

    /// Shows `place`; unlike a pick in the navigation, the Guide shows its
    /// screen rather than its menu.
    fn show(&mut self, place: Destination, window: &mut Window, cx: &mut Context<Self>) {
        if place == Destination::Guide {
            self.remember_guide_origin(cx);
            self.screen = Destination::Guide;
            cx.notify();
        } else {
            self.pick(place, window, cx);
        }
    }

    /// Where the user is, as the guide names places: the open project's
    /// stage, the Settings tab, the global library's tab, or the screen.
    fn place(&self, cx: &App) -> Option<GuidePlace> {
        match self.screen {
            Destination::Guide => None,
            Destination::Library => Some(GuidePlace::Library(self.library_tab)),
            Destination::Videos => Some(
                self.projects
                    .read(cx)
                    .current_stage()
                    .map_or(GuidePlace::Screen(Destination::Videos), GuidePlace::Stage),
            ),
            Destination::Settings => Some(GuidePlace::Settings(self.settings.read(cx).tab())),
            place => Some(GuidePlace::Screen(place)),
        }
    }

    /// F1 or the menu's "User guide": the Guide screen at the page for
    /// where the user is (staying on the open page when already there),
    /// with the keyboard in its search box.
    /// The newer release's notes close as Bardo goes somewhere else, and
    /// so does a video's settings popup (#366).
    fn close_update_notes(&mut self, cx: &mut Context<Self>) {
        self.bardo.update(cx, |bardo, cx| {
            bardo.close_update_notes();
            bardo.close_video_settings();
            cx.notify();
        });
    }

    /// The Guide remembers the place it is opened from while it is open:
    /// the editor's stage over the editor, else the screen, stage, Settings
    /// tab or global library tab. Called before the Guide comes on screen;
    /// once it is there, the place stays.
    fn remember_guide_origin(&mut self, cx: &mut Context<Self>) {
        let place = if self.editor.is_some() {
            if self.guide_over_editor {
                return;
            }
            Some(GuidePlace::Stage(Stage::Edit))
        } else if self.screen == Destination::Guide {
            return;
        } else {
            self.place(cx)
        };
        // A question asked there says which video is open.
        let video = self.projects.read(cx).open_video();
        self.guide_screen
            .update(cx, |screen, cx| screen.set_asked_from(place, video, cx));
    }

    fn open_guide(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // F1 leaves the place a pointer named.
        self.bardo.update(cx, |bardo, _| bardo.close_pointer());
        self.close_update_notes(cx);
        self.remember_guide_origin(cx);
        if self.editor.is_some() {
            if self.guide_over_editor {
                self.guide_screen
                    .update(cx, |screen, cx| screen.focus_search(window, cx));
            } else {
                self.cover_editor(cx);
                let place = Some(GuidePlace::Stage(Stage::Edit));
                self.guide_screen
                    .update(cx, |screen, cx| screen.open_at(place, window, cx));
            }
            cx.notify();
            return;
        }
        if self.screen == Destination::Guide {
            self.guide_screen
                .update(cx, |screen, cx| screen.focus_search(window, cx));
            return;
        }
        let place = self.place(cx);
        self.guide_screen
            .update(cx, |screen, cx| screen.open_at(place, window, cx));
        self.screen = Destination::Guide;
        cx.notify();
    }

    /// F1. Not while the missed posts list holds the window, unless its
    /// tour runs; over the editor the guide opens on top of it; during a
    /// tour it is the step's "Learn more".
    fn on_open_guide(&mut self, _: &OpenGuide, window: &mut Window, cx: &mut Context<Self>) {
        let missed_open = self.editor.is_none() && self.missed.read(cx).is_open();
        let step = self.bardo.read(cx).tour_step(missed_open);
        // Over the list, F1 is its own tour's "Learn more" alone.
        if missed_open && step.is_none() {
            return;
        }
        match step {
            Some(step) => {
                if let Some(guide) = step.guide {
                    self.guide_event(GuideEvent::LearnMore(guide), window, cx);
                }
            }
            None => {
                self.guide.update(cx, |guide, cx| guide.close_cards(cx));
                self.open_guide(window, cx);
            }
        }
    }

    /// The tour the screen on display offers: one with a tour of its own
    /// and something to show.
    fn screen_tour(&self, cx: &App) -> Option<ScreenTour> {
        let has_content = match self.screen {
            // A Settings tab's tour is the tab's own.
            Destination::Settings => {
                let tab = self.settings.read(cx).tab();
                return self
                    .bardo
                    .read(cx)
                    .place_tour(TourPlace::Settings(tab), true);
            }
            Destination::Channels => self.channels.read(cx).has_content(),
            Destination::Accounts => self.accounts.read(cx).has_content(cx),
            Destination::Research => self.research.read(cx).has_content(),
            Destination::Themes => self.themes.read(cx).has_content(),
            Destination::Performance => self.performance.read(cx).has_content(),
            Destination::Videos => self.projects.read(cx).has_content(),
            Destination::Narrators => self.personas.read(cx).has_content(),
            Destination::Products => self.products.read(cx).has_content(),
            Destination::World => self.world.read(cx).has_content(),
            Destination::Styles => self.styles.read(cx).has_content(),
            Destination::Templates => self.templates.read(cx).has_content(),
            Destination::Overview => self.overview.read(cx).has_content(),
            Destination::Library => match self.library_tab {
                LibraryTab::World => self.global_world.read(cx).has_content(),
                LibraryTab::Styles => self.global_styles.read(cx).has_content(),
                LibraryTab::Narrators => self.global_personas.read(cx).has_content(),
                LibraryTab::Products => self.global_products.read(cx).has_content(),
                LibraryTab::Templates => self.global_templates.read(cx).has_content(),
            },
            // Its providers and rates always show.
            Destination::Costs => true,
            _ => false,
        };
        self.bardo.read(cx).screen_tour(self.screen, has_content)
    }

    /// The tour the open project's stage on display offers: one with a
    /// tour of its own that has made something.
    fn stage_tour(&self, cx: &App) -> Option<ScreenTour> {
        if self.screen != Destination::Videos {
            return None;
        }
        let (stage, has_content) = self.projects.read(cx).stage_content()?;
        self.bardo.read(cx).stage_tour(stage, has_content)
    }

    /// Shift+F1: the tour of the stage on screen, else the screen's, when
    /// one is offered; in the editor, the editor's; over the missed posts
    /// list, the list's.
    fn on_tour_this_screen(
        &mut self,
        _: &TourThisScreen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Not mid-tour: a running tour keeps its step.
        if self.bardo.read(cx).tour_step(false).is_some() {
            return;
        }
        if let Some((editor, _)) = &self.editor {
            let has_content = editor.read(cx).has_content();
            if let Some(tour) = self.bardo.read(cx).stage_tour(Stage::Edit, has_content) {
                self.start_screen_tour(tour.tour, window, cx);
            }
            return;
        }
        if self.missed.read(cx).is_open() {
            if let Some(tour) = self.bardo.read(cx).place_tour(TourPlace::Missed, true) {
                self.start_screen_tour(tour.tour, window, cx);
            }
            return;
        }
        if let Some(tour) = self.stage_tour(cx).or_else(|| self.screen_tour(cx)) {
            self.start_screen_tour(tour.tour, window, cx);
        }
    }

    /// "Tour this screen": the cards over the screen close first.
    fn start_screen_tour(&mut self, tour: TourId, window: &mut Window, cx: &mut Context<Self>) {
        self.guide.update(cx, |guide, cx| guide.close_cards(cx));
        self.guide_event(GuideEvent::Start(tour), window, cx);
    }

    /// An ⓘ's "More in the guide": the Guide screen at that section.
    fn open_section(&mut self, section: GuideRef, _: &mut Window, cx: &mut Context<Self>) {
        self.guide.update(cx, |guide, cx| guide.close_cards(cx));
        self.show_section(section, cx);
        cx.notify();
    }

    /// Settings, at the setup screen for `target`.
    fn open_setup(&mut self, target: SetupTarget, window: &mut Window, cx: &mut Context<Self>) {
        self.settings
            .update(cx, |settings, cx| settings.open_setup(target, cx));
        self.pick(Destination::Settings, window, cx);
    }

    /// The Guide screen at `section`, over the editor when it is open.
    fn show_section(&mut self, section: GuideRef, cx: &mut Context<Self>) {
        self.remember_guide_origin(cx);
        self.guide_screen.update(cx, |screen, cx| {
            screen.open(section.page, Some(section.section), cx);
        });
        if self.editor.is_some() {
            self.cover_editor(cx);
        } else {
            self.screen = Destination::Guide;
        }
    }

    /// The guide goes over the editor, which is no longer drawn: playback
    /// pauses rather than play on unseen.
    fn cover_editor(&mut self, cx: &mut Context<Self>) {
        self.guide_over_editor = true;
        if let Some((editor, _)) = &self.editor {
            editor.update(cx, |editor, cx| editor.hold_for_tour(cx));
        }
    }

    /// A guide link or "Go to …": opens the place. From the guide over the
    /// editor, the editor itself is back where it was; any other place
    /// closes it.
    /// Takes up the offer to import settings: Settings › Backup, on the
    /// installer's file or the file dialog.
    fn import_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let offer = self.bardo.update(cx, |bardo, cx| {
            cx.notify();
            bardo.take_settings_offer()
        });
        self.go(GuidePlace::Settings(SettingsTab::Backup), window, cx);
        let file = offer.and_then(|offer| offer.file);
        self.settings.update(cx, |settings, cx| {
            settings.import_settings(file, window, cx)
        });
    }

    /// A `bardo:show/` link or a pointer's offer (#419): checks the place
    /// against what is open now, opens it as a link to it does, and lights
    /// the control. A place that cannot be used now stays closed and the
    /// card says why. Never over a tour, nor while the missed posts list
    /// holds the window. An `offer` followed from a card that came from an
    /// answer still leads back to it (#422).
    fn show_pointer(
        &mut self,
        target: PointerTarget,
        offer: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let missed_open = self.editor.is_none() && self.missed.read(cx).is_open();
        let video_open = self.projects.read(cx).current_stage().is_some();
        let moved = self.bardo.update(cx, |bardo, cx| {
            let state = bardo.place_state(video_open).ok()?;
            let moved = if offer {
                bardo.follow_pointer_offer(target, state, missed_open)
            } else {
                bardo.show_pointer(target, state, missed_open)
            };
            cx.notify();
            moved.ok()
        });
        let Some(moved) = moved else {
            return;
        };
        self.pointer_moved(moved, target.place, window, cx);
    }

    /// *Show me* on a step of an answer (#422): the step's place and
    /// control are checked against what is open now, as any pointer's are,
    /// and the card says what the step says and leads back to the answer.
    fn show_answer_step(&mut self, from: AnswerStep, window: &mut Window, cx: &mut Context<Self>) {
        let missed_open = self.editor.is_none() && self.missed.read(cx).is_open();
        let video_open = self.projects.read(cx).current_stage().is_some();
        let moved = self.bardo.update(cx, |bardo, cx| {
            let step = bardo.help_step(from).ok().flatten()?;
            let pointer = step.pointer?;
            let state = bardo.place_state(video_open).ok()?;
            let moved = bardo.show_answer_step(from, pointer, &step.text, state, missed_open);
            cx.notify();
            moved.ok().map(|moved| (moved, pointer.place))
        });
        let Some((moved, place)) = moved else {
            return;
        };
        self.pointer_moved(moved, place, window, cx);
    }

    /// Opens what a pointer that started asks for.
    fn pointer_moved(
        &mut self,
        moved: PointerMove,
        place: CatalogPlace,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.guide.update(cx, |guide, cx| guide.close_cards(cx));
        match moved {
            PointerMove::Open(place) => self.go(place, window, cx),
            // The title bar's switcher and the navigation are not drawn over
            // the editor: it closes, as a link to another place closes it.
            PointerMove::Stay if place == CatalogPlace::EveryScreen && self.editor.is_some() => {
                self.close_editor(window, cx)
            }
            // A place that cannot be used now, said from the guide over
            // the editor: the card shows over the guide, which stays.
            PointerMove::Stay => {}
        }
        cx.notify();
    }

    /// *Back to the answer* on a pointer's card (#422): the Guide, on the
    /// conversation the step belongs to.
    fn back_to_answer(&mut self, from: AnswerStep, window: &mut Window, cx: &mut Context<Self>) {
        self.close_update_notes(cx);
        // The answer keeps the place it was asked from: the place the
        // pointer went to is the answer's, not where the user was.
        self.guide_screen.update(cx, |screen, cx| {
            screen.show_answer_at(from.conversation, Some(from.question), window, cx);
            screen.focus_search(window, cx);
        });
        if self.editor.is_some() {
            self.cover_editor(cx);
        } else {
            self.screen = Destination::Guide;
        }
        cx.notify();
    }

    /// Ctrl+F1: the Guide with the keyboard in its field, to ask Bardo.
    /// From any screen but the editor, where the guide over it has the
    /// field; not during a tour, which keeps its step, nor while the
    /// missed posts list holds the window.
    fn on_ask_bardo(&mut self, _: &AskBardo, window: &mut Window, cx: &mut Context<Self>) {
        let missed_open = self.editor.is_none() && self.missed.read(cx).is_open();
        if missed_open || self.bardo.read(cx).tour_step(false).is_some() {
            return;
        }
        if self.editor.is_some() && !self.guide_over_editor {
            return;
        }
        self.guide.update(cx, |guide, cx| guide.close_cards(cx));
        self.open_guide(window, cx);
    }

    fn go(&mut self, place: GuidePlace, window: &mut Window, cx: &mut Context<Self>) {
        self.close_update_notes(cx);
        if self.editor.is_some() {
            if place == GuidePlace::Stage(Stage::Edit) {
                self.back_to_editor(window, cx);
                return;
            }
            self.close_editor(window, cx);
        }
        match place {
            GuidePlace::Screen(Destination::Jobs) => self.reveal(Destination::Jobs, window, cx),
            GuidePlace::Screen(place) => self.show(place, window, cx),
            GuidePlace::Stage(stage) => {
                self.pick(Destination::Videos, window, cx);
                self.projects
                    .update(cx, |projects, cx| projects.show_stage(stage, window, cx));
            }
            GuidePlace::Settings(tab) => {
                self.settings
                    .update(cx, |settings, cx| settings.show_tab(tab, cx));
                self.pick(Destination::Settings, window, cx);
            }
            GuidePlace::Library(tab) => {
                let changed = self.library_tab != tab;
                self.library_tab = tab;
                if changed && self.screen == Destination::Library {
                    self.reload_library(window, cx);
                }
                self.pick(Destination::Library, window, cx);
            }
        }
    }

    fn open_editor(
        &mut self,
        project: VideoProjectId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let bardo = self.bardo.clone();
        let editor = cx.new(|cx| EditorScreen::new(bardo, project, window, cx));
        let subscription =
            cx.subscribe_in(
                &editor,
                window,
                move |this, _, event, window, cx| match event {
                    EditorEvent::Close => this.close_editor(window, cx),
                    // The editor may have been opened from elsewhere (a drop on
                    // Performance): its project's Render stage is on Projects.
                    EditorEvent::Render => {
                        this.close_editor(window, cx);
                        this.pick(Destination::Videos, window, cx);
                        this.projects.update(cx, |projects, cx| {
                            projects.show_project(project, window, cx);
                            projects.show_stage(Stage::Render, window, cx)
                        });
                    }
                    EditorEvent::ToggleJobs => {
                        this.jobs_open = !this.jobs_open;
                        cx.notify();
                    }
                },
            );
        self.editor = Some((editor, subscription));
        self.guide_over_editor = false;
        self.guide
            .update(cx, |guide, cx| guide.set_over_editor(true, cx));
        cx.notify();
    }

    /// Opens a project's editor with its YouTube video's retention over
    /// the cut, at a drop when given.
    fn open_retention(
        &mut self,
        event: &OpenRetention,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_editor(event.project, window, cx);
        if let Some((editor, _)) = &self.editor {
            let at = event.at;
            editor.update(cx, |editor, cx| editor.show_retention(at, cx));
        }
    }

    /// Back to the projects screen: the editor lets go of its preview.
    fn close_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((editor, _)) = self.editor.take() else {
            return;
        };
        editor.update(cx, |editor, cx| editor.release(window, cx));
        self.guide_over_editor = false;
        self.guide
            .update(cx, |guide, cx| guide.set_over_editor(false, cx));
        // The editor may have queued jobs or removed old proxies, and a
        // changed cut no longer lines up with a post's retention.
        self.projects
            .update(cx, |projects, cx| projects.reload(window, cx));
        self.performance
            .update(cx, |performance, cx| performance.reload(window, cx));
        cx.notify();
    }

    /// Closes the guide over the editor: the editor is as it was, with the
    /// keyboard.
    fn back_to_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.guide_over_editor = false;
        if let Some((editor, _)) = &self.editor {
            editor.update(cx, |editor, cx| editor.focus(window, cx));
        }
        cx.notify();
    }

    fn navigation(&self, cx: &mut Context<Self>) -> Navigation {
        let shell = cx.entity().downgrade();
        let bardo = self.bardo.read(cx);
        let (ideas_tab, channels_tab) = (self.ideas_tab, self.channels_tab);
        let last = move |entry: NavEntry| match entry {
            NavEntry::Ideas => ideas_tab,
            NavEntry::ChannelsAndAccounts => channels_tab,
            entry => entry.places()[0],
        };
        let mut navigation = Navigation::new(bardo, self.screen, last, move |place, window, cx| {
            let _ = shell.update(cx, |shell, cx| shell.pick(place, window, cx));
        });
        navigation.jobs_open = self.jobs_open;
        navigation.guide_open = self.guide.read(cx).is_menu_open();
        navigation.scroll = self.nav_scroll.clone();
        navigation.jobs = self.jobs.read(cx).active();
        navigation.jobs_line = match navigation.jobs {
            0 => tr(bardo, Text::StatusNoJobs),
            1 => tr(bardo, Text::StatusOneJob),
            n => SharedString::from(bardo.text_with(Text::StatusJobs, &[("n", &n.to_string())])),
        };
        if let Some(spend) = &self.spend {
            navigation.spent = Some(SharedString::from(bardo.money(spend.total)));
            navigation.spent_line = Some(SharedString::from(bardo.text_with(
                Text::StatusMonthSpend,
                &[
                    ("amount", &bardo.money(spend.total)),
                    ("month", &bardo.month_name(bardo.current_month())),
                ],
            )));
            navigation.budgets = spend.budget_percent.map(|percent| BudgetMeter {
                percent,
                tone: match spend.level() {
                    BudgetLevel::Reached => Tone::Danger,
                    BudgetLevel::Warning => Tone::Warning,
                    BudgetLevel::Under => Tone::Accent,
                },
                line: SharedString::from(
                    bardo.text_with(Text::NavBudgetsUsed, &[("percent", &percent.to_string())]),
                ),
            });
        }
        navigation
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The tour's anchors are recorded afresh as this frame prepaints.
        crate::tour::begin_frame(window, cx);
        // The screens draw after the shell, fitted to the window.
        layout::set_room(
            layout::Room {
                window: window.viewport_size().width.into(),
                height: window.viewport_size().height.into(),
                jobs_open: self.jobs_open,
            },
            cx,
        );
        // Keys go to the root alone while nothing on screen has the keyboard
        // (nothing focused yet, or the focused button was on a screen that
        // is gone), which would miss the shell's F1. Everything Bardo draws,
        // popovers included, sits inside the shell; a dialog opened through
        // the kit's root (`open_dialog`, `open_sheet`) would sit beside it
        // and lose the keyboard to this.
        if !self.focus.contains_focused(window, cx) {
            let focus = self.focus.clone();
            window.on_next_frame(move |window, cx| {
                if !focus.contains_focused(window, cx) {
                    window.focus(&focus, cx);
                }
            });
        }
        let (colors, content) = match &self.editor {
            Some(_) if self.guide_over_editor => (
                title_bar::Colors::interface(cx),
                self.render_guide_over_editor(cx),
            ),
            Some((editor, _)) => (
                title_bar::Colors::editor(cx),
                self.render_editor(editor, window),
            ),
            None => (title_bar::Colors::interface(cx), self.render_screens(cx)),
        };
        // Over the editor, the Guide shows the editor's tours alone.
        let guide = self.guide.clone();
        // A copy built from source says so, as its data is its own.
        let dev = (bardo_storage::data_home() == bardo_storage::DataHome::Development)
            .then(|| tr(self.bardo.read(cx), Text::DevCopyChip));
        // The guide's layer covers the title bar too, so a tour can light
        // the project switcher there.
        v_flex()
            .relative()
            .size_full()
            .track_focus(&self.focus)
            .on_action(cx.listener(Self::on_open_guide))
            .on_action(cx.listener(Self::on_ask_bardo))
            .on_action(cx.listener(Self::on_tour_this_screen))
            .child(
                TitleBar::new(colors)
                    .dev(dev)
                    // The editor works on one video: switching waits until
                    // it closes.
                    .switcher(
                        self.editor
                            .is_none()
                            .then(|| self.switcher.clone().into_any_element()),
                    ),
            )
            .child(div().relative().flex_1().min_h_0().w_full().child(content))
            .child(guide)
    }
}

impl Shell {
    /// The editor over the whole window, the jobs panel beside it when open
    /// (over it when the window is narrow).
    fn render_editor(&self, editor: &Entity<EditorScreen>, window: &Window) -> AnyElement {
        let room = layout::Room {
            window: window.viewport_size().width.into(),
            height: window.viewport_size().height.into(),
            jobs_open: self.jobs_open,
        };
        let jobs = self.jobs_open.then(|| self.jobs.clone().into_any_element());
        let (area, beside) =
            layout::screen_area(editor.clone().into_any_element(), jobs, room.jobs_over(0.));
        h_flex()
            .size_full()
            .items_start()
            .child(area)
            .children(beside)
            .into_any_element()
    }

    /// The Guide screen over the editor, under a bar that goes back to it.
    fn render_guide_over_editor(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = look(cx).tokens;
        let back = Button::new("guide-back-to-editor")
            .ghost()
            .small()
            .icon(IconName::ChevronLeft)
            .label(tr(self.bardo.read(cx), Text::GuideBackToEditor))
            .on_click(cx.listener(|this, _, window, cx| this.back_to_editor(window, cx)));
        v_flex()
            .size_full()
            .bg(t.app)
            .child(
                h_flex()
                    .h(px(40.))
                    .flex_none()
                    .px_3()
                    .items_center()
                    .border_b(t.border_width)
                    .border_color(t.border)
                    .child(back),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(self.guide_screen.clone()),
            )
            .into_any_element()
    }

    /// The current screen in the layout, under the missed posts when any.
    fn render_screens(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let navigation = self.navigation(cx);
        // A screen's header reads whether the global library shows it.
        if cx.try_global::<ShownPlace>() != Some(&ShownPlace(self.screen)) {
            cx.set_global(ShownPlace(self.screen));
        }
        let screen = match self.screen {
            Destination::Overview => self.overview.clone().into_any_element(),
            Destination::Library => match self.library_tab {
                LibraryTab::World => self.global_world.clone().into_any_element(),
                LibraryTab::Styles => self.global_styles.clone().into_any_element(),
                LibraryTab::Narrators => self.global_personas.clone().into_any_element(),
                LibraryTab::Products => self.global_products.clone().into_any_element(),
                LibraryTab::Templates => self.global_templates.clone().into_any_element(),
            },
            Destination::Channels => self.channels.clone().into_any_element(),
            Destination::Accounts => self.accounts.clone().into_any_element(),
            Destination::Narrators => self.personas.clone().into_any_element(),
            Destination::Products => self.products.clone().into_any_element(),
            Destination::World => self.world.clone().into_any_element(),
            Destination::Styles => self.styles.clone().into_any_element(),
            Destination::Research => self.research.clone().into_any_element(),
            Destination::Themes => self.themes.clone().into_any_element(),
            Destination::Performance => self.performance.clone().into_any_element(),
            Destination::Guide => self.guide_screen.clone().into_any_element(),
            Destination::Videos | Destination::Jobs => self.projects.clone().into_any_element(),
            Destination::Templates => self.templates.clone().into_any_element(),
            Destination::Costs => self.costs.clone().into_any_element(),
            Destination::Settings => self.settings.clone().into_any_element(),
        };
        let jobs = self.jobs_open.then(|| self.jobs.clone().into_any_element());
        let mut shell = layout::shell(navigation, screen, jobs, cx);
        // A newer release, or YouTube waiting for the privacy policy: a bar
        // over the screens, in both layouts.
        let update = self.bardo.read(cx).update_banner();
        let privacy = self.bardo.read(cx).youtube_waits_for_privacy();
        let offer = self.bardo.read(cx).settings_offer().cloned();
        if update.is_some() || privacy || offer.is_some() {
            let offer = offer.map(|offer| {
                crate::settings_transfer::banner(
                    self.bardo.read(cx),
                    &offer,
                    cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.import_settings(window, cx)
                    }),
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.bardo.update(cx, |bardo, cx| {
                            bardo.take_settings_offer();
                            cx.notify();
                        });
                    }),
                    cx,
                )
            });
            shell = v_flex()
                .size_full()
                .children(offer)
                .when(privacy, |bars| {
                    bars.child(crate::privacy::banner(&self.bardo, cx))
                })
                .children(update.map(|version| {
                    let notes = self.update_notes.read(cx).focus_handle();
                    crate::updates::banner(&self.bardo, &version, notes, cx)
                }))
                .child(div().flex_1().min_h_0().w_full().child(shell))
                .into_any_element();
        }
        let notes = self.update_notes.read(cx).is_open(cx);
        let missed = self.missed.read(cx).is_open();
        if !notes && !missed {
            return shell;
        }
        // The missed posts ask first: they draw over the notes.
        div()
            .relative()
            .size_full()
            .child(shell)
            .when(notes, |screens| screens.child(self.update_notes.clone()))
            .when(missed, |screens| screens.child(self.missed.clone()))
            .into_any_element()
    }
}

/// The look job's walk through the screens ([`crate::showcase`]).
#[cfg(feature = "showcase")]
impl Shell {
    pub(crate) fn bardo(&self) -> Entity<Bardo> {
        self.bardo.clone()
    }

    /// Nothing over the screens but what a shot shows: no first-run offer
    /// and no offer to bring settings in.
    pub(crate) fn prepare_showcase(&mut self, cx: &mut Context<Self>) {
        self.bardo.update(cx, |bardo, cx| {
            bardo.decline_tour_offer(true);
            bardo.take_settings_offer();
            cx.notify();
        });
        cx.notify();
    }

    /// Shows `place` the way a guide link does, with the jobs panel, the
    /// Guide's menu and its cards closed first.
    pub(crate) fn show_place(
        &mut self,
        place: bardo_app::ShowcasePlace,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.jobs_open = false;
        self.guide.update(cx, |guide, cx| guide.close_cards(cx));
        match place {
            bardo_app::ShowcasePlace::Place(place) => {
                // The Brief stage opened an ad project; the stages after
                // it show the project the walk was on.
                if matches!(place, GuidePlace::Stage(stage) if stage != Stage::Brief) {
                    self.projects
                        .update(cx, |projects, cx| projects.leave_ad_project(window, cx));
                }
                self.go(place, window, cx)
            }
            bardo_app::ShowcasePlace::Guide => {
                self.close_editor(window, cx);
                self.show(Destination::Guide, window, cx);
                self.guide_screen
                    .update(cx, |guide, cx| guide.leave_answer(cx));
            }
            // A saved question's answer: the newest, which the seed asks
            // in English, or the one after it, asked in Portuguese.
            bardo_app::ShowcasePlace::Answer => {
                self.close_editor(window, cx);
                self.show(Destination::Guide, window, cx);
                let bardo = self.bardo.read(cx);
                let skip = usize::from(bardo.ui_language() == bardo_app::bardo_domain::UiLanguage::PtBr);
                let shown = bardo.help_list().ok().and_then(|questions| {
                    let pick = questions.get(skip).or(questions.first());
                    pick.map(|q| q.conversation)
                });
                if let Some(conversation) = shown {
                    self.guide_screen
                        .update(cx, |guide, cx| guide.show_answer(conversation, window, cx));
                }
            }
        }
        cx.notify();
    }

    /// Whether a job still runs (the editor's proxies) or the render
    /// review is still measuring.
    pub(crate) fn showcase_busy(&self, cx: &App) -> bool {
        self.projects.read(cx).is_checking_render()
            || self
                .bardo
                .read(cx)
                .jobs()
                .iter()
                .any(|job| job.state().is_active())
    }
}

/// The project open now, if any.
fn open_project_of(bardo: &Entity<Bardo>, cx: &App) -> Option<ProjectId> {
    bardo
        .read(cx)
        .open_project()
        .ok()
        .flatten()
        .map(|project| project.id)
}
