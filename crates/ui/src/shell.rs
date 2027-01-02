use std::rc::Rc;

use bardo_app::bardo_domain::{
    BudgetLevel, ChannelId, HelpConversationId, LibraryItem, PersonaId, ProjectId, TourId,
    VideoProjectId,
};
use bardo_app::{
    AskGround, AskPanelView, BarEdge, Following, LibraryTab, NavEntry, WindowClass, folded_bar_edge,
};
use bardo_app::{
    Bardo, CatalogPlace, CommandTarget, Destination, GuidePlace, GuideRef, HelpPointer, NavCounts,
    PointerMove, PointerTarget, ScreenTour, SettingsTab, SetupTarget, SpendSummary, Stage, Text,
    TourAnchor, TourMove, TourPlace, WayOut,
};
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::input::Escape as InputEscape;
use gpui_kit::component::{IconName, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Entity, FocusHandle, KeyDownEvent, ScrollHandle, SharedString,
    Subscription, Task, Window, div,
};

use crate::accounts::AccountsScreen;
use crate::ad_angles::{OpenProject, Opens};
use crate::appearance::look;
use crate::appearance_choices;
use crate::appearance_panel::{AppearanceButton, OpenAppearanceSettings};
use crate::batches::{Batches, BatchesMoved};
use crate::channels::ChannelsScreen;
use crate::command_palette::{CommandPalette, OpenPalette, PaletteEvent, Where};
use crate::costs::CostsScreen;
use crate::editor::{EditorEvent, EditorScreen};
use crate::guide::{Begin, Guide, GuideEvent, GuideHooks};
use crate::guide_screen::{AskBardo, GuideScreen, GuideScreenEvent, OpenGuide, TourThisScreen};
use crate::highlights::HighlightsScreen;
use crate::jobs::{CloseJobs, JobsActed, JobsPanel};
use crate::kit::{self, TextRoles as _, Tone};
use crate::layout;
use crate::leaving::{Away, ProjectGuard, RecordForm as _};
use crate::library::{LibraryScope, ShowGlobal};
use crate::missed::{MissedChanged, MissedPosts};
use crate::overview::{
    OpenCosts, OpenIdeas, OpenLooseVideos, OpenVarietyPlace, OpenVideo, OverviewScreen,
};
use crate::parts::{BudgetMeter, Navigation, ShownPlace};
use crate::performance::{OpenRetention, PerformanceScreen};
use crate::personas::PersonasScreen;
use crate::products::ProductsScreen;
use crate::project_switcher::{ProjectSwitched, ProjectSwitcher};
use crate::projects::{
    EditorAt, NewAd, OpenEditor, OpenProducts, OpenSource, OpenWorld, ProjectsScreen, StartVideo,
};
use crate::research::{OpenNicheIdeas, ResearchScreen};
use crate::runs_ahead::{RunsAhead, RunsMoved};
use crate::settings::{SettingsScreen, TestJobStarted};
use crate::styles::StylesScreen;
use crate::templates::TemplatesScreen;
use crate::themes::{OpenResearch, OpenRunForm, ThemesScreen};
use crate::title_bar::{self, TitleBar};
use crate::world::{WorldScope, WorldScreen};

mod leaving_project;

/// A UI string in the active language.
///
/// A text that lacks something of another place is no plain text: it is
/// drawn with its button ([`crate::kit::said`]), which the tests hold every
/// screen to.
#[cfg_attr(test, track_caller)]
pub(crate) fn tr(bardo: &Bardo, text: Text) -> SharedString {
    #[cfg(test)]
    assert!(
        !text.has_way_out(),
        "{text:?} is drawn without its way out: say it with kit::said"
    );
    SharedString::from(bardo.text(text).into_owned())
}

/// The main window: the navigation, the current screen, and the jobs panel
/// beside it when open; where each goes is the interface style's
/// ([`crate::layout`]). `Bardo` lives in an entity so screens re-render
/// when it changes (e.g. the language, set in Settings).
pub struct Shell {
    bardo: Entity<Bardo>,
    screen: Destination,
    /// Where the welcome tour was offered, while it is.
    offered_on: Option<Destination>,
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
    /// The source videos of the open project or of *No project* (#705).
    highlights: Entity<HighlightsScreen>,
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
    /// The title bar's Appearance button and its panel (#404).
    appearance: Entity<AppearanceButton>,
    /// *Search or go to…* in the title bar, and its list (#407).
    palette: Entity<CommandPalette>,
    /// The project open when the screens last loaded: a first channel or
    /// a settings file can open one without the switcher.
    open_project: OpenNow,
    /// The change of project that waits for an answer about words not
    /// saved (#1004), and the focus of its question.
    to_leave: Option<leaving_project::ToLeave>,
    leave_focus: FocusHandle,
    /// Kept alive while closed, so the navigation's count stays current.
    jobs: Entity<JobsPanel>,
    jobs_open: bool,
    /// Scheduled posts that missed their time, over the window until the
    /// user decides on each or puts them off.
    missed: Entity<MissedPosts>,
    /// Takes the highlights made in a batch on.
    batches: Entity<Batches>,
    /// Takes the videos that run ahead on (#506).
    runs_ahead: Entity<RunsAhead>,
    /// The newer release's notes, over the screens when the banner's "See
    /// what's new" opens them (#359).
    update_notes: Entity<crate::updates::UpdateNotes>,
    /// The first-run offer, the help menu and the guided tour, over the
    /// screens.
    guide: Entity<Guide>,
    /// Whether Videos showed its list, not a video, when the tour started.
    listed_before_tour: bool,
    /// The user guide, a screen of its own.
    guide_screen: Entity<GuideScreen>,
    /// The navigation's scroll, kept across frames so the tour can bring
    /// a place into view.
    nav_scroll: ScrollHandle,
    nav_open_row: Rc<crate::parts::OpenRow>,
    /// This month's spend for the navigation, and the job revision it was
    /// read at.
    spend: Option<SpendSummary>,
    spend_revision: u64,
    /// What the navigation counts beside Ideas and Videos, read again
    /// whenever the screens that change them say they changed.
    counts: NavCounts,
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
        let highlights = cx.new(|cx| HighlightsScreen::new(bardo.clone(), window, cx));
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
        // Miniatures no screen asked for in a month leave the cache.
        crate::miniatures::sweep(&bardo, cx);
        let templates =
            cx.new(|cx| TemplatesScreen::new(bardo.clone(), LibraryScope::Project, window, cx));
        let global_templates =
            cx.new(|cx| TemplatesScreen::new(bardo.clone(), LibraryScope::Global, window, cx));
        let costs = cx.new(|cx| CostsScreen::new(bardo.clone(), window, cx));
        let settings = cx.new(|cx| SettingsScreen::new(bardo.clone(), window, cx));
        let switcher = cx.new(|cx| ProjectSwitcher::new(bardo.clone(), window, cx));
        let appearance_button = cx.new(|cx| AppearanceButton::new(bardo.clone(), window, cx));
        let palette = cx.new(|cx| CommandPalette::new(bardo.clone(), window, cx));
        let jobs = cx.new(|cx| JobsPanel::new(bardo.clone(), window, cx));
        let missed = cx.new(|cx| MissedPosts::new(bardo.clone(), window, cx));
        let batches = cx.new(|cx| Batches::new(bardo.clone(), cx));
        let runs_ahead = cx.new(|cx| RunsAhead::new(bardo.clone(), cx));
        let update_notes = cx.new(|cx| crate::updates::UpdateNotes::new(bardo.clone(), cx));
        let guide = cx.new(|cx| Guide::new(bardo.clone(), missed.clone(), cx));
        let guide_screen = cx.new(|cx| GuideScreen::new(bardo.clone(), window, cx));
        // The startup theme guessed the system's appearance before any
        // window existed; this window knows it.
        appearance_choices::show(&bardo, window, cx);
        let subscriptions = vec![
            // The panel's last line: the rest of the choices.
            cx.subscribe_in(
                &appearance_button,
                window,
                |this, _, _: &OpenAppearanceSettings, window, cx| {
                    this.go(GuidePlace::Settings(SettingsTab::Appearance), window, cx);
                },
            ),
            // The title bar stays in reach during a tour, and what opens
            // from it would lie under the tour's dimming, out of reach.
            cx.observe_in(&appearance_button, window, |this, button, window, cx| {
                if button.read(cx).is_open() {
                    this.leave_tour(window, cx);
                }
            }),
            cx.observe_in(&switcher, window, |this, switcher, window, cx| {
                if switcher.read(cx).is_open() {
                    this.leave_tour(window, cx);
                }
            }),
            cx.subscribe_in(
                &palette,
                window,
                |this, _, event: &PaletteEvent, window, cx| {
                    this.palette_event(event.clone(), window, cx);
                },
            ),
            // Overview's Continue and Open: the video at its next step.
            cx.subscribe_in(
                &overview,
                window,
                |this, _, event: &OpenVideo, window, cx| {
                    this.open_video(event.video, event.stage, window, cx);
                },
            ),
            // What a video repeats of its channel's last ones (#476): the
            // place it is changed at.
            cx.subscribe_in(
                &overview,
                window,
                |this, _, event: &OpenVarietyPlace, window, cx| {
                    let place = event.place;
                    this.open_video(event.video, None, window, cx);
                    this.projects.update(cx, |projects, cx| {
                        projects.open_variety_place(place, window, cx)
                    });
                },
            ),
            cx.subscribe(&jobs, |this, _, _: &CloseJobs, cx| {
                this.jobs_open = false;
                cx.notify();
            }),
            cx.subscribe_in(&jobs, window, |this, _, _: &JobsActed, window, cx| {
                this.projects
                    .update(cx, |projects, cx| projects.read_jobs(window, cx));
            }),
            cx.subscribe_in(
                &settings,
                window,
                |this, _, _: &TestJobStarted, window, cx| {
                    this.jobs
                        .update(cx, |jobs, cx| jobs.show_no_project(window, cx));
                    this.jobs_open = true;
                    cx.notify();
                },
            ),
            cx.subscribe_in(&overview, window, |this, _, _: &OpenIdeas, window, cx| {
                this.pick(Destination::Themes, window, cx);
                this.themes
                    .update(cx, |themes, cx| themes.show_waiting(window, cx));
            }),
            cx.subscribe_in(&overview, window, |this, _, _: &OpenCosts, window, cx| {
                this.pick(Destination::Costs, window, cx);
            }),
            cx.subscribe_in(
                &overview,
                window,
                |this, _, _: &OpenLooseVideos, window, cx| {
                    this.pick(Destination::Videos, window, cx);
                    this.projects
                        .update(cx, |projects, cx| projects.show_list(cx));
                },
            ),
            // *Suggest ideas* on a niche's result (#857): Themes with that
            // channel and niche picked. Nothing is asked of a provider.
            cx.subscribe_in(
                &research,
                window,
                |this, _, event: &OpenNicheIdeas, window, cx| {
                    this.pick(Destination::Themes, window, cx);
                    this.themes.update(cx, |themes, cx| {
                        themes.show_niche(event.channel, &event.niche, event.format, window, cx)
                    });
                },
            ),
            // The way back (#859): Research with the format Themes has no
            // numbers for. Nothing is asked of a provider.
            cx.subscribe_in(
                &themes,
                window,
                |this, _, event: &OpenResearch, window, cx| {
                    this.pick(Destination::Research, window, cx);
                    this.research.update(cx, |research, cx| {
                        research.show_format(event.channel, event.format, window, cx)
                    });
                },
            ),
            // *Open video* on Themes (#964): the video an idea started.
            cx.subscribe_in(&themes, window, |this, _, event: &OpenVideo, window, cx| {
                this.open_video(event.video, event.stage, window, cx);
            }),
            // *Approve and run ahead…* on Themes (#511): the new video with
            // its run form.
            cx.subscribe_in(
                &themes,
                window,
                |this, _, event: &OpenRunForm, window, cx| {
                    this.open_video(event.0, None, window, cx);
                    this.projects.update(cx, |projects, cx| {
                        projects.open_run_form(event.0, window, cx)
                    });
                },
            ),
            // Another project opened: every screen shows it now.
            cx.subscribe_in(
                &switcher,
                window,
                |this, _, _: &ProjectSwitched, window, cx| {
                    this.project_switched(true, window, cx);
                },
            ),
            // A job that moved may have spent something.
            cx.observe(&jobs, |this, _, cx| {
                if this.bardo.read(cx).jobs_revision() != this.spend_revision {
                    this.follow_jobs(cx);
                }
                // A job that moved may have missed its post's time.
                this.missed.update(cx, |missed, cx| missed.jobs_moved(cx));
                // And one that ended may have a batch's next step due.
                this.batches
                    .update(cx, |batches, cx| batches.jobs_moved(cx));
                this.runs_ahead.update(cx, |runs, cx| runs.jobs_moved(cx));
                cx.notify();
            }),
            // A video that runs ahead (#506) took a step or ended.
            cx.subscribe_in(&runs_ahead, window, |this, _, _: &RunsMoved, window, cx| {
                this.projects
                    .update(cx, |projects, cx| projects.runs_moved(window, cx));
                if let Some((editor, _)) = &this.editor {
                    editor.update(cx, |editor, cx| editor.runs_moved(cx));
                }
                if this.screen == Destination::Overview {
                    this.overview.update(cx, |overview, cx| overview.reload(cx));
                }
                cx.notify();
            }),
            cx.subscribe(&projects, |this, _, _: &RunsMoved, cx| {
                this.runs_ahead.update(cx, |runs, cx| runs.go_on(cx));
            }),
            cx.subscribe(&overview, |this, _, _: &RunsMoved, cx| {
                this.runs_ahead.update(cx, |runs, cx| runs.go_on(cx));
            }),
            cx.subscribe_in(&batches, window, |this, _, _: &BatchesMoved, window, cx| {
                this.highlights
                    .update(cx, |highlights, cx| highlights.batches_moved(cx));
                this.projects
                    .update(cx, |projects, cx| projects.batches_moved(window, cx));
                cx.notify();
            }),
            cx.subscribe(&highlights, |this, _, _: &BatchesMoved, cx| {
                this.batches.update(cx, |batches, cx| batches.go_on(cx));
            }),
            cx.subscribe(&projects, |this, _, _: &BatchesMoved, cx| {
                this.batches.update(cx, |batches, cx| batches.go_on(cx));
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
                |this, _, event: &GuideScreenEvent, window, cx| match event.clone() {
                    GuideScreenEvent::Tour(tour) => {
                        this.guide_event(GuideEvent::Start(tour), window, cx);
                    }
                    GuideScreenEvent::Go(place) => this.go(place, window, cx),
                    GuideScreenEvent::Show(target) => this.show_pointer(target, window, cx),
                    GuideScreenEvent::ShowStep {
                        pointer,
                        text,
                        conversation,
                        turn,
                        step,
                    } => {
                        if this.bardo.read(cx).ask_panel_is_open() {
                            this.follow_panel_step(conversation, turn, step, window, cx);
                        } else {
                            this.show_help_step(pointer, &text, conversation, window, cx);
                        }
                    }
                    GuideScreenEvent::ShowGuide => {
                        this.close_ask_panel(cx);
                        this.close_editor(window, cx);
                        this.show(Destination::Guide, window, cx);
                    }
                    GuideScreenEvent::ClosePanel => this.close_ask_panel(cx),
                    GuideScreenEvent::NextStep => this.next_panel_step(window, cx),
                },
            ),
            // The Ask panel is the Guide screen's, drawn over the screens
            // (#423): it shows what moved there.
            cx.observe(&guide_screen, |this, _, cx| {
                if this.bardo.read(cx).ask_panel_is_open() {
                    cx.notify();
                }
            }),
            // Budgets change on the costs screen.
            cx.observe(&costs, |this, _, cx| {
                this.follow_jobs(cx);
                cx.notify();
            }),
            // Themes are suggested, approved and discarded on Themes, and
            // videos start, are archived and deleted on Videos: the
            // navigation counts them.
            cx.observe(&themes, |this, _, cx| this.refresh_counts(cx)),
            cx.observe(&projects, |this, _, cx| this.refresh_counts(cx)),
            // The title follows the interface language, and the update
            // bar what the last check found.
            // The look follows the profile's choices and the open
            // project's color, whoever changed them (an import, the
            // switcher, a project's own settings).
            cx.observe_in(&bardo, window, |_, bardo, window, cx| {
                window.set_window_title(&bardo.read(cx).text(Text::AppName));
                appearance_choices::show(&bardo, window, cx);
                cx.notify();
            }),
            // The mode *Windows* switches with the system's light or dark.
            cx.observe_window_appearance(window, |this, window, cx| {
                appearance_choices::show(&this.bardo, window, cx);
            }),
            kit::closes_tips(window, cx),
            // An interface size above 100% gives way in a window too
            // small for it, and comes back as the window grows (#408).
            cx.observe_window_bounds(window, |this, window, cx| {
                appearance_choices::show(&this.bardo, window, cx);
            }),
            cx.subscribe_in(
                &projects,
                window,
                |this, _, event: &OpenEditor, window, cx| {
                    this.open_editor(event.project, window, cx);
                    let Some((editor, _)) = &this.editor else {
                        return;
                    };
                    editor.update(cx, |editor, cx| match event.at {
                        EditorAt::Cut => {}
                        EditorAt::Media => editor.show_media(cx),
                        EditorAt::Moment(at) => editor.seek_into_view(at, cx),
                        EditorAt::Still(at) => editor.show_pacing(Some(at), cx),
                        EditorAt::Excerpts(excerpt) => editor.show_excerpts_at(excerpt, cx),
                        EditorAt::Map(asset) => editor.open_map_of(asset, window, cx),
                    });
                },
            ),
            // A highlight's source, and the video a highlight became.
            cx.subscribe_in(
                &projects,
                window,
                |this, _, event: &OpenSource, window, cx| {
                    this.pick(Destination::Highlights, window, cx);
                    this.highlights
                        .update(cx, |screen, cx| screen.show_source(event.0, window, cx));
                },
            ),
            cx.subscribe_in(
                &projects,
                window,
                |this, _, event: &StartVideo, window, cx| {
                    this.pick(Destination::Themes, window, cx);
                    if let Some(channel) = event.channel {
                        this.themes
                            .update(cx, |themes, cx| themes.show_channel(channel, window, cx));
                    }
                },
            ),
            cx.subscribe_in(
                &highlights,
                window,
                |this, _, event: &OpenVideo, window, cx| {
                    this.open_video(event.video, event.stage, window, cx);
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
            // *New ad…* on Videos with no project open (ADR-0064).
            cx.subscribe_in(&projects, window, |this, _, event: &NewAd, window, cx| {
                this.library_tab = LibraryTab::Products;
                this.pick(Destination::Library, window, cx);
                this.global_products.update(cx, |products, cx| {
                    products.show_ad_angles(event.0, window, cx)
                });
            }),
            // *Open Products*, on *New ad…* with none ready (#698).
            cx.subscribe_in(
                &projects,
                window,
                |this, _, _: &OpenProducts, window, cx| {
                    this.library_tab = LibraryTab::Products;
                    this.pick(Destination::Library, window, cx);
                },
            ),
            // A scene's character, to draw it in the World (#826).
            cx.subscribe_in(
                &projects,
                window,
                |this, _, event: &OpenWorld, window, cx| {
                    let global = match &event.item {
                        Some(item) => item.owner_project.is_none(),
                        None => event.loose,
                    };
                    let world = match global {
                        true => {
                            this.library_tab = LibraryTab::World;
                            this.pick(Destination::Library, window, cx);
                            this.global_world.clone()
                        }
                        false => {
                            this.pick(Destination::World, window, cx);
                            this.world.clone()
                        }
                    };
                    if let Some(item) = &event.item {
                        world.update(cx, |world, cx| {
                            world.show_poses(item.id, event.look.as_ref(), window, cx)
                        });
                    }
                },
            ),
            // An ad angle's project, asked for on Products.
            cx.subscribe_in(
                &products,
                window,
                |this, _, event: &OpenProject, window, cx| {
                    this.show_ad_video(event.video, event.opens, window, cx);
                },
            ),
            cx.subscribe_in(
                &global_products,
                window,
                |this, _, event: &OpenProject, window, cx| {
                    this.show_ad_video(event.video, event.opens, window, cx);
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
        let help_shell = cx.entity().downgrade();
        let begin_shell = cx.entity().downgrade();
        let follow_shell = cx.entity().downgrade();
        cx.set_global(GuideHooks {
            help: Rc::new(move |lines, _, cx| {
                let _ = help_shell.update(cx, |shell, cx| shell.toggle_help(lines, cx));
            }),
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
            follow: Rc::new(move |way, window, cx| {
                let _ = follow_shell.update(cx, |shell, cx| shell.follow(way, window, cx));
            }),
            begin: Rc::new(move |what, window, cx| {
                let _ = begin_shell.update(cx, |shell, cx| shell.begin(what, window, cx));
            }),
        });
        let leave_shell = cx.entity().downgrade();
        cx.set_global(ProjectGuard(Rc::new(move |away, go, cx| {
            leave_shell
                .update(cx, |shell, cx| shell.leave_project(away, go, cx))
                .unwrap_or(false)
        })));
        let update_checks = crate::updates::check_daily(bardo.downgrade(), cx);
        let privacy_upkeep = crate::privacy::upkeep_daily(bardo.downgrade(), cx);
        let open_project = open_project_of(&bardo, cx);
        let mut shell = Self {
            bardo,
            screen: Destination::START,
            offered_on: None,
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
            highlights,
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
            appearance: appearance_button,
            palette,
            open_project,
            to_leave: None,
            leave_focus: cx.focus_handle(),
            jobs,
            jobs_open: false,
            missed,
            batches,
            runs_ahead,
            update_notes,
            guide,
            listed_before_tour: false,
            guide_screen,
            nav_scroll: ScrollHandle::new(),
            nav_open_row: Rc::default(),
            spend: None,
            spend_revision: 0,
            counts: NavCounts::default(),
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
        } else if let Some(video) = shell.bardo.read(cx).start_video() {
            // The start screen the profile chose (#404): the video that
            // was open last, at the stage it is at.
            shell.open_video(video, None, window, cx);
        }
        shell
    }

    /// Re-reads every screen that shows the open project, and starts Jobs
    /// and Costs on it. `asked`: what was typed for the project before and
    /// is still not saved goes, as the user said (#1004).
    fn project_switched(&mut self, asked: bool, window: &mut Window, cx: &mut Context<Self>) {
        let now = open_project_of(&self.bardo, cx);
        let another = std::mem::replace(&mut self.open_project, now) != now;
        if another && asked {
            self.drop_words(window, cx);
        }
        // The accent may be the open project's color.
        appearance_choices::show(&self.bardo, window, cx);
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
            .update(cx, |templates, cx| templates.come_back(window, cx));
        // Their Bring into the project goes to the open project.
        self.global_personas
            .update(cx, |personas, cx| personas.reload(window, cx));
        self.global_products
            .update(cx, |products, cx| products.reload(window, cx));
        self.highlights.update(cx, |highlights, cx| {
            if another && !highlights.unsaved(cx) {
                highlights.project_switched(window, cx)
            } else {
                highlights.reload(window, cx)
            }
        });
        self.world.update(cx, |world, cx| world.reload(window, cx));
        // The global world's looks are the open project's channels'.
        self.global_world
            .update(cx, |world, cx| world.reload(window, cx));
        self.styles
            .update(cx, |styles, cx| styles.reload(window, cx));
        self.settings
            .update(cx, |settings, cx| settings.project_switched(window, cx));
        self.costs
            .update(cx, |costs, cx| costs.project_switched(window, cx));
        self.jobs
            .update(cx, |jobs, cx| jobs.project_switched(window, cx));
        self.refresh_spend(cx);
        cx.notify();
    }

    /// Reads the spend again. Overview on screen follows a job that started
    /// or ended, whoever sees it first (Jobs or Costs): its video's next step
    /// and the month's spend.
    fn follow_jobs(&mut self, cx: &mut Context<Self>) {
        let moved = self.bardo.read(cx).jobs_revision() != self.spend_revision;
        self.refresh_spend(cx);
        if moved && self.screen == Destination::Overview {
            self.overview.update(cx, |overview, cx| overview.reload(cx));
        }
    }

    fn refresh_spend(&mut self, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        self.spend_revision = bardo.jobs_revision();
        self.spend = bardo
            .costs(bardo.current_month())
            .ok()
            .map(|view| view.summary());
        // What every screen with paid actions says once (#462).
        crate::spend::refresh_budgets(&self.bardo.clone(), cx);
        // A job that ended, a place picked, another project: what the
        // navigation counts may have moved with them.
        self.refresh_counts(cx);
    }

    /// Reads again what the navigation counts beside Ideas and Videos,
    /// and draws again when a count moved. A count that cannot be read
    /// stays as it was.
    fn refresh_counts(&mut self, cx: &mut Context<Self>) {
        match self.bardo.read(cx).nav_counts() {
            Ok(counts) if counts != self.counts => {
                self.counts = counts;
                cx.notify();
            }
            Ok(_) => {}
            Err(error) => tracing::warn!("the navigation's counts were not read: {error}"),
        }
    }

    /// Whether going to `place` opens the navigation's Ideas on the ideas,
    /// and not one tab there from another.
    fn opens_ideas(&self, place: Destination) -> bool {
        place == Destination::Themes && self.screen.entry() != place.entry()
    }

    /// A pick in the navigation: Videos picked while it is on screen
    /// shows the list of videos (#400), the way back from the open one.
    fn pick_in_navigation(
        &mut self,
        place: Destination,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let again = place == Destination::Videos && self.screen == place;
        if place == Destination::Settings {
            self.settings
                .update(cx, |settings, cx| settings.open_list(window, cx));
        }
        let ideas = self.opens_ideas(place);
        self.pick(place, window, cx);
        if ideas {
            self.themes
                .update(cx, |themes, cx| themes.show_waiting(window, cx));
        }
        if again {
            self.projects
                .update(cx, |projects, cx| projects.show_list(cx));
        }
    }

    /// Goes to `place`; Jobs opens or closes its panel beside the screen,
    /// Guide its menu.
    fn pick(&mut self, place: Destination, window: &mut Window, cx: &mut Context<Self>) {
        self.to_leave = None;
        if open_project_of(&self.bardo, cx) != self.open_project {
            self.project_switched(false, window, cx);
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
        // The Guide entry opens the guide, as F1 does; the menu it used
        // to open is behind every screen's help button (#399).
        if place == Destination::Guide {
            self.guide.update(cx, |guide, cx| guide.close_cards(cx));
            self.open_guide(window, cx);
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
                Destination::Highlights => self
                    .highlights
                    .update(cx, |highlights, cx| highlights.reload(window, cx)),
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
                    .update(cx, |templates, cx| templates.come_back(window, cx)),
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
        opens: Opens,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let elsewhere = {
            let bardo = self.bardo.read(cx);
            match opens {
                Opens::Here => false,
                Opens::NoProject => !bardo.loose_open(),
                Opens::Project(project) => self.open_project.project != Some(project),
            }
        };
        if elsewhere {
            let shell = cx.entity().downgrade();
            let go = move |window: &mut Window, cx: &mut App| {
                let _ = shell.update(cx, |shell, cx| {
                    shell.show_ad_video_now(video, opens, window, cx)
                });
            };
            let name = {
                let bardo = self.bardo.read(cx);
                match opens {
                    Opens::Project(id) => {
                        let projects = bardo.projects().unwrap_or_default();
                        (projects.into_iter())
                            .find(|project| project.id == id)
                            .map(|project| SharedString::from(project.name().to_owned()))
                    }
                    Opens::Here | Opens::NoProject => Some(tr(bardo, Text::LooseSwitcherRow)),
                }
            };
            if self.leave_project(Away::Open(name), Rc::new(go), cx) {
                return;
            }
        }
        self.show_ad_video_now(video, opens, window, cx);
    }

    fn show_ad_video_now(
        &mut self,
        video: VideoProjectId,
        opens: Opens,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A loose ad sits under *No project*, or in the project it moved
        // into: that opens first (#692).
        // `None`: the switch failed (an archived project), and the video
        // is not in the project open, so nothing opens.
        let switched = {
            let bardo = self.bardo.read(cx);
            match opens {
                Opens::Here => Some(false),
                Opens::NoProject if bardo.loose_open() => Some(false),
                Opens::NoProject => bardo.open_loose_videos().ok().map(|()| true),
                Opens::Project(project) => {
                    let open = bardo.open_project().ok().flatten().map(|open| open.id);
                    if open == Some(project) {
                        Some(false)
                    } else {
                        bardo.switch_project(project).ok().map(|_| true)
                    }
                }
            }
        };
        let Some(switched) = switched else {
            return;
        };
        if switched {
            self.project_switched(true, window, cx);
        }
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
                .update(cx, |templates, cx| templates.come_back(window, cx)),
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
    pub(crate) fn guide_event(
        &mut self,
        event: GuideEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.palette.update(cx, |palette, cx| palette.dismiss(cx));
        // The missed posts are not drawn over the editor, so they hold
        // nothing back there.
        let missed_open = self.editor.is_none() && self.missed.read(cx).is_open();
        let from = self.screen;
        // In the editor, Resume tour is out of reach: its tours go back to
        // the step they closed on.
        let in_editor = self.editor.is_some();
        let listed = self.projects.read(cx).lists_videos();
        if matches!(event, GuideEvent::Start(_) | GuideEvent::Resume) {
            self.listed_before_tour = listed;
        }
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
            GuideEvent::Reset
            | GuideEvent::OpenGuide
            | GuideEvent::AskBardo
            | GuideEvent::Section(_) => None,
            GuideEvent::PointerDone => {
                bardo.close_pointer();
                None
            }
            // Shown below, once the tour's moves are done.
            GuideEvent::PointerFollow(_) | GuideEvent::PointerBack(_) => None,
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
        // A tour left goes back to the list, or to the video, it started on.
        if matches!(moved, Some(TourMove::Left(_))) && listed != self.listed_before_tour {
            let listed = self.listed_before_tour;
            self.projects.update(cx, |projects, cx| match listed {
                true => projects.show_list(cx),
                false => projects.leave_list(cx),
            });
        }
        self.guide.update(cx, |guide, cx| guide.moved(cx));
        match event {
            GuideEvent::OpenGuide => self.open_guide(window, cx),
            GuideEvent::Section(section) => self.open_section(section, window, cx),
            GuideEvent::AskBardo => self.ask_bardo(window, cx),
            // From the Ask panel's step, the panel unfolds where it is.
            GuideEvent::PointerBack(conversation) if self.bardo.read(cx).ask_panel_is_open() => {
                self.bardo.update(cx, |bardo, _| {
                    bardo.unfold_ask_panel();
                    bardo.close_pointer();
                });
                self.guide_screen.update(cx, |screen, cx| {
                    screen.back_to_answer(conversation, window, cx);
                });
            }
            GuideEvent::PointerBack(conversation) => self.back_to_answer(conversation, window, cx),
            GuideEvent::PointerFollow(target) => self.show_pointer(target, window, cx),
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
            let from_guide = std::mem::take(&mut self.guide_over_editor);
            match &self.editor {
                Some((editor, _)) => editor.update(cx, |editor, cx| {
                    editor.hold_for_tour(cx);
                    // From the guide over it, the keyboard was in the
                    // guide's search box: the card gives it back here. On a
                    // later step the card has it, and keeps it.
                    if from_guide {
                        editor.focus(window, cx);
                    }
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
            TourPlace::VideoList => {
                self.pick(Destination::Videos, window, cx);
                self.projects
                    .update(cx, |projects, cx| projects.show_list(cx));
            }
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
            if place == Destination::Videos {
                // A tour of Videos walks the open video, under the list.
                self.projects
                    .update(cx, |projects, cx| projects.leave_list(cx));
            }
        }
    }

    /// Shows `place`; unlike a pick in the navigation, the Guide shows its
    /// screen rather than its menu.
    fn show(&mut self, place: Destination, window: &mut Window, cx: &mut Context<Self>) {
        if place == Destination::Guide {
            // A step may light something on the Guide: its pointer stays.
            self.bardo.update(cx, |bardo, _| bardo.leave_ask_panel());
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
                    .filter(|_| !self.projects.read(cx).lists_videos())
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
        let video = self.projects.read(cx).open_video();
        self.guide_screen
            .update(cx, |screen, cx| screen.set_asked_from(place, video, cx));
    }

    /// The menu's *Ask Bardo…* or Ctrl+F1: the Ask panel over the screen
    /// on display (#423), the keyboard in its field. Over the editor the
    /// Guide opens on top of it, and on the Guide its own field takes the
    /// keyboard.
    fn ask_bardo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ground = if self.editor.is_some() {
            AskGround::Editor
        } else if self.screen == Destination::Guide {
            AskGround::Guide
        } else {
            AskGround::Screen
        };
        // Asked again while folded: the whole panel, with its field.
        let opened = self.bardo.update(cx, |bardo, _| {
            bardo.unfold_ask_panel();
            bardo.open_ask_panel(ground)
        });
        if !opened {
            self.open_guide(window, cx);
        }
        self.panel_follows_place(cx);
        self.guide_screen
            .update(cx, |screen, cx| screen.ask_bardo(window, cx));
        cx.notify();
    }

    /// The place asked from is the screen under the Ask panel, whatever
    /// the user moved to since it opened.
    fn panel_follows_place(&mut self, cx: &mut Context<Self>) {
        if !self.bardo.read(cx).ask_panel_is_open() {
            return;
        }
        let place = self.place(cx);
        let video = self.projects.read(cx).open_video();
        self.guide_screen
            .update(cx, |screen, cx| screen.set_asked_from(place, video, cx));
    }

    /// The Ask panel's close button or Esc: the panel goes, with the
    /// pointer of the step it followed.
    fn close_ask_panel(&mut self, cx: &mut Context<Self>) {
        self.bardo.update(cx, |bardo, cx| {
            bardo.close_ask_panel();
            cx.notify();
        });
        cx.notify();
    }

    /// *Show me* from the Ask panel: the panel follows the step and folds,
    /// and the step's pointer shows.
    fn follow_panel_step(
        &mut self,
        conversation: HelpConversationId,
        turn: usize,
        step: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Ok(page) = self.bardo.read(cx).help_page(conversation) else {
            return;
        };
        let pointed = page
            .turns
            .get(turn)
            .and_then(|shown| shown.steps.get(step))
            .and_then(|shown| shown.pointer)
            .map(|pointer| (pointer.place, pointer.anchor));
        let moved = self.panel_step(cx, |bardo, state, missed| {
            bardo.follow_panel_step(&page, turn, step, state, missed)
        });
        self.panel_moved(moved, pointed, window, cx);
    }

    /// The Ask panel's *Next step*.
    fn next_panel_step(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(AskPanelView::Open(Some(following)) | AskPanelView::Folded(following)) =
            self.bardo.read(cx).ask_panel(WindowClass::Wide)
        else {
            return;
        };
        let Ok(page) = self.bardo.read(cx).help_page(following.conversation) else {
            return;
        };
        let pointed = page
            .turns
            .get(following.turn)
            .and_then(|shown| shown.steps.get(following.step + 1))
            .and_then(|shown| shown.pointer)
            .map(|pointer| (pointer.place, pointer.anchor));
        let moved = self.panel_step(cx, |bardo, state, missed| {
            bardo.next_panel_step(&page, state, missed)
        });
        self.panel_moved(moved, pointed, window, cx);
    }

    /// Runs a step of the Ask panel against where the user is.
    fn panel_step(
        &mut self,
        cx: &mut Context<Self>,
        step: impl FnOnce(
            &mut Bardo,
            bardo_app::PlaceState,
            bool,
        ) -> Result<Option<PointerMove>, bardo_app::PointerError>,
    ) -> Option<PointerMove> {
        let missed_open = self.editor.is_none() && self.missed.read(cx).is_open();
        let video_open = self.projects.read(cx).current_stage().is_some();
        self.bardo.update(cx, |bardo, cx| {
            let state = bardo.place_state(video_open).ok()?;
            let moved = step(bardo, state, missed_open);
            cx.notify();
            moved.ok().flatten()
        })
    }

    fn panel_moved(
        &mut self,
        moved: Option<PointerMove>,
        pointed: Option<(CatalogPlace, Option<TourAnchor>)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match pointed {
            Some((place, anchor)) => self.pointer_moved(moved, place, anchor, window, cx),
            None => cx.notify(),
        }
    }

    /// Ctrl+F1, from any screen but the editor, whose keys are its own;
    /// on the Guide over the editor, its field takes the keyboard.
    /// Not while the missed posts list holds the window; a running tour
    /// closes as Esc closes it, so *Resume tour* goes back to it.
    fn on_ask_bardo(&mut self, _: &AskBardo, window: &mut Window, cx: &mut Context<Self>) {
        self.palette.update(cx, |palette, cx| palette.dismiss(cx));
        let missed_open = self.editor.is_none() && self.missed.read(cx).is_open();
        if missed_open || self.editor.is_some() && !self.guide_over_editor {
            return;
        }
        self.leave_tour(window, cx);
        self.guide.update(cx, |guide, cx| guide.close_cards(cx));
        self.ask_bardo(window, cx);
    }

    /// Closes the running tour as Esc closes it, for what opens in its
    /// place: *Resume tour* goes back to it.
    fn leave_tour(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.bardo.read(cx).tour_step(false).is_some() {
            self.guide_event(GuideEvent::Close, window, cx);
        }
    }

    /// Whether *Search or go to…* may open: not while the missed posts
    /// list or a tour holds the window.
    fn palette_offered(&self, cx: &App) -> bool {
        let missed_open = self.editor.is_none() && self.missed.read(cx).is_open();
        !missed_open && self.bardo.read(cx).tour_step(missed_open).is_none()
    }

    /// Ctrl+K or the title bar's field: the command palette (#407), from
    /// where the user is; open already, it closes.
    fn toggle_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.palette.read(cx).is_open() && !self.palette_offered(cx) {
            return;
        }
        let over_editor = self.editor.is_some() && !self.guide_over_editor;
        let projects = self.projects.read(cx);
        // A video counts as open until Videos goes back to its list,
        // whatever screen is over it, and in the editor, which works on it.
        let video = projects
            .open_video()
            .filter(|_| self.editor.is_some() || !projects.lists_videos());
        let place = Where {
            place: if over_editor {
                Some(GuidePlace::Stage(Stage::Edit))
            } else if self.editor.is_some() || self.screen == Destination::Guide {
                Some(GuidePlace::Screen(Destination::Guide))
            } else {
                self.place(cx)
            },
            video,
            stages: match video {
                Some(_) => projects.stages_offered(cx),
                None => Vec::new(),
            },
            over_editor: self.editor.is_some(),
        };
        self.guide.update(cx, |guide, cx| guide.close_cards(cx));
        if !self.palette.read(cx).is_open() {
            // Searching answers a question about a change of project with
            // *Keep editing*.
            self.to_leave = None;
            // What the Guide draws over everything gives way: a pointer
            // closes as on any press, and searching answers the welcome
            // tour's offer with "Not now" (the help menu still starts it).
            self.bardo.update(cx, |bardo, _| {
                bardo.close_pointer();
                if bardo.tour_offer() {
                    bardo.decline_tour_offer(false);
                }
            });
            // So do the title bar's own panels: they would stay behind the
            // list, under a keyboard that left them.
            self.switcher
                .update(cx, |switcher, cx| switcher.put_away(window, cx));
            self.appearance
                .update(cx, |button, cx| button.put_away(window, cx));
        }
        self.palette
            .update(cx, |palette, cx| palette.toggle(place, window, cx));
    }

    fn on_open_palette(&mut self, _: &OpenPalette, window: &mut Window, cx: &mut Context<Self>) {
        self.toggle_palette(window, cx);
    }

    /// What the command palette asks of the window.
    fn palette_event(&mut self, event: PaletteEvent, window: &mut Window, cx: &mut Context<Self>) {
        let target = match event {
            PaletteEvent::Asked => return self.toggle_palette(window, cx),
            PaletteEvent::Run(target) => target,
        };
        match target {
            // As F1, which leaves the editor open under the Guide.
            CommandTarget::Place(GuidePlace::Screen(Destination::Guide)) => {
                self.open_guide(window, cx);
            }
            CommandTarget::Place(place) => {
                self.bardo.update(cx, |bardo, _| bardo.close_pointer());
                self.go(place, window, cx);
            }
            CommandTarget::Entry(entry) => {
                self.bardo.update(cx, |bardo, _| bardo.close_pointer());
                let place = self.last_tab(entry);
                let ideas = self.opens_ideas(place);
                self.go(GuidePlace::Screen(place), window, cx);
                if ideas {
                    self.themes
                        .update(cx, |themes, cx| themes.show_waiting(window, cx));
                }
            }
            CommandTarget::Video(video) => {
                self.bardo.update(cx, |bardo, _| bardo.close_pointer());
                self.close_update_notes(cx);
                // The editor works on it: back to it, from the Guide over
                // it. On another video, it closes as for any place.
                match &self.editor {
                    Some((editor, _)) if editor.read(cx).project() == Some(video) => {
                        self.back_to_editor(window, cx);
                    }
                    _ => {
                        self.close_editor(window, cx);
                        self.open_video(video, None, window, cx);
                    }
                }
            }
            // The editor is closed here: no idea is offered over it.
            CommandTarget::Idea(idea) => {
                self.bardo.update(cx, |bardo, _| bardo.close_pointer());
                self.go(GuidePlace::Screen(Destination::Themes), window, cx);
                self.themes
                    .update(cx, |themes, cx| themes.show_idea(idea, window, cx));
            }
            // The editor is closed here: no project is offered over it.
            // The switcher opens it, and says so where it cannot.
            CommandTarget::Project(_) | CommandTarget::NoProject => {
                let switcher = self.switcher.clone();
                window.defer(cx, move |window, cx| {
                    switcher.update(cx, |switcher, cx| match target {
                        CommandTarget::Project(id) => switcher.switch(id, window, cx),
                        _ => switcher.open_loose(window, cx),
                    })
                });
            }
            CommandTarget::AppearancePanel => self
                .appearance
                .update(cx, |button, cx| button.open_panel(window, cx)),
            CommandTarget::Ask(question) => {
                self.ask_bardo(window, cx);
                self.guide_screen
                    .update(cx, |screen, cx| screen.type_question(&question, window, cx));
            }
            CommandTarget::Guide { page, section } => {
                self.guide.update(cx, |guide, cx| guide.close_cards(cx));
                self.bardo.update(cx, |bardo, _| bardo.leave_ask_panel());
                self.remember_guide_origin(cx);
                self.guide_screen
                    .update(cx, |screen, cx| screen.open(&page, section.as_deref(), cx));
                if self.editor.is_some() {
                    self.cover_editor(cx);
                } else {
                    self.screen = Destination::Guide;
                }
            }
            // The palette runs these itself.
            CommandTarget::Screen(_)
            | CommandTarget::Style(_)
            | CommandTarget::Mode(_)
            | CommandTarget::Theme(_)
            | CommandTarget::Accent(_)
            | CommandTarget::Density(_)
            | CommandTarget::Size(_) => {}
        }
        cx.notify();
    }

    /// An answer's step card's *Back to the answer*: the Guide again, at
    /// the conversation's page.
    fn back_to_answer(
        &mut self,
        conversation: HelpConversationId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_guide(window, cx);
        self.guide_screen.update(cx, |screen, cx| {
            screen.back_to_answer(conversation, window, cx)
        });
    }

    fn open_guide(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.to_leave = None;
        // F1 leaves the place a pointer named; the Guide takes over from
        // the Ask panel, on the same conversation.
        self.bardo.update(cx, |bardo, _| {
            bardo.close_pointer();
            bardo.close_ask_panel();
        });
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
        self.palette.update(cx, |palette, cx| palette.dismiss(cx));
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

    /// A screen's help button: opens or closes the help menu, with what
    /// the screen says of itself and the tours of what is on screen.
    fn toggle_help(&mut self, lines: Vec<crate::parts::HelpLine>, cx: &mut Context<Self>) {
        let asked = crate::guide::HelpMenu {
            lines,
            screen_tour: self.screen_tour(cx),
            stage_tour: self.stage_tour(cx),
            panel_tour: self.panel_tour(cx),
        };
        self.guide
            .update(cx, |guide, cx| guide.toggle_menu(asked, cx));
    }

    /// The tour the Jobs panel offers while it is open with jobs to show.
    fn panel_tour(&self, cx: &App) -> Option<ScreenTour> {
        if !self.jobs_open {
            return None;
        }
        let has_content = self.jobs.read(cx).has_content();
        self.bardo
            .read(cx)
            .place_tour(TourPlace::Screen(Destination::Jobs), has_content)
    }

    /// What the bars of every screen say this frame: the help button's
    /// name, its label while the tour of the stage or the screen on
    /// display is new, and the names of what holds the tabs and the facts
    /// a line has no room for.
    fn bars(&self, cx: &App) -> layout::Bars {
        let bardo = self.bardo.read(cx);
        let stage_tour = self.stage_tour(cx);
        let screen_tour = self.screen_tour(cx);
        // The label names a tour that is new: the stage's, which Shift+F1
        // starts, else the screen's.
        let help_label = match (stage_tour, screen_tour) {
            (Some(tour), _) if tour.new => Some(tr(bardo, Text::TourThisStage)),
            (_, Some(tour)) if tour.new => Some(tr(bardo, Text::TourThisScreen)),
            _ => None,
        };
        layout::Bars {
            help: tr(bardo, Text::HelpButton),
            help_label,
            help_open: self.guide.read(cx).is_menu_open(),
            tabs_more: tr(bardo, Text::TabsMore),
            facts_more: tr(bardo, Text::HeaderFactsMore),
            attention: layout::AttentionWords {
                count: tr(bardo, Text::AttentionCount),
                see_all: tr(bardo, Text::AttentionSeeAll),
                details: tr(bardo, Text::Details),
                fold: tr(bardo, Text::AttentionFold),
            },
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
            Destination::Highlights => self.highlights.read(cx).has_content(),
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
        self.palette.update(cx, |palette, cx| palette.dismiss(cx));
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

    #[cfg(test)]
    pub(crate) fn sources(&self) -> &Entity<HighlightsScreen> {
        &self.highlights
    }

    #[cfg(test)]
    pub(crate) fn niches(&self) -> &Entity<ResearchScreen> {
        &self.research
    }

    /// The screen of the videos, for a test of what a tour shows on it.
    #[cfg(test)]
    pub(crate) fn videos(&self) -> &Entity<ProjectsScreen> {
        &self.projects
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
        self.bardo.update(cx, |bardo, _| bardo.leave_ask_panel());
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
    /// holds the window.
    pub(crate) fn show_pointer(
        &mut self,
        target: PointerTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let missed_open = self.editor.is_none() && self.missed.read(cx).is_open();
        let video_open = self.projects.read(cx).current_stage().is_some();
        let moved = self.bardo.update(cx, |bardo, cx| {
            let state = bardo.place_state(video_open).ok()?;
            let moved = bardo.show_pointer(target, state, missed_open);
            cx.notify();
            moved.ok()
        });
        self.pointer_moved(moved, target.place, Some(target.anchor), window, cx);
    }

    /// An answer's *Show me* (#422): its pointer, with the step's text and
    /// *Back to the answer* on the card.
    fn show_help_step(
        &mut self,
        pointer: HelpPointer,
        text: &str,
        conversation: HelpConversationId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let missed_open = self.editor.is_none() && self.missed.read(cx).is_open();
        let video_open = self.projects.read(cx).current_stage().is_some();
        let moved = self.bardo.update(cx, |bardo, cx| {
            let state = bardo.place_state(video_open).ok()?;
            let moved = bardo.show_help_step(pointer, text, conversation, state, missed_open);
            cx.notify();
            moved.ok()
        });
        self.pointer_moved(moved, pointer.place, pointer.anchor, window, cx);
    }

    /// Opens the place a pointer named, once it is on.
    fn pointer_moved(
        &mut self,
        moved: Option<PointerMove>,
        place: CatalogPlace,
        anchor: Option<TourAnchor>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(moved) = moved else {
            return;
        };
        self.guide.update(cx, |guide, cx| guide.close_cards(cx));
        match moved {
            PointerMove::Open(place) => self.go(place, window, cx),
            // The title bar's switcher and the navigation are not drawn over
            // the editor: it closes, as a link to another place closes it.
            PointerMove::Stay if place == CatalogPlace::EveryScreen && self.editor.is_some() => {
                self.close_editor(window, cx)
            }
            PointerMove::Stay => {}
        }
        // It may have brought back the steps of the first use (#902).
        if self.screen == Destination::Overview {
            self.overview.update(cx, |overview, cx| overview.reload(cx));
        }
        // Most of what a pointer lights on Videos is on the open video,
        // under the list; the rest is over the list.
        if place != CatalogPlace::EveryScreen && self.screen == Destination::Videos {
            let listed = anchor.is_some_and(TourAnchor::on_the_video_list);
            self.projects.update(cx, |projects, cx| match listed {
                true => projects.show_list(cx),
                false => projects.leave_list(cx),
            });
        }
        cx.notify();
    }

    /// The welcome tour's offer belongs to the place it was made on:
    /// opening another one answers it with *Not now* (#869).
    ///
    /// The steps of the first use hold the tour and the import themselves
    /// (#902): neither is offered beside them, nor once they are gone. A
    /// file the installer was given still is.
    fn settle_offers(&mut self, cx: &mut Context<Self>) {
        if self.screen == Destination::Overview && self.overview.read(cx).shows_steps() {
            self.offered_on = None;
            self.bardo.update(cx, |bardo, _| {
                if bardo.tour_offer() {
                    bardo.decline_tour_offer(false);
                }
                if bardo
                    .settings_offer()
                    .is_some_and(|offer| offer.file.is_none())
                {
                    bardo.take_settings_offer();
                }
            });
            return;
        }
        // Behind a bar it is not on screen yet, so no place answers it.
        let bardo = self.bardo.read(cx);
        if !bardo.tour_offer() || bardo.bar_over_screens() {
            self.offered_on = None;
        } else if *self.offered_on.get_or_insert(self.screen) != self.screen {
            self.offered_on = None;
            self.bardo
                .update(cx, |bardo, _| bardo.decline_tour_offer(false));
        }
    }

    /// Begins what an empty place's button asks for (#869).
    fn begin(&mut self, what: Begin, window: &mut Window, cx: &mut Context<Self>) {
        match what {
            Begin::Channel => {
                self.go(GuidePlace::Screen(Destination::Channels), window, cx);
                self.channels
                    .update(cx, |channels, cx| channels.begin_new(window, cx));
            }
            Begin::Project => self
                .switcher
                .update(cx, |switcher, cx| switcher.show(window, cx)),
            Begin::Import => self.import_settings(window, cx),
        }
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
            GuidePlace::Screen(place) => {
                self.show(place, window, cx);
                if place == Destination::Settings {
                    self.settings
                        .update(cx, |settings, cx| settings.open_list(window, cx));
                }
                if place == Destination::Videos {
                    // The screen itself is the list of videos (#400).
                    self.projects
                        .update(cx, |projects, cx| projects.show_list(cx));
                }
            }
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

    /// The button beside a refusal: the place that solves it, at the
    /// provider's row when it lacks a key.
    fn follow(&mut self, way: WayOut, window: &mut Window, cx: &mut Context<Self>) {
        let (channel, narrator) = self.spoken_of(cx);
        self.go(way.place(), window, cx);
        match way {
            WayOut::Key(provider) => self.settings.update(cx, |settings, cx| {
                settings.open_key_row(provider, true, window, cx);
            }),
            WayOut::About => self
                .settings
                .update(cx, |settings, cx| settings.seek_privacy(window, cx)),
            WayOut::Accounts => {
                if let Some(channel) = channel {
                    self.accounts
                        .update(cx, |accounts, cx| accounts.show(channel, window, cx));
                }
                self.accounts
                    .update(cx, |accounts, cx| accounts.focus_accounts(window, cx));
            }
            WayOut::Channels => {
                if let Some(channel) = channel {
                    self.channels
                        .update(cx, |channels, cx| channels.show(channel, window, cx));
                }
            }
            WayOut::Narrators => {
                if let Some(narrator) = narrator {
                    self.personas.update(cx, |personas, cx| {
                        personas.show_listed(narrator, window, cx)
                    });
                }
            }
            _ => {}
        }
    }

    /// The channel and the narrator the screen on display is about.
    fn spoken_of(&self, cx: &App) -> (Option<ChannelId>, Option<PersonaId>) {
        match self.screen {
            Destination::Videos => self.projects.read(cx).who_makes_it(),
            Destination::Performance => (self.performance.read(cx).channel(), None),
            _ => (None, None),
        }
    }

    fn open_editor(
        &mut self,
        project: VideoProjectId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The Ask panel is not offered over the editor; a step that opened
        // it keeps its pointer.
        self.bardo.update(cx, |bardo, _| bardo.leave_ask_panel());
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
                    EditorEvent::OpenScene(scene) => {
                        let scene = *scene;
                        this.close_editor(window, cx);
                        this.pick(Destination::Videos, window, cx);
                        this.projects.update(cx, |projects, cx| {
                            projects.show_project(project, window, cx);
                            projects.show_scene(scene, window, cx)
                        });
                    }
                    EditorEvent::OpenMusic => {
                        this.close_editor(window, cx);
                        this.pick(Destination::Videos, window, cx);
                        this.projects.update(cx, |projects, cx| {
                            projects.show_project(project, window, cx);
                            projects.show_music(window, cx)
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

    /// The place an entry of the navigation leads to: the tab last shown
    /// under it, or its first. Ideas opens on the ideas while any waits,
    /// which is what its count says (#1020).
    fn last_tab(&self, entry: NavEntry) -> Destination {
        match entry {
            NavEntry::Ideas if self.screen.entry() == Some(entry) => self.screen,
            NavEntry::Ideas if self.counts.ideas > 0 => Destination::Themes,
            NavEntry::Ideas => self.ideas_tab,
            NavEntry::ChannelsAndAccounts => self.channels_tab,
            entry => entry.places()[0],
        }
    }

    fn navigation(&self, cx: &mut Context<Self>) -> Navigation {
        let shell = cx.entity().downgrade();
        let bardo = self.bardo.read(cx);
        let last = |entry| self.last_tab(entry);
        let mut navigation = Navigation::new(bardo, self.screen, last, move |place, window, cx| {
            let _ = shell.update(cx, |shell, cx| shell.pick_in_navigation(place, window, cx));
        });
        // The counts stand beside the entries the Overview's lists open.
        let counts = [
            (NavEntry::Ideas, self.counts.ideas, Text::NavIdeasCount),
            (NavEntry::Videos, self.counts.videos, Text::NavVideosCount),
        ];
        for (entry, count, line) in counts {
            let home = entry.places()[0];
            let line = SharedString::from(bardo.text_with(line, &[("n", &count.to_string())]));
            if let Some(item) = navigation
                .groups
                .iter_mut()
                .flat_map(|group| group.places.iter_mut())
                .find(|item| item.home == home)
            {
                item.counted(count, line);
            }
        }
        navigation.jobs_open = self.jobs_open;
        navigation.scroll = self.nav_scroll.clone();
        navigation.open_row = Rc::clone(&self.nav_open_row);
        navigation.jobs = self.jobs.read(cx).active();
        navigation.jobs_line = jobs_line(bardo, navigation.jobs);
        if let Some(spend) = &self.spend {
            navigation.spent = Some(SharedString::from(bardo.money(spend.total)));
            navigation.budgets = spend.budget_percent.map(|percent| BudgetMeter {
                // Budgets that warn or are reached put a mark beside
                // the amount; how far they stand is in the tooltip.
                tone: match spend.level() {
                    BudgetLevel::Reached => Some(Tone::Danger),
                    BudgetLevel::Warning => Some(Tone::Warning),
                    BudgetLevel::Under => None,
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
        // A source video plays only where it can be stopped.
        if self.screen != Destination::Highlights || self.editor.is_some() {
            self.highlights
                .update(cx, |highlights, cx| highlights.stop_playing(cx));
        }
        // The tour's anchors are recorded afresh as this frame prepaints.
        crate::tour::begin_frame(window, cx);
        // Who may be the primary action is settled a frame at a time (#397).
        kit::lead::begin_frame(window, cx);
        // Where the keyboard just moved the focus is brought in sight (#886),
        // and what an open panel covers takes no focus (#931). Keys go to
        // the root alone while nothing on screen has the keyboard (nothing
        // focused yet, or the focused button was on a screen that is gone),
        // which would miss the shell's F1: the shell takes it then.
        // Everything Bardo draws, popovers included, sits inside the shell;
        // a dialog opened through the kit's root (`open_dialog`,
        // `open_sheet`) would sit beside it and lose the keyboard to this.
        kit::reach::begin_frame(&self.focus, window, cx);
        // The screen about to be drawn offers its actions to the command
        // palette (#407).
        crate::command_palette::begin_frame();
        // The navigation, with the width its longest entry needs; the
        // editor covers it.
        let navigation = self.editor.is_none().then(|| self.navigation(cx));
        let room = layout::Room {
            window: crate::appearance::measure(window.viewport_size().width),
            height: crate::appearance::measure(window.viewport_size().height),
            jobs_open: self.jobs_open,
            nav: match &navigation {
                Some(navigation) => layout::navigation_width(navigation, window, cx),
                None => layout::Room::default().nav,
            },
            sidebar: self.bardo.read(cx).ui_sidebar(),
        };
        let over_editor = self.editor.is_some() && !self.guide_over_editor;
        self.appearance
            .update(cx, |button, cx| button.set_over_editor(over_editor, cx));
        self.palette
            .update(cx, |palette, cx| palette.set_over_editor(over_editor, cx));
        let covers = self.guide_over_editor;
        self.guide
            .update(cx, |guide, cx| guide.set_covers_editor(covers, cx));
        self.settle_offers(cx);
        // What a stage of a video plays is freed off the screen.
        if self.editor.is_some() || self.screen != Destination::Videos {
            self.projects
                .update(cx, |projects, cx| projects.rest_stage_video(window, cx));
        }
        // The screens draw after the shell, fitted to the window.
        layout::set_room(room, cx);
        // An inspector that lies over the collection (a narrow window) is
        // open while a tour or a pointer lights something in it, and put
        // away while it lights anything else.
        let (close, open, held) = {
            let bardo = self.bardo.read(cx);
            (
                tr(bardo, Text::InspectorClose),
                tr(bardo, Text::InspectorOpen),
                bardo.lit_anchor().map(bardo_app::TourAnchor::in_inspector),
            )
        };
        layout::set_inspector_over(close, open, held, cx);
        // A navigation collapsed to a menu button opens its column while
        // a tour or a pointer lights one of its places.
        let (open, close, lit) = {
            let bardo = self.bardo.read(cx);
            let lit = bardo
                .tour_step(false)
                .and_then(|step| step.anchor)
                .or_else(|| bardo.pointer().and_then(|pointer| pointer.anchor));
            (
                tr(bardo, Text::NavigationOpen),
                tr(bardo, Text::NavigationClose),
                matches!(
                    lit,
                    Some(bardo_app::TourAnchor::NavGroup(_) | bardo_app::TourAnchor::NavPlace(_))
                ),
            )
        };
        layout::set_navigation_menu(open, close, lit, cx);
        let bars = self.bars(cx);
        layout::set_bars(bars, cx);
        // The jobs line, while the window has the room for it; in a
        // narrower one the navigation's Jobs entry says the same.
        let jobs_line = room.class().navigation_whole().then(|| {
            let bardo = self.bardo.read(cx);
            let jobs = self.jobs.read(cx).active();
            title_bar::JobsLine {
                line: jobs_line(bardo, jobs),
                name: tr(bardo, Text::DestinationName(Destination::Jobs)),
                working: jobs > 0,
                open: self.jobs_open,
                on_click: std::rc::Rc::new(cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.leave_tour(window, cx);
                    this.pick(Destination::Jobs, window, cx);
                })),
            }
        });
        let (colors, content) = match &self.editor {
            Some(_) if self.guide_over_editor => (
                title_bar::Colors::interface(cx),
                self.render_guide_over_editor(cx),
            ),
            Some((editor, _)) => (
                title_bar::Colors::editor(cx),
                self.render_editor(editor, window),
            ),
            None => {
                let navigation = navigation
                    .unwrap_or_else(|| self.navigation(cx))
                    .held(&layout::navigation_stops(cx), window);
                (
                    title_bar::Colors::interface(cx),
                    self.render_screens(navigation, cx),
                )
            }
        };
        // The Ask panel over the screens (#423): not over the editor, the
        // missed posts or a tour.
        let class = WindowClass::of(crate::appearance::measure(window.viewport_size().width));
        let panel = {
            let bardo = self.bardo.read(cx);
            (self.editor.is_none()
                && self.screen != Destination::Guide
                && !self.missed.read(cx).is_open()
                && bardo.tour_step(false).is_none())
            .then(|| bardo.ask_panel(class))
            .flatten()
        };
        if panel.is_some() {
            self.panel_follows_place(cx);
        }
        let (open_panel, folded_bar) = match panel {
            Some(AskPanelView::Open(following)) => (
                Some(self.render_ask_panel(following, class, window, cx)),
                None,
            ),
            Some(AskPanelView::Folded(following)) => {
                (None, Some(self.render_folded_bar(&following, window, cx)))
            }
            None => (None, None),
        };
        let leaving = self.render_leaving(cx);
        // The command palette's list, under the title bar and over the rest.
        let palette_layer = self.palette.update(cx, |palette, cx| palette.layer(cx));
        // Over the editor itself, the Guide shows the editor's tours alone.
        let guide = self.guide.clone();
        let video = (self.screen == Destination::Videos)
            .then(|| self.projects.read(cx).open_video())
            .flatten();
        guide.update(cx, |guide, _| guide.over_video(video));
        // A copy built from source says so, as its data is its own.
        let dev = (bardo_storage::data_home() == bardo_storage::DataHome::Development)
            .then(|| tr(self.bardo.read(cx), Text::DevCopyChip));
        // The guide's layer covers the title bar too, so a tour can light
        // the project switcher there.
        kit::text_ground(v_flex())
            .relative()
            .size_full()
            .track_focus(&self.focus)
            .key_context(kit::SHELL_CONTEXT)
            .on_action(|_: &kit::NextStop, window, cx| kit::tab(false, window, cx))
            .on_action(|_: &kit::PreviousStop, window, cx| kit::tab(true, window, cx))
            .on_action(cx.listener(Self::on_open_guide))
            .on_action(cx.listener(Self::on_tour_this_screen))
            .on_action(cx.listener(Self::on_ask_bardo))
            .on_action(cx.listener(Self::on_open_palette))
            // Esc puts away the inspector that lies over the collection in
            // a narrow window, when nothing on screen holds the keyboard:
            // with the focus inside the screen, the screen's own body
            // takes the key first.
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key.as_str() == "escape"
                    && !event.keystroke.modifiers.modified()
                    && this.editor.is_none()
                    // The title bar's buttons are reached with the menu open.
                    && (layout::close_navigation_menu(cx)
                        || (this.focus.is_focused(window)
                            && layout::inspector_lies_over(cx)
                            && layout::close_inspector(cx)))
                {
                    cx.stop_propagation();
                }
            }))
            .child(
                // A press on the title bar is for what it holds: the open
                // palette, which does not cover it, closes first.
                div()
                    .flex_none()
                    .w_full()
                    .capture_any_mouse_down(cx.listener(|this, _, _, cx| {
                        this.palette.update(cx, |palette, cx| palette.dismiss(cx));
                    }))
                    .child(
                        TitleBar::new(self.bardo.read(cx), colors)
                            .dev(dev)
                            // The editor works on one video: switching waits until
                            // it closes.
                            .switcher(
                                self.editor
                                    .is_none()
                                    .then(|| self.switcher.clone().into_any_element()),
                            )
                            .search(self.palette.clone().into_any_element())
                            .appearance(self.appearance.clone().into_any_element())
                            .jobs(jobs_line),
                    ),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(content)
                    .children(open_panel)
                    .children(leaving),
            )
            .child(guide)
            .child(kit::reach::presses())
            // Over the pointer's dimming, so *Next step* stays in reach.
            .children(folded_bar)
            .children(palette_layer)
    }
}

impl Shell {
    /// The Ask panel at the window's side, over the screen, as wide as the
    /// interface style's inspector in a window of `class`.
    fn render_ask_panel(
        &mut self,
        following: Option<Following>,
        class: WindowClass,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = look(cx).tokens;
        let body = self
            .guide_screen
            .update(cx, |screen, cx| screen.panel(following, window, cx));
        let frame = div().absolute().top_0().right_0().bottom_0().p_2().child(
            kit::overlay(cx)
                .id("ask-panel-frame")
                .occlude()
                .h_full()
                .w(kit::scaled(t.columns.inspector_in(class)))
                .p(t.panel)
                // Esc in the empty field, or on the panel: it closes.
                .on_action(cx.listener(|this, _: &InputEscape, _, cx| {
                    this.close_ask_panel(cx);
                }))
                .child(body),
        );
        kit::lies_over("ask-panel", frame).into_any_element()
    }

    /// The Ask panel folded to a bar while a step is followed: the step's
    /// number and text, *Next step*, *Show the answer* and close, at the
    /// window's edge away from what the pointer lights. Its buttons act on
    /// the press: the pointer goes on any press, and the bar with it.
    fn render_folded_bar(
        &mut self,
        following: &Following,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = look(cx).tokens;
        let lit = self
            .bardo
            .read(cx)
            .lit_anchor()
            .and_then(|anchor| crate::tour::find(anchor, window, cx))
            .map(|tagged| {
                (
                    f32::from(tagged.visible.top()),
                    f32::from(tagged.visible.bottom()),
                )
            });
        let height = f32::from(window.viewport_size().height);
        let edge = folded_bar_edge(height, lit);
        let bardo = self.bardo.read(cx);
        let number = bardo.text_with(
            Text::AskPanelStep,
            &[
                ("number", &(following.step + 1).to_string()),
                ("steps", &following.steps.to_string()),
            ],
        );
        // A press acts at once: the pointer goes on any press, and the bar
        // may go with it before a click would land. Enter or Space on a
        // focused button acts as its click.
        type Act = fn(&mut Shell, &mut Window, &mut Context<Shell>);
        let pressed = |id: &'static str, button: AnyElement, act: Act| {
            div()
                .id(id)
                .flex_none()
                .on_mouse_down(
                    gpui_kit::MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        act(this, window, cx);
                        cx.stop_propagation();
                    }),
                )
                .child(button)
        };
        let keyed = |act: Act| {
            cx.listener(move |this, event: &ClickEvent, window, cx| {
                if event.is_keyboard() {
                    act(this, window, cx);
                }
            })
        };
        let next_step: Act = |this, window, cx| this.next_panel_step(window, cx);
        let show_answer: Act = |this, window, cx| {
            this.bardo.update(cx, |bardo, _| bardo.unfold_ask_panel());
            this.guide_screen
                .update(cx, |screen, cx| screen.focus_search(window, cx));
            cx.notify();
        };
        let close: Act = |this, _, cx| this.close_ask_panel(cx);
        let next = following.has_next().then(|| {
            pressed(
                "ask-bar-next-step",
                kit::button_with_icon(
                    "ask-bar-next-step-button",
                    IconName::ArrowRight,
                    tr(bardo, Text::AskPanelNextStep),
                    kit::Lead::NextStep,
                )
                .on_click(keyed(next_step))
                .into_any_element(),
                next_step,
            )
        });
        let show_answer = pressed(
            "ask-bar-show-answer",
            kit::button(
                "ask-bar-show-answer-button",
                tr(bardo, Text::AskPanelShowAnswer),
                kit::Rank::Secondary,
            )
            .on_click(keyed(show_answer))
            .into_any_element(),
            show_answer,
        );
        let close = pressed(
            "ask-bar-close",
            kit::icon_button(
                "ask-bar-close-button",
                IconName::Close,
                tr(bardo, Text::AskPanelClose),
                kit::Rank::Quiet,
            )
            .on_click(keyed(close))
            .into_any_element(),
            close,
        );
        let bar = kit::overlay(cx)
            .id("ask-panel-bar")
            .occlude()
            .min_w_0()
            .max_w(kit::scaled(t.columns.inspector * 2.))
            .p(t.panel * 0.75)
            .child(
                h_flex()
                    .gap_3()
                    .items_center()
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_caption()
                                    .font_semibold()
                                    .text_color(t.text2)
                                    .child(SharedString::from(number)),
                            )
                            .child(
                                div()
                                    .text_body()
                                    .truncate()
                                    .child(SharedString::from(following.text.clone())),
                            ),
                    )
                    .children(next)
                    .child(show_answer)
                    .child(close),
            );
        let row = h_flex()
            .absolute()
            .left_0()
            .right_0()
            .px_4()
            .justify_center();
        match edge {
            BarEdge::Top => row.top(crate::title_bar::height()).pt_2(),
            BarEdge::Bottom => row.bottom_0().pb_4(),
        }
        .child(kit::lies_over("ask-bar-lies", div().min_w_0().child(bar)))
        .into_any_element()
    }
}

impl Shell {
    /// The editor over the whole window, the jobs panel beside it when open
    /// (over it when the window is narrow).
    fn render_editor(&self, editor: &Entity<EditorScreen>, window: &Window) -> AnyElement {
        let room = layout::Room {
            window: crate::appearance::measure(window.viewport_size().width),
            height: crate::appearance::measure(window.viewport_size().height),
            jobs_open: self.jobs_open,
            ..layout::Room::default()
        };
        let jobs = self.jobs_open.then(|| self.jobs.clone().into_any_element());
        // The editor stays as it is at 100% at every interface size, its
        // menus with it (#408): it is drawn against a rem of 16 px. The
        // jobs panel beside it, and a dialog or a tooltip over it, follow
        // the window.
        let editor = kit::at_standard_size(editor.clone());
        let (area, beside) =
            layout::screen_area(editor.into_any_element(), jobs, room.jobs_over(0.));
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
        let back = kit::line_start(
            kit::button_with_icon(
                "guide-back-to-editor",
                IconName::ChevronLeft,
                tr(self.bardo.read(cx), Text::GuideBackToEditor),
                kit::Rank::Quiet,
            )
            .on_click(cx.listener(|this, _, window, cx| this.back_to_editor(window, cx))),
        );
        v_flex()
            .size_full()
            .bg(t.app)
            .child(
                h_flex()
                    .h(kit::scaled(40.))
                    .flex_none()
                    .px_4()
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

    /// The current screen in its arrangement, under the missed posts when any.
    fn render_screens(&mut self, navigation: Navigation, cx: &mut Context<Self>) -> AnyElement {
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
            Destination::Highlights => self.highlights.clone().into_any_element(),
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
        // over the screens, in every style.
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

/// The jobs as a line: "No jobs in progress", "2 jobs in progress".
fn jobs_line(bardo: &Bardo, jobs: usize) -> SharedString {
    match jobs {
        0 => tr(bardo, Text::StatusNoJobs),
        1 => tr(bardo, Text::StatusOneJob),
        n => SharedString::from(bardo.text_with(Text::StatusJobs, &[("n", &n.to_string())])),
    }
}

/// The look job's walk through the screens ([`crate::showcase`]), which
/// the headless one of [`crate::text_roles`] follows.
#[cfg(any(test, feature = "showcase"))]
impl Shell {
    pub(crate) fn bardo(&self) -> Entity<Bardo> {
        self.bardo.clone()
    }

    #[cfg(test)]
    pub(crate) fn ideas_channel(&self, cx: &App) -> Option<bardo_app::bardo_domain::ChannelId> {
        self.themes.read(cx).shown_channel()
    }

    #[cfg(test)]
    pub(crate) fn shown_screen(&self) -> Destination {
        self.screen
    }

    #[cfg(test)]
    pub(crate) fn new_channel_name(&self, cx: &App) -> String {
        self.channels.read(cx).name_of_new(cx)
    }

    #[cfg(test)]
    pub(crate) fn open_jobs(&mut self, cx: &mut Context<Self>) {
        self.jobs_open = true;
        cx.notify();
    }

    #[cfg(test)]
    pub(crate) fn settings_tab(&self, cx: &App) -> SettingsTab {
        self.settings.read(cx).tab()
    }

    #[cfg(test)]
    pub(crate) fn switcher_open(&self, cx: &App) -> bool {
        self.switcher.read(cx).is_open()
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

    /// The step of the tour on screen.
    #[cfg(test)]
    pub(crate) fn tour_step(&self, cx: &App) -> Option<bardo_app::TourStepView> {
        self.bardo.read(cx).tour_step(false)
    }

    /// Shows a question saved, on the Guide.
    #[cfg(test)]
    pub(crate) fn show_answer(
        &self,
        conversation: bardo_app::bardo_domain::HelpConversationId,
        cx: &mut App,
    ) {
        self.guide_screen
            .update(cx, |screen, cx| screen.open_answer(conversation, cx));
    }

    /// What is typed in the command palette, while it is open.
    #[cfg(test)]
    pub(crate) fn palette_typed(&self, cx: &App) -> Option<String> {
        self.palette.read(cx).typed(cx)
    }

    /// The name of the row Enter runs in the open palette.
    #[cfg(test)]
    pub(crate) fn palette_lit(&self, cx: &App) -> Option<String> {
        self.palette.read(cx).lit(cx).map(|row| row.label)
    }

    #[cfg(test)]
    pub(crate) fn palette_lit_is_paid(&self, cx: &App) -> Option<bool> {
        self.palette.read(cx).lit(cx).map(|row| row.paid)
    }

    /// Whether the search is open, and the jobs panel.
    #[cfg(test)]
    pub(crate) fn over_for_tests(&self, cx: &App) -> (bool, bool) {
        (self.palette.read(cx).is_open(), self.jobs_open)
    }

    #[cfg(test)]
    pub(crate) fn name_palette_rows_for_tests(&self, label: &str, cx: &mut Context<Self>) {
        self.palette
            .update(cx, |palette, cx| palette.name_rows(label, cx));
    }

    /// Presses a screen's help button.
    #[cfg(test)]
    pub(crate) fn press_help_for_tests(&mut self, cx: &mut Context<Self>) {
        self.toggle_help(Vec::new(), cx);
    }

    /// Whether the help menu is drawn.
    #[cfg(test)]
    pub(crate) fn help_menu_drawn_for_tests(&self, cx: &App) -> bool {
        self.guide.read(cx).menu_drawn_for_tests(cx)
    }

    /// Whether the editor is what the window shows, no Guide over it.
    #[cfg(test)]
    pub(crate) fn editor_shown_for_tests(&self) -> bool {
        self.editor.is_some() && !self.guide_over_editor
    }

    /// The interface size chosen.
    #[cfg(test)]
    pub(crate) fn size_for_tests(&self, cx: &App) -> bardo_app::bardo_domain::InterfaceSize {
        self.bardo.read(cx).ui_size()
    }

    #[cfg(test)]
    pub(crate) fn text_for_tests(&self, text: Text, cx: &App) -> String {
        self.bardo.read(cx).text(text).into_owned()
    }

    /// Opens the project switcher, or else the Appearance panel.
    #[cfg(test)]
    pub(crate) fn open_title_panel(
        &mut self,
        switcher: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if switcher {
            self.switcher.update(cx, |list, cx| list.show(window, cx));
        } else {
            self.appearance
                .update(cx, |button, cx| button.open_panel(window, cx));
        }
    }

    #[cfg(test)]
    pub(crate) fn appearance_open(&self, cx: &App) -> bool {
        self.appearance.read(cx).is_open()
    }

    /// A job moved, and Costs says so before Jobs does.
    #[cfg(test)]
    pub(crate) fn costs_follows_a_job_for_tests(&mut self, cx: &mut Context<Self>) {
        self.spend_revision = self.bardo.read(cx).jobs_revision().wrapping_add(1);
        self.overview
            .update(cx, |overview, _| overview.forget_for_tests());
        self.costs.update(cx, |_, cx| cx.notify());
    }

    #[cfg(test)]
    pub(crate) fn overview_has_content_for_tests(&self, cx: &App) -> bool {
        self.overview.read(cx).has_content()
    }

    #[cfg(test)]
    pub(crate) fn screen_for_tests(&self) -> Destination {
        self.screen
    }

    #[cfg(test)]
    pub(crate) fn highlights_for_tests(&self) -> Entity<HighlightsScreen> {
        self.highlights.clone()
    }

    #[cfg(test)]
    pub(crate) fn bardo_for_tests(&self) -> Entity<Bardo> {
        self.bardo.clone()
    }

    #[cfg(test)]
    pub(crate) fn guide_screen_for_tests(&self) -> Entity<GuideScreen> {
        self.guide_screen.clone()
    }

    #[cfg(test)]
    pub(crate) fn projects_for_tests(&self) -> Entity<ProjectsScreen> {
        self.projects.clone()
    }

    /// Whether the form of an account holds words not saved.
    #[cfg(test)]
    pub(crate) fn account_unsaved_for_tests(&self, cx: &App) -> bool {
        self.accounts.read(cx).unsaved_for_tests(cx)
    }

    #[cfg(test)]
    pub(crate) fn channels_for_tests(&self) -> Entity<ChannelsScreen> {
        self.channels.clone()
    }

    #[cfg(test)]
    pub(crate) fn personas_for_tests(&self) -> Entity<PersonasScreen> {
        self.personas.clone()
    }

    #[cfg(test)]
    pub(crate) fn templates_for_tests(&self) -> Entity<TemplatesScreen> {
        self.templates.clone()
    }

    #[cfg(test)]
    pub(crate) fn world_for_tests(&self) -> Entity<WorldScreen> {
        self.world.clone()
    }

    /// Where an entry of the navigation leads now.
    #[cfg(test)]
    pub(crate) fn leads_to_for_tests(&self, entry: NavEntry) -> Destination {
        self.last_tab(entry)
    }

    #[cfg(test)]
    pub(crate) fn press_place_for_tests(
        &mut self,
        place: Destination,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.pick_in_navigation(place, window, cx);
    }

    #[cfg(test)]
    pub(crate) fn count_ideas_for_tests(&mut self, ideas: usize) {
        self.counts.ideas = ideas;
    }

    #[cfg(test)]
    pub(crate) fn styles_for_tests(&self) -> Entity<StylesScreen> {
        self.styles.clone()
    }

    #[cfg(test)]
    pub(crate) fn themes_for_tests(&self) -> Entity<ThemesScreen> {
        self.themes.clone()
    }

    #[cfg(test)]
    pub(crate) fn research_for_tests(&self) -> Entity<ResearchScreen> {
        self.research.clone()
    }

    #[cfg(test)]
    pub(crate) fn settings_screen_for_tests(&self) -> Entity<SettingsScreen> {
        self.settings.clone()
    }

    /// The place of Settings on screen, and the row open in the project's
    /// keys.
    #[cfg(test)]
    pub(crate) fn project_row_for_tests(
        &self,
        cx: &App,
    ) -> (SettingsTab, Option<bardo_app::bardo_domain::Provider>) {
        let settings = self.settings.read(cx);
        let row = settings
            .project_keys_for_tests()
            .read(cx)
            .opened_for_tests();
        (settings.tab(), row)
    }

    /// The channel whose accounts are shown.
    #[cfg(test)]
    pub(crate) fn accounts_for_tests(&self) -> Entity<AccountsScreen> {
        self.accounts.clone()
    }

    #[cfg(test)]
    pub(crate) fn editor_for_tests(&self) -> Entity<EditorScreen> {
        self.editor.as_ref().expect("the editor is open").0.clone()
    }

    #[cfg(test)]
    pub(crate) fn open_editor_for_tests(
        &mut self,
        video: VideoProjectId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_editor(window, cx);
        self.open_editor(video, window, cx);
    }

    /// Has the open editor say `text` as why something did not happen.
    #[cfg(test)]
    pub(crate) fn say_in_editor_for_tests(&self, text: Text, cx: &mut Context<Self>) {
        let (editor, _) = self.editor.as_ref().expect("the editor is open");
        editor.update(cx, |editor, cx| editor.say_for_tests(text, cx));
    }

    /// Has the open editor read again, as when a job moves.
    #[cfg(test)]
    pub(crate) fn read_editor_for_tests(&self, cx: &mut Context<Self>) {
        let (editor, _) = self.editor.as_ref().expect("the editor is open");
        editor.update(cx, |editor, cx| editor.runs_moved(cx));
    }

    /// The places whose form holds words not saved.
    #[cfg(test)]
    pub(crate) fn typed_for_tests(&self, cx: &App) -> Vec<Destination> {
        (self.forms(cx).into_iter())
            .filter(|(_, form)| form.unsaved(cx))
            .map(|(place, _)| place)
            .collect()
    }

    #[cfg(test)]
    pub(crate) fn costs_for_tests(&self) -> Entity<CostsScreen> {
        self.costs.clone()
    }

    #[cfg(test)]
    pub(crate) fn jobs_for_tests(&self) -> Entity<JobsPanel> {
        self.jobs.clone()
    }

    #[cfg(test)]
    pub(crate) fn switcher_for_tests(&self) -> Entity<ProjectSwitcher> {
        self.switcher.clone()
    }

    #[cfg(test)]
    pub(crate) fn products_for_tests(&self) -> Entity<ProductsScreen> {
        self.products.clone()
    }

    /// How far down the forms of World, Templates and the others are.
    #[cfg(test)]
    pub(crate) fn form_scrolls_for_tests(&self, cx: &App) -> [(Destination, ScrollHandle); 7] {
        [
            (
                Destination::Channels,
                self.channels.read(cx).scroll_for_tests(),
            ),
            (
                Destination::Accounts,
                self.accounts.read(cx).form().read(cx).scroll(),
            ),
            (Destination::World, self.world.read(cx).scroll_for_tests()),
            (Destination::Styles, self.styles.read(cx).scroll_for_tests()),
            (
                Destination::Narrators,
                self.personas.read(cx).scroll_for_tests(),
            ),
            (
                Destination::Products,
                self.products.read(cx).scroll_for_tests(),
            ),
            (
                Destination::Templates,
                self.templates.read(cx).scroll_for_tests(),
            ),
        ]
    }

    /// The key row open in Settings, and the place shown there.
    #[cfg(test)]
    pub(crate) fn settings_for_tests(
        &self,
        cx: &App,
    ) -> (SettingsTab, Option<bardo_app::bardo_domain::Provider>) {
        self.settings.read(cx).shown_for_tests()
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
        self.bardo.update(cx, |bardo, _| bardo.close_ask_panel());
        self.appearance
            .update(cx, |button, cx| button.show(false, window, cx));
        self.palette.update(cx, |palette, cx| palette.put_away(cx));
        match place {
            bardo_app::ShowcasePlace::Place(place) => {
                // The Brief stage opened an ad project and Highlight a
                // highlight; the other stages show the project the walk
                // was on.
                if matches!(place, GuidePlace::Stage(stage)
                    if !matches!(stage, Stage::Brief | Stage::Highlight))
                {
                    self.projects.update(cx, |projects, cx| {
                        projects.leave_special_project(window, cx)
                    });
                }
                self.go(place, window, cx)
            }
            bardo_app::ShowcasePlace::Guide => {
                self.close_editor(window, cx);
                // The Ask panel's shot left a conversation on the Guide.
                self.guide_screen
                    .update(cx, |screen, cx| screen.open_at(None, window, cx));
                self.show(Destination::Guide, window, cx);
            }
            bardo_app::ShowcasePlace::AskPanel => {
                self.go(GuidePlace::Screen(Destination::Overview), window, cx);
                self.ask_bardo(window, cx);
                self.guide_screen
                    .update(cx, |screen, cx| screen.show_newest_question(window, cx));
            }
            bardo_app::ShowcasePlace::AppearancePanel => {
                self.go(GuidePlace::Screen(Destination::Overview), window, cx);
                self.appearance
                    .update(cx, |button, cx| button.show(true, window, cx));
            }
            bardo_app::ShowcasePlace::CommandPalette => {
                self.go(GuidePlace::Screen(Destination::Overview), window, cx);
                // The palette lists what the screen offered when it was
                // last drawn: the Overview is drawn first.
                let shell = cx.entity().downgrade();
                crate::command_palette::after_draw(window, move |window, cx| {
                    shell
                        .update(cx, |shell, cx| shell.toggle_palette(window, cx))
                        .ok();
                });
            }
        }
        cx.notify();
    }

    /// Whether a job still runs (the editor's proxies) or the render
    /// review is still measuring.
    #[cfg(feature = "showcase")]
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

/// What is open: a project, *No project*, or neither.
#[derive(Clone, Copy, PartialEq, Eq)]
struct OpenNow {
    project: Option<ProjectId>,
    loose: bool,
}

fn open_project_of(bardo: &Entity<Bardo>, cx: &App) -> OpenNow {
    let bardo = bardo.read(cx);
    let project = bardo.open_project().ok().flatten();
    OpenNow {
        project: project.map(|project| project.id),
        loose: bardo.loose_open(),
    }
}
