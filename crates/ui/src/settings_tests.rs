//! What each tab of Settings holds, and its typed numbers (#878), on a
//! real Bardo with nothing saved.

use std::sync::Arc;

use bardo_app::bardo_domain::{
    ApiKey, ExcerptLimit, KeyCheck, KeyCheckOutcome, KeyChecker, Network, ProfileId, ProjectDraft,
    ProjectId, Provider, SecretStore, SecretStoreError, SidebarMode, TourId, UiStyle, VideoFormat,
};
use bardo_app::{Bardo, Destination, KeyState, Providers, SettingsHit, SettingsTab, Text};
use gpui_kit::component::Root;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{AppContext as _, Entity, TestAppContext, VisualTestContext};

use super::SettingsScreen;
use super::checks::CheckNumber;
use crate::kit::tests::{take_groups, take_seekable};
use crate::{appearance, headless, kit, layout};

fn screen(
    cx: &mut TestAppContext,
) -> (
    Entity<SettingsScreen>,
    Entity<Bardo>,
    &mut VisualTestContext,
) {
    screen_over(headless::bardo(), cx)
}

fn screen_over(
    bardo: Bardo,
    cx: &mut TestAppContext,
) -> (
    Entity<SettingsScreen>,
    Entity<Bardo>,
    &mut VisualTestContext,
) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        appearance::init(UiStyle::Bancada, appearance::Choices::of(&bardo), cx);
    });
    let bardo = cx.new(|_| bardo);
    let of_screen = bardo.clone();
    // In the window's root, which is what moves the focus on Tab.
    let (root, cx) = cx.add_window_view(move |window, cx| {
        let screen = cx.new(|cx| SettingsScreen::new(of_screen, window, cx));
        Root::new(screen, window, cx)
    });
    let screen = root.read_with(cx, |root, _| {
        root.view().clone().downcast::<SettingsScreen>().unwrap()
    });
    (screen, bardo, cx)
}

/// The groups `tab` draws, with the guide links of each.
fn groups(
    tab: SettingsTab,
    screen: &Entity<SettingsScreen>,
    cx: &mut VisualTestContext,
) -> Vec<(String, usize)> {
    take_groups();
    screen.update(cx, |screen, cx| {
        screen.show_tab(tab, cx);
        cx.notify();
    });
    cx.run_until_parked();
    let groups = take_groups();
    assert!(!groups.is_empty(), "{tab:?} drew no group");
    groups
}

#[gpui_kit::test]
fn a_group_links_to_the_guide_once(cx: &mut TestAppContext) {
    let (screen, _, cx) = screen(cx);
    for tab in SettingsTab::ALL {
        // It says that no project is open.
        if tab == SettingsTab::Project {
            continue;
        }
        for (name, links) in groups(tab, &screen, cx) {
            assert!(links <= 1, "{tab:?}, {name:?}: {links} links to the guide");
        }
    }
}

#[gpui_kit::test]
fn the_checks_are_in_their_own_tab(cx: &mut TestAppContext) {
    let (screen, bardo, cx) = screen(cx);
    let checks = [
        Text::SettingsReuse,
        Text::SettingsExcerpts,
        Text::SettingsVariety,
        Text::SettingsPacing,
    ]
    .map(|text| bardo.read_with(cx, |bardo, _| bardo.text(text).into_owned()));
    let named = |groups: Vec<(String, usize)>| -> Vec<String> {
        groups.into_iter().map(|(name, _)| name).collect()
    };
    let mut in_checks = named(groups(SettingsTab::Checks, &screen, cx));
    in_checks.truncate(checks.len());
    assert_eq!(in_checks, checks);
    let in_dossier = named(groups(SettingsTab::Dossier, &screen, cx));
    assert!(
        checks.iter().all(|check| !in_dossier.contains(check)),
        "{in_dossier:?}"
    );
}

/// Types `text` in the field of `number` and presses Enter; returns what
/// the field shows then.
fn enter(
    number: CheckNumber,
    text: &str,
    screen: &Entity<SettingsScreen>,
    cx: &mut VisualTestContext,
) -> String {
    let input: Entity<InputState> =
        screen.read_with(cx, |screen, _| screen.checks.input(number).clone());
    input.update_in(cx, |input, window, cx| {
        input.set_value(text.to_owned(), window, cx);
        cx.emit(InputEvent::PressEnter {
            secondary: false,
            shift: false,
        });
    });
    cx.run_until_parked();
    input.read_with(cx, |input, _| input.value().to_string())
}

#[gpui_kit::test]
fn a_typed_number_becomes_the_nearest_the_check_takes(cx: &mut TestAppContext) {
    let (screen, bardo, cx) = screen(cx);
    for (number, typed, shown) in [
        (CheckNumber::Reuse, "42", "40"),
        (CheckNumber::Reuse, "300", "90"),
        (CheckNumber::Variety, "68", "70"),
        (CheckNumber::LookBack, " 7 ", "7"),
        (CheckNumber::Still(VideoFormat::Short), "1", "2"),
        (CheckNumber::Still(VideoFormat::Long), "18", "18"),
        (CheckNumber::Excerpt(ExcerptLimit::Commentary), "140", "150"),
        // No number: the saved one again.
        (CheckNumber::Still(VideoFormat::Long), "soon", "18"),
        (CheckNumber::LookBack, "", "7"),
        // Blank is no limit, for an excerpt.
        (CheckNumber::Excerpt(ExcerptLimit::Length), "", ""),
    ] {
        assert_eq!(
            enter(number, typed, &screen, cx),
            shown,
            "{number:?} from {typed:?}"
        );
    }
    bardo.read_with(cx, |bardo, _| {
        assert_eq!(bardo.reuse_threshold().percent(), 90);
        assert_eq!(bardo.still_limits().of(VideoFormat::Long).seconds(), 18);
        assert_eq!(bardo.excerpt_limits().get(ExcerptLimit::Length), None);
        assert_eq!(
            bardo.excerpt_limits().get(ExcerptLimit::Commentary),
            Some(150)
        );
    });
}

#[gpui_kit::test]
fn the_fields_follow_a_change_made_elsewhere(cx: &mut TestAppContext) {
    let (screen, bardo, cx) = screen(cx);
    bardo.update(cx, |bardo, cx| {
        bardo.set_reuse_threshold(65).unwrap();
        cx.notify();
    });
    cx.run_until_parked();
    let shown = screen.read_with(cx, |screen, cx| {
        screen
            .checks
            .input(CheckNumber::Reuse)
            .read(cx)
            .value()
            .to_string()
    });
    assert_eq!(shown, "65");
}

#[test]
fn every_place_has_an_icon_of_its_own() {
    let mut seen = std::collections::HashSet::new();
    for tab in SettingsTab::ALL {
        let path = gpui_kit::component::IconNamed::path(super::places::icon(tab));
        let drawn = gpui_kit::AssetSource::load(&crate::icons::BardoAssets, &path);
        assert!(matches!(drawn, Ok(Some(_))), "{tab:?}: no {path}");
        assert!(seen.insert(path), "{tab:?}");
    }
}

/// The window `width` px wide, as the shell tells the arrangements.
fn window(width: f32, cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        layout::set_room(
            layout::Room {
                window: width,
                height: 780.,
                jobs_open: false,
                nav: 204.,
                sidebar: SidebarMode::Automatic,
            },
            cx,
        );
    });
    cx.simulate_resize(gpui_kit::size(kit::fixed(width), kit::fixed(780.)));
    cx.run_until_parked();
}

/// What a place draws that the search leaves out on purpose: a name that
/// is there twice, which its group or its row answers for, and a heading
/// over options that each have their own.
const LEFT_OUT: [Text; 13] = [
    Text::ClaudeSwitchesLabel,
    Text::SettingsReuseThreshold,
    Text::SettingsVarietyThreshold,
    Text::FormGroupRoom,
    Text::FormGroupScenesChat,
    Text::SettingsStorageTab,
    Text::WorkGroupWriting,
    Text::WorkGroupResearch,
    Text::WorkGroupPictures,
    Text::WorkGroupRecordings,
    Text::WorkGroupRoutes,
    Text::BanksKeyLabel,
    // Only where a Blender is installed, and found by its group's name.
    Text::BlenderChoice,
];

#[gpui_kit::test]
fn the_search_knows_every_option_a_place_draws(cx: &mut TestAppContext) {
    let (screen, bardo, cx) = screen(cx);
    let (listed, left_out) = bardo.read_with(cx, |bardo, _| {
        // A network's app answers for its two fields.
        let apps = Network::sign_in_networks()
            .flat_map(|network| [Text::ClientId(network), Text::ClientSecret(network)]);
        let left_out: Vec<String> = LEFT_OUT
            .into_iter()
            .chain(apps)
            .map(|text| bardo.text(text).into_owned())
            .collect();
        (bardo.settings_options(), left_out)
    });
    let mut wrong = Vec::new();
    for tab in SettingsTab::ALL
        .into_iter()
        .filter(|tab| *tab != SettingsTab::Project)
    {
        take_seekable();
        screen.update(cx, |screen, cx| screen.show_tab(tab, cx));
        cx.run_until_parked();
        let drawn = take_seekable();
        let browsers: Vec<String> = bardo.read_with(cx, |bardo, _| {
            let tested = bardo.film_room().tested();
            let tested = tested.iter().flatten();
            tested.map(|browser| browser.program.name.clone()).collect()
        });
        let listed: Vec<&String> = listed
            .iter()
            .filter(|option| option.tab == tab)
            .map(|option| &option.name)
            .collect();
        for name in &drawn {
            // The browsers of this computer.
            if browsers.contains(name) {
                continue;
            }
            if !listed.contains(&name) && !left_out.contains(name) {
                wrong.push(format!("{tab:?} draws {name:?}, which is not found"));
            }
        }
        for name in listed {
            if !drawn.contains(name) {
                wrong.push(format!("{tab:?} has no {name:?} to lead to"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[gpui_kit::test]
fn a_result_opens_its_place_at_the_option(cx: &mut TestAppContext) {
    let (screen, bardo, cx) = screen(cx);
    for width in [1260., 640.] {
        window(width, cx);
        for (tab, option) in [
            (SettingsTab::Appearance, Text::AppearanceChatPlacement),
            (SettingsTab::Work, Text::GoogleRouteLabel),
            (SettingsTab::Keys, Text::ProviderName(Provider::Firecrawl)),
        ] {
            let option = bardo.read_with(cx, |bardo, _| bardo.text(option).into_owned());
            screen.update_in(cx, |screen, window, cx| {
                screen.follow_hit(
                    SettingsHit {
                        tab,
                        option: Some(option.clone()),
                    },
                    window,
                    cx,
                );
            });
            cx.run_until_parked();
            // Drawn again where the scroll went.
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
            assert_eq!(screen.read_with(cx, |screen, _| screen.tab()), tab);
            let ring = cx
                .debug_bounds("sought")
                .unwrap_or_else(|| panic!("{option:?} has no ring at {width} px"));
            assert!(
                ring.top() >= kit::fixed(0.) && ring.top() < kit::fixed(780.),
                "{option:?} is out of view at {width} px: {ring:?}"
            );
        }
        // Then it lets go.
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(3));
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        assert!(cx.debug_bounds("sought").is_none());
    }
}

/// What the narrow window shows: the place, or `None` for the list.
fn place_open(screen: &Entity<SettingsScreen>, cx: &mut VisualTestContext) -> Option<SettingsTab> {
    screen.read_with(cx, |screen, cx| {
        (!screen.lists_places(cx)).then(|| screen.tab())
    })
}

#[gpui_kit::test]
fn the_keyboard_alone_goes_from_the_list_to_a_place_and_back(cx: &mut TestAppContext) {
    let (screen, _, cx) = screen(cx);
    window(640., cx);
    screen.update_in(cx, |screen, window, cx| {
        screen.show_tab(SettingsTab::Appearance, cx);
        screen.open_list(window, cx);
    });
    cx.run_until_parked();
    assert_eq!(place_open(&screen, cx), None);

    cx.simulate_keystrokes("down down down");
    assert_eq!(place_open(&screen, cx), None);
    cx.simulate_keystrokes("enter");
    assert_eq!(place_open(&screen, cx), Some(SettingsTab::Backup));
    cx.simulate_keystrokes("escape");
    assert_eq!(place_open(&screen, cx), None);
    // The list has the keyboard again, on the place it came from.
    cx.simulate_keystrokes("down enter");
    assert_eq!(place_open(&screen, cx), Some(SettingsTab::About));

    // The search, from the list: typed, then Enter on the first result.
    cx.simulate_keystrokes("escape shift-tab");
    cx.simulate_input("dens");
    cx.simulate_keystrokes("enter");
    assert_eq!(place_open(&screen, cx), Some(SettingsTab::Appearance));
    assert!(cx.debug_bounds("sought").is_some());
}

#[gpui_kit::test]
fn the_last_place_of_a_narrow_list_can_be_reached(cx: &mut TestAppContext) {
    let (screen, _, cx) = screen(cx);
    window(640., cx);
    for style in [UiStyle::Bancada, UiStyle::Palco, UiStyle::Caderno] {
        cx.update(|_, cx| layout::show(style, bardo_app::bardo_domain::ScenesForm::Table, cx));
        screen.update_in(cx, |screen, window, cx| screen.open_list(window, cx));
        cx.simulate_resize(gpui_kit::size(kit::fixed(640.), kit::fixed(500.)));
        cx.run_until_parked();
        let list = cx.debug_bounds("list-view").expect("the list");
        assert!(list.bottom() <= kit::fixed(500.), "{style:?}: {list:?}");
    }
}

#[gpui_kit::test]
fn a_narrow_window_shows_the_list_a_tour_points_at(cx: &mut TestAppContext) {
    let (screen, bardo, cx) = screen(cx);
    window(640., cx);
    screen.update_in(cx, |screen, _, cx| screen.show_tab(SettingsTab::Keys, cx));
    assert_eq!(place_open(&screen, cx), Some(SettingsTab::Keys));
    bardo.update(cx, |bardo, cx| {
        bardo
            .start_tour(TourId::Keys, Destination::Settings, false)
            .expect("started");
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(place_open(&screen, cx), None, "the step about the list");
    bardo.update(cx, |bardo, cx| {
        bardo.tour_next();
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(place_open(&screen, cx), Some(SettingsTab::Keys));
}

/// A credential store that gives nothing back.
struct Locked;

impl SecretStore for Locked {
    fn get(&self, _: ProfileId, _: Provider) -> Result<Option<ApiKey>, SecretStoreError> {
        Err(SecretStoreError("locked".into()))
    }

    fn set(&self, _: ProfileId, _: Provider, _: &ApiKey) -> Result<(), SecretStoreError> {
        Err(SecretStoreError("locked".into()))
    }

    fn delete(&self, _: ProfileId, _: Provider) -> Result<(), SecretStoreError> {
        Err(SecretStoreError("locked".into()))
    }

    fn project_key(
        &self,
        _: ProfileId,
        _: ProjectId,
        _: Provider,
    ) -> Result<Option<ApiKey>, SecretStoreError> {
        Err(SecretStoreError("locked".into()))
    }

    fn set_project_key(
        &self,
        _: ProfileId,
        _: ProjectId,
        _: Provider,
        _: &ApiKey,
    ) -> Result<(), SecretStoreError> {
        Err(SecretStoreError("locked".into()))
    }

    fn delete_project_key(
        &self,
        _: ProfileId,
        _: ProjectId,
        _: Provider,
    ) -> Result<(), SecretStoreError> {
        Err(SecretStoreError("locked".into()))
    }
}

/// The mark beside the provider's name cut the error (#970).
#[gpui_kit::test]
fn a_key_that_cannot_be_read_says_so_under_its_field(cx: &mut TestAppContext) {
    let mut repositories = headless::repositories();
    repositories.secrets = Arc::new(Locked);
    let bardo = headless::over(repositories);
    let provider = Provider::ElevenLabs;
    let state = |bardo: &Bardo| {
        let mut keys = bardo.provider_keys().into_iter();
        keys.find(|key| key.provider == provider).unwrap().state
    };
    assert_eq!(state(&bardo), KeyState::Unreadable);
    let (screen, _, cx) = screen_over(bardo, cx);
    window(640., cx);
    screen.update_in(cx, |screen, window, cx| {
        screen.show_tab(SettingsTab::Keys, cx);
        screen.open_key_row(provider, true, window, cx);
    });
    cx.run_until_parked();
    let error = cx.debug_bounds("field-error").expect("the error");
    assert!(error.right() <= kit::fixed(640.), "{error:?}");
    // The row's own mark is the only one.
    assert!(cx.debug_bounds("key-row-whole").is_none());
}

/// The closed row says it whole, with what to do. Open, the key has its
/// budget under it, and the error stands between.
#[gpui_kit::test]
fn a_projects_key_that_cannot_be_read_says_so_in_its_row(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let provider = Provider::Claude;
    let project = {
        let mut bardo = headless::over(headless::repositories_in(folder.path()));
        let draft = ProjectDraft {
            name: "Deep sea".into(),
            ..ProjectDraft::default()
        };
        let project = bardo.create_project(draft).unwrap().id;
        let key = "stand-in-key-0123456789";
        bardo.save_project_key(project, provider, key).unwrap();
        bardo.set_project_budget(project, provider, "8").unwrap();
        project
    };
    let bardo = headless::over(headless::repositories_in(folder.path()));
    let mut keys = bardo.project_keys(project).into_iter();
    let status = keys.find(|key| key.key.provider == provider).unwrap();
    assert_eq!(status.key.state, KeyState::Unreadable);
    let (screen, _, cx) = screen_over(bardo, cx);
    for width in [1260., 640.] {
        window(width, cx);
        screen.update(cx, |screen, cx| screen.show_tab(SettingsTab::Project, cx));
        cx.run_until_parked();
        let toggle = format!("key-row-{}", provider.code());
        let row = bounds(&toggle, cx).expect("the row's button");
        let error = bounds("field-error", cx).expect("the error");
        assert!(error.top() >= row.bottom(), "{error:?} {row:?}");
        assert!(error.right() <= kit::fixed(width), "{error:?}");
        let budget = format!("project-budget-{}", provider.code());
        assert!(bounds(&budget, cx).is_none(), "closed at {width} px");
        click(&toggle, cx);
        let error = bounds("field-error", cx).expect("the error");
        let budget = bounds(&budget, cx).expect("the budget");
        assert!(error.bottom() <= budget.top(), "{error:?} {budget:?}");
    }
}

/// Refuses every key in one long sentence, as TOS does a signature.
struct Wordy;

impl KeyChecker for Wordy {
    fn check(&self, _: Provider, _: &ApiKey) -> KeyCheck {
        let said = "The signature calculated does not match the one provided. ".repeat(8);
        KeyCheck::new(KeyCheckOutcome::Rejected, Some(said))
    }
}

/// It ran on past the window's edge (#539).
#[gpui_kit::test]
fn what_the_provider_says_of_a_key_wraps_in_its_row(cx: &mut TestAppContext) {
    let providers = Providers {
        key_checker: Arc::new(Wordy),
        ..Providers::live()
    };
    let mut bardo = Bardo::start(headless::repositories(), providers, Some("en-US")).unwrap();
    let draft = ProjectDraft {
        name: "Deep sea".into(),
        ..ProjectDraft::default()
    };
    let project = bardo.create_project(draft).unwrap().id;
    let provider = Provider::Claude;
    let key = "stand-in-key-0123456789";
    bardo.save_provider_key(provider, key).unwrap();
    bardo.save_project_key(project, provider, key).unwrap();
    let app = bardo.key_test(provider).unwrap().run();
    assert!(bardo.record_key_test(app));
    let own = bardo.project_key_test(project, provider).unwrap().run();
    assert!(bardo.record_key_test(own));
    let (screen, _, cx) = screen_over(bardo, cx);
    for width in [1260., 640.] {
        window(width, cx);
        for tab in [SettingsTab::Keys, SettingsTab::Project] {
            screen.update(cx, |screen, cx| screen.show_tab(tab, cx));
            cx.run_until_parked();
            let row = format!("key-row-{}", provider.code());
            click(&row, cx);
            let row = bounds(&row, cx).expect("the row's button");
            let said = bounds("key-check-detail", cx).expect("what it said");
            assert!(said.right() <= row.right(), "{tab:?} {width}: {said:?}");
            click(&format!("key-row-{}", provider.code()), cx);
        }
    }
}

/// Where what is called `name` was drawn.
fn bounds(name: &str, cx: &mut VisualTestContext) -> Option<gpui_kit::Bounds<gpui_kit::Pixels>> {
    cx.debug_bounds(name.to_owned().leak())
}

fn click(name: &str, cx: &mut VisualTestContext) {
    let at = bounds(name, cx).unwrap_or_else(|| panic!("no {name:?} on screen"));
    cx.simulate_click(at.center(), gpui_kit::Modifiers::none());
    cx.run_until_parked();
}

/// A Bardo with a project open, on Settings › This project.
fn project_screen(
    cx: &mut TestAppContext,
) -> (
    Entity<SettingsScreen>,
    Entity<Bardo>,
    ProjectId,
    &mut VisualTestContext,
) {
    let bardo = headless::bardo();
    let draft = ProjectDraft {
        name: "Deep sea".into(),
        ..ProjectDraft::default()
    };
    let project = bardo.create_project(draft).unwrap().id;
    let (screen, bardo, cx) = screen_over(bardo, cx);
    window(1260., cx);
    screen.update(cx, |screen, cx| screen.show_tab(SettingsTab::Project, cx));
    cx.run_until_parked();
    (screen, bardo, project, cx)
}

/// The fifteen fields it was a wall of (#973).
#[gpui_kit::test]
fn a_projects_keys_are_the_rows_of_keys_and_plans(cx: &mut TestAppContext) {
    let (screen, bardo, project, cx) = project_screen(cx);
    let providers: Vec<Provider> = bardo.read_with(cx, |bardo, _| {
        let keys = bardo.project_keys(project).into_iter();
        keys.map(|status| status.key.provider).collect()
    });
    for width in [1260., 640.] {
        window(width, cx);
        let drawn = [SettingsTab::Project, SettingsTab::Keys].map(|tab| {
            screen.update(cx, |screen, cx| screen.show_tab(tab, cx));
            cx.run_until_parked();
            let rows = providers.iter().map(|provider| {
                let id = *provider as usize;
                for field in ["save-key", "project-save-key"] {
                    let field = bounds(&format!("{field}-{id}"), cx);
                    assert!(field.is_none(), "{provider:?} shows its field in {tab:?}");
                }
                let row = bounds(&format!("key-row-{}", provider.code()), cx);
                row.unwrap_or_else(|| panic!("no row of {provider:?} in {tab:?}"))
            });
            rows.map(|row| (row.left(), row.size)).collect::<Vec<_>>()
        });
        assert_eq!(drawn[0], drawn[1], "at {width} px");
    }
}

#[gpui_kit::test]
fn a_projects_key_and_its_budget_are_set_in_its_row(cx: &mut TestAppContext) {
    let (screen, bardo, project, cx) = project_screen(cx);
    let provider = Provider::ElevenLabs;
    let id = provider as usize;
    let own = |cx: &mut VisualTestContext| {
        bardo.read_with(cx, |bardo, _| {
            let mut keys = bardo.project_keys(project).into_iter();
            let status = keys.find(|status| status.key.provider == provider).unwrap();
            let hint = match status.key.state {
                KeyState::Saved { hint } => Some(hint),
                _ => None,
            };
            (hint, status.budget.is_some())
        })
    };
    for width in [1260., 640.] {
        window(width, cx);
        let toggle = format!("key-row-{}", provider.code());
        // The keyboard is in the field as the row opens.
        click(&toggle, cx);
        cx.simulate_input("stand-in-key-0123456789");
        click(&format!("project-save-key-{id}"), cx);
        let (first, budget) = own(cx);
        assert!(first.is_some() && !budget, "saved at {width} px");
        // Its last letters are in the open row.
        assert!(bounds("key-row-whole", cx).is_some());
        // What the key is for is said of the key, over its budget.
        let purpose = bounds("project-key-purpose", cx).expect("the purpose");
        let budget = bounds(&format!("project-budget-{}", provider.code()), cx);
        assert!(purpose.bottom() <= budget.expect("the budget").top());

        click(&format!("project-edit-budget-{id}"), cx);
        cx.simulate_input("8");
        click(&format!("project-save-budget-{id}"), cx);
        assert!(own(cx).1, "a budget at {width} px");
        click(&format!("project-remove-budget-{id}"), cx);
        assert!(!own(cx).1, "no budget at {width} px");

        // Another row closes this one.
        click(&format!("key-row-{}", Provider::Claude.code()), cx);
        assert!(bounds(&format!("project-save-key-{id}"), cx).is_none());
        click(&toggle, cx);
        // An empty field is refused under the key, over its budget.
        click(&format!("project-save-key-{id}"), cx);
        let error = bounds("field-error", cx).expect("the refusal");
        let budget = bounds(&format!("project-budget-{}", provider.code()), cx);
        assert!(error.bottom() <= budget.expect("the budget").top());
        assert_eq!(own(cx).0, first, "kept at {width} px");
        let field = screen.read_with(cx, |screen, cx| {
            screen.project_keys.read(cx).key_input(provider).clone()
        });
        field.update_in(cx, |field, window, cx| field.focus(window, cx));
        cx.simulate_input("stand-in-key-9876543210");
        click(&format!("project-save-key-{id}"), cx);
        let changed = own(cx).0;
        assert!(changed.is_some() && changed != first, "at {width} px");

        click(&format!("project-remove-key-{id}"), cx);
        assert_eq!(own(cx), (None, false), "removed at {width} px");
        // Esc closes the row, then the place.
        assert!(screen.update_in(cx, |screen, window, cx| screen.close_row(window, cx)));
        cx.run_until_parked();
        assert!(bounds(&format!("project-save-key-{id}"), cx).is_none());
        assert!(!screen.update_in(cx, |screen, window, cx| screen.close_row(window, cx)));
    }
}

fn press(key: &str, cx: &mut VisualTestContext) {
    let keystroke = gpui_kit::Keystroke::parse(key).unwrap();
    cx.simulate_keystrokes(key);
    // A button is pressed as the key comes up.
    cx.simulate_event(gpui_kit::KeyUpEvent { keystroke });
    cx.run_until_parked();
}

/// A button that goes as it is pressed took the keyboard with it.
#[gpui_kit::test]
fn the_keyboard_stays_in_the_row_when_its_button_goes(cx: &mut TestAppContext) {
    let (screen, bardo, project, cx) = project_screen(cx);
    let provider = Provider::ElevenLabs;
    let id = provider as usize;
    bardo.update(cx, |bardo, cx| {
        let key = "stand-in-key-0123456789";
        bardo.save_project_key(project, provider, key).unwrap();
        bardo.save_provider_key(provider, key).unwrap();
        cx.notify();
    });
    let budget = |cx: &mut VisualTestContext| {
        bardo.read_with(cx, |bardo, _| {
            let mut keys = bardo.project_keys(project).into_iter();
            keys.any(|status| status.budget.is_some())
        })
    };
    let budget_field = format!("project-save-budget-{id}");
    // On the budget, with its button next: Tab and Enter open its field.
    let on_budget = |cx: &mut VisualTestContext| {
        assert!(bounds(&budget_field, cx).is_none(), "still being typed");
        let around = screen.read_with(cx, |screen, cx| {
            screen.project_keys.read(cx).budget_focus().clone()
        });
        if cx.update(|window, _| around.is_focused(window)) {
            press("tab", cx);
        }
        press("enter", cx);
        assert!(bounds(&budget_field, cx).is_some(), "not on its button");
    };
    click(&format!("key-row-{}", provider.code()), cx);
    click(&format!("project-edit-budget-{id}"), cx);
    // Saved with Enter.
    cx.simulate_input("8");
    press("enter", cx);
    assert!(budget(cx));
    on_budget(cx);
    // Esc puts the budget away, and leaves the row.
    press("escape", cx);
    assert!(bounds(&format!("project-save-key-{id}"), cx).is_some());
    on_budget(cx);
    click(&format!("project-cancel-budget-{id}"), cx);
    on_budget(cx);
    press("escape", cx);
    click(&format!("project-remove-budget-{id}"), cx);
    assert!(!budget(cx));
    on_budget(cx);
    press("escape", cx);

    // After Remove, what is typed goes in the key's field, in both places.
    click(&format!("project-remove-key-{id}"), cx);
    let typed = |cx: &mut VisualTestContext| {
        cx.simulate_input("typed");
        screen.read_with(cx, |screen, cx| {
            let field = match screen.tab() {
                SettingsTab::Keys => screen.key_input(provider).unwrap(),
                _ => screen.project_keys.read(cx).key_input(provider),
            };
            field.read(cx).value().to_string()
        })
    };
    assert_eq!(typed(cx), "typed");
    press("tab", cx);
    press("escape", cx);
    assert!(bounds(&format!("project-save-key-{id}"), cx).is_none());

    screen.update(cx, |screen, cx| screen.show_tab(SettingsTab::Keys, cx));
    cx.run_until_parked();
    click(&format!("key-row-{}", provider.code()), cx);
    click(&format!("remove-key-{id}"), cx);
    assert_eq!(typed(cx), "typed");
}

/// A key typed for one project is not left open over another's.
#[gpui_kit::test]
fn another_project_opens_with_its_rows_closed(cx: &mut TestAppContext) {
    let (_, bardo, _, cx) = project_screen(cx);
    let provider = Provider::ElevenLabs;
    click(&format!("key-row-{}", provider.code()), cx);
    cx.simulate_input("stand-in-key-0123456789");
    bardo.update(cx, |bardo, cx| {
        let draft = ProjectDraft {
            name: "Volcanoes".into(),
            ..ProjectDraft::default()
        };
        bardo.create_project(draft).unwrap();
        cx.notify();
    });
    cx.run_until_parked();
    let field = format!("project-save-key-{}", provider as usize);
    assert!(bounds(&field, cx).is_none());
    click(&format!("key-row-{}", provider.code()), cx);
    click(&field, cx);
    // Nothing was typed for this one.
    let saved = bardo.read_with(cx, |bardo, _| {
        let open = bardo.open_project().unwrap().unwrap().id;
        let mut keys = bardo.project_keys(open).into_iter();
        keys.any(|status| status.key.state != KeyState::NotSet)
    });
    assert!(!saved);
}

#[gpui_kit::test]
fn the_projects_tour_opens_the_row_it_talks_about(cx: &mut TestAppContext) {
    let (_, bardo, project, cx) = project_screen(cx);
    let provider = Provider::ElevenLabs;
    bardo.update(cx, |bardo, cx| {
        let key = "stand-in-key-0123456789";
        bardo.save_project_key(project, provider, key).unwrap();
        bardo
            .start_tour(TourId::ProjectKeys, Destination::Settings, false)
            .expect("started");
        cx.notify();
    });
    cx.run_until_parked();
    let budget = format!("project-budget-{}", provider.code());
    let first = bardo.read_with(cx, |bardo, _| {
        bardo.project_keys(project)[0].key.provider as usize
    });
    let first = format!("project-save-key-{first}");
    assert!(bounds(&first, cx).is_none(), "the first step opens no row");
    assert!(bounds(&budget, cx).is_none(), "the first step opens no row");
    for (step, shown) in [(1, false), (2, true)] {
        bardo.update(cx, |bardo, cx| {
            bardo.tour_next();
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(bounds(&first, cx).is_some(), !shown, "step {step}");
        assert_eq!(bounds(&budget, cx).is_some(), shown, "step {step}");
    }
}

#[gpui_kit::test]
fn a_key_is_added_in_its_row(cx: &mut TestAppContext) {
    let (screen, bardo, cx) = screen(cx);
    for width in [1260., 640.] {
        window(width, cx);
        screen.update_in(cx, |screen, window, cx| {
            screen.show_tab(SettingsTab::Keys, cx);
            screen.open_key_row(Provider::ElevenLabs, true, window, cx);
        });
        cx.run_until_parked();
        // The keyboard is in its field; Tab goes on to its button.
        cx.simulate_input("stand-in-key-0123456789");
        cx.simulate_keystrokes("tab enter");
        // A button is pressed as the key comes up.
        cx.simulate_event(gpui_kit::KeyUpEvent {
            keystroke: gpui_kit::Keystroke::parse("enter").unwrap(),
        });
        cx.run_until_parked();
        let saved = bardo.read_with(cx, |bardo, _| {
            bardo.provider_keys().into_iter().any(|key| {
                key.provider == Provider::ElevenLabs && matches!(key.state, KeyState::Saved { .. })
            })
        });
        assert!(saved, "at {width} px");
        // Esc closes the row first, then the place.
        cx.simulate_keystrokes("escape");
        assert_eq!(place_open(&screen, cx), Some(SettingsTab::Keys));
        assert!(!screen.update_in(cx, |screen, window, cx| screen.close_row(window, cx)));
        // The keyboard is on the row's button: Enter opens it again.
        cx.run_until_parked();
        cx.simulate_keystrokes("enter");
        cx.simulate_event(gpui_kit::KeyUpEvent {
            keystroke: gpui_kit::Keystroke::parse("enter").unwrap(),
        });
        assert!(
            screen.update_in(cx, |screen, window, cx| screen.close_row(window, cx)),
            "at {width} px"
        );
        bardo.update(cx, |bardo, cx| {
            bardo
                .remove_provider_key(Provider::ElevenLabs)
                .expect("removed");
            cx.notify();
        });
    }
}
