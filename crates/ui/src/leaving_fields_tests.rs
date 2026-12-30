//! What is typed on Ideas, on Research, for a new loose video and as a
//! project's key or budget does not go without a question, though none of
//! them is a record's form (#1007).

use bardo_app::bardo_domain::{
    ChannelDraft, ChannelId, Money, ProjectDraft, Provider, ThemeStatus, UiLanguage, UiStyle,
};
use bardo_app::{Bardo, Destination, GuidePlace, KeyState, SettingsTab};
use gpui_kit::{Entity, TestAppContext};

use crate::attention_tests::shell_over;
use crate::covered_tests::Screen;
use crate::leading_tests::leads;
use crate::leaving_project_tests::{
    on, open_name, press, redraw, shown, switch_to, type_on, typed,
};
use crate::list_keys_tests::{asks, click};
use crate::project_keys::ProjectKeysPanel;
use crate::research::ResearchScreen;
use crate::themes::ThemesScreen;
use crate::{headless, kit};

const HERE: &str = "Deep sea";
const THERE: &str = "Kitchen";
/// Two channels of [`HERE`].
const ABYSS: &str = "Abyss";
const REEF: &str = "Reef";
const KEY: &str = "stand-in-key-0123456789";

/// Two projects, of which [`HERE`] is open: its first channel has two ideas
/// in its niche.
pub(crate) fn two_projects() -> Bardo {
    let bardo = headless::bardo();
    for (project, channels) in [(THERE, vec!["Bread"]), (HERE, vec![ABYSS, REEF])] {
        let draft = ProjectDraft {
            name: project.into(),
            ..ProjectDraft::default()
        };
        bardo.create_project(draft).unwrap();
        for name in channels {
            let draft = ChannelDraft {
                name: name.into(),
                niche: format!("{name} niche"),
                ..ChannelDraft::default()
            };
            bardo.create_channel(draft).unwrap();
        }
    }
    let abyss = channel(&bardo, ABYSS);
    for title in ["First idea", "Second idea"] {
        bardo
            .write_theme(abyss, "Abyss niche", None, title, "", "")
            .unwrap();
    }
    bardo
}

fn channel(bardo: &Bardo, name: &str) -> ChannelId {
    let all = bardo.all_channels().unwrap();
    let found = all.iter().find(|it| it.details.name() == name);
    found.expect("the channel").id
}

fn over(cx: &mut TestAppContext) -> Screen<'_> {
    let (shell, cx) = shell_over(two_projects(), cx);
    Screen { shell, cx }
}

fn bardo(screen: &mut Screen) -> Entity<Bardo> {
    (screen.shell).read_with(screen.cx, |shell, _| shell.bardo())
}

fn id_of(screen: &mut Screen, name: &str) -> ChannelId {
    bardo(screen).read_with(screen.cx, |bardo, _| channel(bardo, name))
}

fn themes(screen: &mut Screen) -> Entity<ThemesScreen> {
    (screen.shell).read_with(screen.cx, |shell, _| shell.themes_for_tests())
}

/// The titles in the editor and under *Write my own idea*.
fn titles(screen: &mut Screen) -> (Option<String>, Option<String>) {
    let themes = themes(screen);
    themes.read_with(screen.cx, |themes, cx| themes.titles_for_tests(cx))
}

/// The ideas of the channel `name` that wait, by title.
fn ideas(screen: &mut Screen, name: &str, niche: &str) -> Vec<String> {
    let id = id_of(screen, name);
    let bardo = bardo(screen);
    bardo.read_with(screen.cx, |bardo, _| {
        let view = bardo.themes(id, Some(niche), None).unwrap();
        let mut titles: Vec<String> = (view.themes.iter())
            .filter(|idea| idea.status() == ThemeStatus::Suggested)
            .map(|idea| idea.idea().title().to_owned())
            .collect();
        titles.sort();
        titles
    })
}

/// The channel and niche on screen, and that the two lists name them.
fn picked(screen: &mut Screen) -> (Option<ChannelId>, Option<String>) {
    let themes = themes(screen);
    themes.read_with(screen.cx, |themes, cx| {
        let shown = themes.shown(cx);
        assert_eq!(themes.shown_channel(), shown.0, "the list and the ideas");
        shown
    })
}

fn pick_channel(screen: &mut Screen, name: &str) {
    let id = id_of(screen, name);
    themes(screen).update_in(screen.cx, |themes, window, cx| {
        themes.pick_channel_for_tests(id, window, cx)
    });
    screen.cx.run_until_parked();
}

/// Opens the editor of the first idea and types a letter over its title.
fn edit_first(screen: &mut Screen) {
    on(screen, Destination::Themes);
    press(screen, "edit-theme-0");
    // The title has the keyboard.
    screen.cx.simulate_input("q");
    screen.cx.run_until_parked();
}

fn write_own(screen: &mut Screen, title: &str) {
    on(screen, Destination::Themes);
    press(screen, "own-idea");
    screen.cx.simulate_input(title);
    screen.cx.run_until_parked();
}

#[gpui_kit::test]
fn an_idea_asks_before_another_project(cx: &mut TestAppContext) {
    let mut screen = over(cx);
    write_own(&mut screen, "Glowing squid");
    // To another place and back, the words are there.
    on(&mut screen, Destination::Overview);
    on(&mut screen, Destination::Themes);
    assert_eq!(titles(&mut screen).1.as_deref(), Some("Glowing squid"));
    on(&mut screen, Destination::Overview);
    switch_to(&mut screen, THERE);
    assert!(asks(&mut screen));
    assert_eq!(typed(&mut screen), [Destination::Themes]);
    assert_eq!(open_name(&mut screen).as_deref(), Some(HERE));
    click(&mut screen, "leaving-stay");
    assert_eq!(titles(&mut screen).1.as_deref(), Some("Glowing squid"));

    // With an idea being edited too, both are saved.
    edit_first(&mut screen);
    let before = ideas(&mut screen, ABYSS, "Abyss niche");
    switch_to(&mut screen, THERE);
    click(&mut screen, "leaving-save");
    assert_eq!(open_name(&mut screen).as_deref(), Some(THERE));
    assert_eq!(titles(&mut screen), (None, None));
    let after = ideas(&mut screen, ABYSS, "Abyss niche");
    assert_eq!(after.len(), before.len() + 1, "{after:?}");
    assert!(after.contains(&"Glowing squid".to_owned()), "{after:?}");
    assert!(
        after
            .iter()
            .any(|title| title.contains('q') && title.contains("idea"))
    );

    // Dropped, they are in no project.
    switch_to(&mut screen, HERE);
    assert!(!asks(&mut screen));
    write_own(&mut screen, "Never mind");
    switch_to(&mut screen, THERE);
    click(&mut screen, "leaving-drop");
    assert_eq!(open_name(&mut screen).as_deref(), Some(THERE));
    assert_eq!(titles(&mut screen), (None, None));
    assert_eq!(ideas(&mut screen, ABYSS, "Abyss niche"), after);
}

#[gpui_kit::test]
fn an_idea_asks_before_another_channel_or_idea(cx: &mut TestAppContext) {
    let mut screen = over(cx);
    let (abyss, reef) = (id_of(&mut screen, ABYSS), id_of(&mut screen, REEF));
    on(&mut screen, Destination::Themes);
    // Nothing typed: the channel changes at once.
    pick_channel(&mut screen, REEF);
    pick_channel(&mut screen, ABYSS);
    assert!(!asks(&mut screen));
    assert_eq!(picked(&mut screen).0, Some(abyss));

    write_own(&mut screen, "Glowing squid");
    pick_channel(&mut screen, REEF);
    assert!(asks(&mut screen));
    assert_eq!(picked(&mut screen).0, Some(abyss), "still on screen");
    assert_eq!(leads(screen.cx), "leaving-save", "not the form behind");
    click(&mut screen, "leaving-stay");
    assert_eq!(titles(&mut screen).1.as_deref(), Some("Glowing squid"));
    pick_channel(&mut screen, REEF);
    click(&mut screen, "leaving-save");
    assert_eq!(picked(&mut screen).0, Some(reef));
    let saved = ideas(&mut screen, ABYSS, "Abyss niche");
    assert!(saved.contains(&"Glowing squid".to_owned()), "{saved:?}");
    write_own(&mut screen, "Never mind");
    pick_channel(&mut screen, ABYSS);
    click(&mut screen, "leaving-drop");
    assert_eq!(picked(&mut screen).0, Some(abyss));
    assert_eq!(titles(&mut screen), (None, None));

    // Another idea takes the editor's place alone.
    write_own(&mut screen, "Stays");
    edit_first(&mut screen);
    let edited = titles(&mut screen).0.expect("the editor");
    press(&mut screen, "edit-theme-1");
    assert!(asks(&mut screen));
    assert_eq!(leads(screen.cx), "leaving-save", "nor the editor");
    click(&mut screen, "leaving-stay");
    assert_eq!(titles(&mut screen).0, Some(edited.clone()));
    press(&mut screen, "edit-theme-1");
    click(&mut screen, "leaving-drop");
    let (another, own) = titles(&mut screen);
    assert!(another.is_some() && another != Some(edited));
    assert_eq!(own.as_deref(), Some("Stays"));
}

#[gpui_kit::test]
fn an_idea_being_edited_asks_before_another_niche(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_over(headless::showcase(folder.path()), cx);
    let mut screen = Screen { shell, cx };
    on(&mut screen, Destination::Themes);
    let first = picked(&mut screen).1.expect("a niche");
    let other = themes(&mut screen).read_with(screen.cx, |themes, _| themes.niches_for_tests());
    let other = other.into_iter().find(|niche| *niche != first).unwrap();
    let pick = |screen: &mut Screen, niche: &str| {
        themes(screen).update_in(screen.cx, |themes, window, cx| {
            themes.pick_niche_for_tests(niche, window, cx)
        });
        screen.cx.run_until_parked();
    };
    pick(&mut screen, &other);
    assert!(!asks(&mut screen), "nothing typed");
    pick(&mut screen, &first);
    let edits = (0..20).map(|ix| -> &'static str { format!("edit-theme-{ix}").leak() });
    let mut edits = edits.filter(|id| screen.cx.debug_bounds(id).is_some());
    let edit = edits.next().expect("an idea to edit");
    drop(edits);
    press(&mut screen, edit);
    let title = themes(&mut screen).read_with(screen.cx, |themes, _| themes.title_for_tests());
    title.update_in(screen.cx, |title, window, cx| title.focus(window, cx));
    screen.cx.simulate_input("q");
    screen.cx.run_until_parked();
    let edited = titles(&mut screen).0;
    pick(&mut screen, &other);
    assert!(asks(&mut screen));
    assert_eq!(picked(&mut screen).1.as_ref(), Some(&first), "still there");
    click(&mut screen, "leaving-stay");
    assert_eq!(titles(&mut screen).0, edited);
    pick(&mut screen, &other);
    click(&mut screen, "leaving-save");
    assert_eq!(picked(&mut screen).1.as_ref(), Some(&other));
    assert_eq!(titles(&mut screen).0, None);
    pick(&mut screen, &first);
    let title = edited.expect("the editor");
    let saved = themes(&mut screen).read_with(screen.cx, |themes, _| themes.has_for_tests(&title));
    assert!(saved, "{title}");
}

/// An idea with no title cannot be saved: no save is offered, and *Keep
/// editing* brings Ideas back.
#[gpui_kit::test]
fn an_idea_with_no_title_offers_no_save(cx: &mut TestAppContext) {
    let mut screen = over(cx);
    edit_first(&mut screen);
    screen.cx.simulate_keystrokes("ctrl-a backspace");
    screen.cx.run_until_parked();
    on(&mut screen, Destination::Overview);
    switch_to(&mut screen, THERE);
    assert!(asks(&mut screen));
    assert!(screen.cx.debug_bounds("leaving-save").is_none());
    click(&mut screen, "leaving-stay");
    assert_eq!(shown(&mut screen), Destination::Themes);
    assert_eq!(titles(&mut screen).0.as_deref(), Some(""));
    assert_eq!(open_name(&mut screen).as_deref(), Some(HERE));
}

fn research(screen: &mut Screen) -> Entity<ResearchScreen> {
    (screen.shell).read_with(screen.cx, |shell, _| shell.research_for_tests())
}

fn niches(screen: &mut Screen) -> String {
    let research = research(screen);
    research.read_with(screen.cx, |research, cx| {
        research.seeds_for_tests().read(cx).value().to_string()
    })
}

/// Niches typed stay with their channel, whatever is opened meanwhile:
/// there is nothing to ask.
#[gpui_kit::test]
fn niches_typed_stay_with_their_channel(cx: &mut TestAppContext) {
    let mut screen = over(cx);
    let (abyss, reef) = (id_of(&mut screen, ABYSS), id_of(&mut screen, REEF));
    on(&mut screen, Destination::Research);
    let pick = |screen: &mut Screen, id| {
        research(screen).update_in(screen.cx, |research, window, cx| {
            research.pick_channel_for_tests(id, window, cx)
        });
        screen.cx.run_until_parked();
    };
    pick(&mut screen, abyss);
    let given = niches(&mut screen);
    let field = research(&mut screen).read_with(screen.cx, |it, _| it.seeds_for_tests());
    field.update_in(screen.cx, |field, window, cx| field.focus(window, cx));
    screen.cx.simulate_input("whale falls");
    screen.cx.run_until_parked();
    let typed_here = niches(&mut screen);
    assert_ne!(typed_here, given);

    pick(&mut screen, reef);
    assert!(!asks(&mut screen));
    let other = niches(&mut screen);
    assert!(!other.contains("whale falls"), "another channel's: {other}");
    pick(&mut screen, abyss);
    assert_eq!(niches(&mut screen), typed_here);

    for away in [THERE, "No project"] {
        if away == THERE {
            switch_to(&mut screen, away);
        } else {
            screen.cx.simulate_keystrokes("ctrl-k");
            screen.cx.simulate_input(away);
            screen.cx.run_until_parked();
            screen.cx.simulate_keystrokes("enter");
            screen.cx.run_until_parked();
        }
        assert!(!asks(&mut screen), "{away}");
        assert_ne!(open_name(&mut screen).as_deref(), Some(HERE), "{away}");
        on(&mut screen, Destination::Research);
        switch_to(&mut screen, HERE);
        on(&mut screen, Destination::Research);
        pick(&mut screen, abyss);
        assert_eq!(niches(&mut screen), typed_here, "back from {away}");
    }
}

fn loose_title(screen: &mut Screen) -> Option<String> {
    let projects = (screen.shell).read_with(screen.cx, |shell, _| shell.projects_for_tests());
    projects.read_with(screen.cx, |projects, cx| projects.loose_title_for_tests(cx))
}

fn new_loose(screen: &mut Screen, title: &str) {
    on(screen, Destination::Videos);
    press(screen, "loose-new");
    screen.cx.simulate_input(title);
    screen.cx.run_until_parked();
}

#[gpui_kit::test]
fn a_new_loose_video_asks_before_a_project(cx: &mut TestAppContext) {
    let bardo_ = two_projects();
    bardo_.open_loose_videos().unwrap();
    let (shell, cx) = shell_over(bardo_, cx);
    let mut screen = Screen { shell, cx };
    let videos = |screen: &mut Screen| {
        let bardo = bardo(screen);
        bardo.read_with(screen.cx, |bardo, _| bardo.video_list(false).unwrap().len())
    };
    new_loose(&mut screen, "Night drive");
    on(&mut screen, Destination::Overview);
    // With the form of a record: one question for both.
    on(&mut screen, Destination::Narrators);
    press(&mut screen, "new-persona");
    screen.cx.simulate_input("Somebody");
    screen.cx.run_until_parked();
    let both = [Destination::Narrators, Destination::Videos];
    assert_eq!(typed(&mut screen), both);
    switch_to(&mut screen, HERE);
    assert!(asks(&mut screen));
    assert_eq!(open_name(&mut screen), None);
    click(&mut screen, "leaving-stay");
    assert_eq!(loose_title(&mut screen).as_deref(), Some("Night drive"));
    switch_to(&mut screen, HERE);
    click(&mut screen, "leaving-drop");
    assert_eq!(open_name(&mut screen).as_deref(), Some(HERE));
    assert_eq!(typed(&mut screen), []);
    assert_eq!(loose_title(&mut screen), None);

    let loose = |screen: &mut Screen| {
        let switcher = (screen.shell).read_with(screen.cx, |shell, _| shell.switcher_for_tests());
        let bardo = bardo(screen);
        bardo.read_with(screen.cx, |bardo, _| bardo.open_loose_videos().unwrap());
        switcher.update(screen.cx, |_, cx| {
            cx.emit(crate::project_switcher::ProjectSwitched)
        });
        screen.cx.run_until_parked();
    };
    loose(&mut screen);
    assert_eq!(videos(&mut screen), 0);
    new_loose(&mut screen, "Night drive");
    switch_to(&mut screen, HERE);
    click(&mut screen, "leaving-save");
    assert_eq!(open_name(&mut screen).as_deref(), Some(HERE));
    loose(&mut screen);
    assert_eq!(videos(&mut screen), 1);

    // The list's form is there again after a video of it, and after *New
    // ad…*, which asks for nothing to be dropped either.
    new_loose(&mut screen, "Second drive");
    press(&mut screen, "loose-new-ad");
    redraw(&mut screen);
    assert!(screen.cx.debug_bounds("loose-create").is_none());
    press(&mut screen, "loose-new-ad-cancel");
    redraw(&mut screen);
    assert!(screen.cx.debug_bounds("loose-create").is_some());
    let projects = (screen.shell).read_with(screen.cx, |shell, _| shell.projects_for_tests());
    projects.update(screen.cx, |projects, cx| projects.leave_list(cx));
    redraw(&mut screen);
    assert!(screen.cx.debug_bounds("loose-create").is_none());
    projects.update(screen.cx, |projects, cx| projects.show_list(cx));
    redraw(&mut screen);
    assert!(screen.cx.debug_bounds("loose-create").is_some());
    assert_eq!(loose_title(&mut screen).as_deref(), Some("Second drive"));

    // An angle and no title: no save, and the form comes to the front.
    screen.cx.simulate_keystrokes("ctrl-a backspace tab");
    let title = loose_title(&mut screen);
    if title.as_deref() != Some("") {
        press(&mut screen, "loose-new");
        screen.cx.simulate_keystrokes("ctrl-a backspace tab");
    }
    screen.cx.simulate_input("At night");
    screen.cx.run_until_parked();
    assert_eq!(loose_title(&mut screen).as_deref(), Some(""));
    projects.update(screen.cx, |projects, cx| projects.leave_list(cx));
    on(&mut screen, Destination::Overview);
    switch_to(&mut screen, HERE);
    assert!(asks(&mut screen));
    assert!(screen.cx.debug_bounds("leaving-save").is_none());
    click(&mut screen, "leaving-stay");
    assert_eq!(shown(&mut screen), Destination::Videos);
    redraw(&mut screen);
    assert!(screen.cx.debug_bounds("loose-create").is_some());
}

fn keys(screen: &mut Screen) -> Entity<ProjectKeysPanel> {
    let settings =
        (screen.shell).read_with(screen.cx, |shell, _| shell.settings_screen_for_tests());
    settings.read_with(screen.cx, |settings, _| settings.project_keys_for_tests())
}

fn on_keys(screen: &mut Screen) {
    let place = GuidePlace::Settings(SettingsTab::Project);
    screen.open(UiStyle::Bancada, place, 1260., 780.);
}

/// Types `text` as the key of `provider`.
fn type_key(screen: &mut Screen, provider: Provider, text: &str) {
    on_keys(screen);
    type_here(screen, provider, text);
}

/// The same with the keys on screen already: showing the place again would
/// tell the panel of the project.
fn type_here(screen: &mut Screen, provider: Provider, text: &str) {
    let field = keys(screen).read_with(screen.cx, |keys, _| keys.key_input(provider).clone());
    let text = text.to_owned();
    field.update_in(screen.cx, |field, window, cx| {
        field.set_value(text, window, cx)
    });
    screen.cx.run_until_parked();
}

fn key_field(screen: &mut Screen, provider: Provider) -> String {
    let keys = keys(screen);
    keys.read_with(screen.cx, |keys, cx| {
        keys.key_input(provider).read(cx).value().to_string()
    })
}

/// Whether the project called `name` has a key and a budget of its own for
/// `provider`.
fn own(screen: &mut Screen, name: &str, provider: Provider) -> (bool, bool) {
    let bardo = bardo(screen);
    bardo.read_with(screen.cx, |bardo, _| {
        let all = bardo.projects().unwrap();
        let project = all.iter().find(|it| it.name() == name).unwrap().id;
        let status = (bardo.project_keys(project).into_iter())
            .find(|status| status.key.provider == provider)
            .unwrap();
        let saved = matches!(status.key.state, KeyState::Saved { .. });
        (saved, status.budget.is_some())
    })
}

#[gpui_kit::test]
fn a_projects_key_and_budget_ask_before_another_project(cx: &mut TestAppContext) {
    let mut screen = over(cx);
    let provider = Provider::ElevenLabs;
    type_key(&mut screen, provider, KEY);
    on(&mut screen, Destination::Overview);
    switch_to(&mut screen, THERE);
    assert!(asks(&mut screen));
    assert_eq!(typed(&mut screen), [Destination::Settings]);
    click(&mut screen, "leaving-stay");
    assert_eq!(key_field(&mut screen, provider), KEY, "kept in its field");
    switch_to(&mut screen, THERE);
    click(&mut screen, "leaving-drop");
    assert_eq!(open_name(&mut screen).as_deref(), Some(THERE));
    assert_eq!(key_field(&mut screen, provider), "");
    for name in [HERE, THERE] {
        assert_eq!(own(&mut screen, name, provider), (false, false), "{name}");
    }

    switch_to(&mut screen, HERE);
    type_key(&mut screen, provider, KEY);
    switch_to(&mut screen, THERE);
    click(&mut screen, "leaving-save");
    assert_eq!(open_name(&mut screen).as_deref(), Some(THERE));
    assert_eq!(own(&mut screen, HERE, provider), (true, false));
    assert_eq!(own(&mut screen, THERE, provider), (false, false));
    assert_eq!(key_field(&mut screen, provider), "");

    // Its budget: one that is no amount cannot be saved, and its row opens.
    switch_to(&mut screen, HERE);
    on_keys(&mut screen);
    press(&mut screen, "key-row-elevenlabs");
    let id = provider as usize;
    let edit: &'static str = format!("project-edit-budget-{id}").leak();
    let save: &'static str = format!("project-save-budget-{id}").leak();
    press(&mut screen, edit);
    assert_eq!(typed(&mut screen), [], "open and unchanged");
    screen.cx.simulate_input("8x");
    screen.cx.run_until_parked();
    on(&mut screen, Destination::Overview);
    switch_to(&mut screen, THERE);
    assert!(asks(&mut screen));
    assert!(screen.cx.debug_bounds("leaving-save").is_none());
    click(&mut screen, "leaving-stay");
    assert_eq!(shown(&mut screen), Destination::Settings);
    redraw(&mut screen);
    let at = screen.cx.debug_bounds(save).expect("the budget's field");
    let window = screen.cx.update(|window, _| window.viewport_size());
    assert!(at.top() >= kit::fixed(0.) && at.bottom() <= window.height);
    let field =
        keys(&mut screen).read_with(screen.cx, |keys, _| keys.budget_input_for_tests(provider));
    field.update_in(screen.cx, |field, window, cx| {
        field.set_value("8", window, cx)
    });
    switch_to(&mut screen, THERE);
    click(&mut screen, "leaving-save");
    assert_eq!(open_name(&mut screen).as_deref(), Some(THERE));
    assert_eq!(own(&mut screen, HERE, provider), (true, true));
}

/// BytePlus's key is five fields: with some of them empty there is no save.
/// Saved, its bucket and region stay in their fields and are not words left.
#[gpui_kit::test]
fn a_key_of_five_fields_is_saved_only_whole(cx: &mut TestAppContext) {
    let mut screen = over(cx);
    let provider = Provider::BytePlus;
    type_key(&mut screen, provider, KEY);
    on(&mut screen, Destination::Overview);
    switch_to(&mut screen, THERE);
    assert!(asks(&mut screen));
    assert!(screen.cx.debug_bounds("leaving-save").is_none());
    let why = |screen: &mut Screen| {
        (screen.shell).read_with(screen.cx, |shell, cx| {
            shell.leaving_words_for_tests(cx)[0].to_string()
        })
    };
    let said = why(&mut screen);
    assert!(said.contains("all five BytePlus fields"), "{said}");
    click(&mut screen, "leaving-stay");
    assert_eq!(shown(&mut screen), Destination::Settings);
    let marked = |screen: &mut Screen| {
        keys(screen).read_with(screen.cx, |keys, _| keys.byteplus_marked_for_tests())
    };
    assert_eq!(marked(&mut screen), 3, "each empty field says so");
    let (tab, row) =
        (screen.shell).read_with(screen.cx, |shell, cx| shell.project_row_for_tests(cx));
    assert_eq!((tab, row), (SettingsTab::Project, Some(provider)));

    // Filled in, one of them wrong: the question says how to write it.
    let panel = keys(&mut screen);
    panel.update_in(screen.cx, |keys, window, cx| {
        let fields = [
            "access-key-0123456789",
            "secret-key-0123456789",
            "My Bucket",
        ];
        keys.fill_byteplus_for_tests(&fields, window, cx)
    });
    screen.cx.run_until_parked();
    switch_to(&mut screen, THERE);
    let said = why(&mut screen);
    assert!(said.contains("Bucket names are"), "{said}");
    click(&mut screen, "leaving-stay");
    assert_eq!(marked(&mut screen), 1);

    let fields = [
        "access-key-0123456789",
        "secret-key-0123456789",
        "my-bucket",
    ];
    panel.update_in(screen.cx, |keys, window, cx| {
        keys.fill_byteplus_for_tests(&fields, window, cx)
    });
    screen.cx.run_until_parked();
    switch_to(&mut screen, THERE);
    click(&mut screen, "leaving-save");
    assert_eq!(open_name(&mut screen).as_deref(), Some(THERE));
    assert!(own(&mut screen, HERE, provider).0);
    assert_eq!(typed(&mut screen), []);
}

/// The budget the project called `name` has for `provider`.
fn budget(screen: &mut Screen, name: &str, provider: Provider) -> Option<Money> {
    let bardo = bardo(screen);
    bardo.read_with(screen.cx, |bardo, _| {
        let all = bardo.projects().unwrap();
        let project = all.iter().find(|it| it.name() == name).unwrap().id;
        let status = (bardo.project_keys(project).into_iter())
            .find(|status| status.key.provider == provider)
            .unwrap();
        status.budget
    })
}

/// Opens the budget of `provider` and types `amount`.
fn type_budget(screen: &mut Screen, provider: Provider, amount: &str) {
    press(screen, format!("key-row-{}", provider.code()).leak());
    let id = provider as usize;
    press(screen, format!("project-edit-budget-{id}").leak());
    screen.cx.simulate_input(amount);
    screen.cx.run_until_parked();
}

/// What is typed is saved for the project it was typed in, also after the
/// project changed more than once with nothing typed: the panel followed
/// only what else it heard of, and saved over another project's key.
#[gpui_kit::test]
fn what_is_typed_is_saved_for_the_project_open(cx: &mut TestAppContext) {
    let mut screen = over(cx);
    on_keys(&mut screen);
    let (eleven, byteplus) = (Provider::ElevenLabs, Provider::BytePlus);
    // Archives has a key of its own, and the panel has seen it saved.
    type_here(&mut screen, eleven, KEY);
    let ending = |screen: &mut Screen, name: &str| {
        let bardo = bardo(screen);
        bardo.read_with(screen.cx, |bardo, _| {
            let all = bardo.projects().unwrap();
            let project = all.iter().find(|it| it.name() == name).unwrap().id;
            let status = (bardo.project_keys(project).into_iter())
                .find(|status| status.key.provider == eleven)
                .unwrap();
            format!("{:?}", status.key.state)
        })
    };
    switch_to(&mut screen, THERE);
    click(&mut screen, "leaving-save");
    let before = ending(&mut screen, HERE);
    switch_to(&mut screen, HERE);
    switch_to(&mut screen, THERE);
    assert!(!asks(&mut screen));

    type_here(&mut screen, eleven, "another-key-9876543210");
    switch_to(&mut screen, HERE);
    click(&mut screen, "leaving-save");
    assert_eq!(open_name(&mut screen).as_deref(), Some(HERE));
    assert_eq!(own(&mut screen, THERE, eleven), (true, false));
    assert_eq!(ending(&mut screen, HERE), before, "its key is its own");

    // Both have one now: each new key takes the place of its own project's.
    let there = ending(&mut screen, THERE);
    switch_to(&mut screen, THERE);
    switch_to(&mut screen, HERE);
    type_here(&mut screen, eleven, "a-third-key-1111122222");
    switch_to(&mut screen, THERE);
    click(&mut screen, "leaving-save");
    assert_eq!(ending(&mut screen, THERE), there);
    assert_ne!(ending(&mut screen, HERE), before);
    switch_to(&mut screen, HERE);

    switch_to(&mut screen, THERE);
    switch_to(&mut screen, HERE);
    switch_to(&mut screen, THERE);
    let row = (screen.shell).read_with(screen.cx, |shell, cx| shell.project_row_for_tests(cx));
    assert_eq!(row.1, None, "no row is left open for the next project");
    type_budget(&mut screen, eleven, "8");
    switch_to(&mut screen, HERE);
    click(&mut screen, "leaving-save");
    assert_eq!(own(&mut screen, THERE, eleven), (true, true));
    assert_eq!(own(&mut screen, HERE, eleven), (true, false));

    switch_to(&mut screen, THERE);
    switch_to(&mut screen, HERE);
    switch_to(&mut screen, THERE);
    type_here(&mut screen, byteplus, KEY);
    let fields = [
        "access-key-0123456789",
        "secret-key-0123456789",
        "my-bucket",
    ];
    keys(&mut screen).update_in(screen.cx, |keys, window, cx| {
        keys.fill_byteplus_for_tests(&fields, window, cx)
    });
    screen.cx.run_until_parked();
    switch_to(&mut screen, HERE);
    click(&mut screen, "leaving-save");
    assert!(own(&mut screen, THERE, byteplus).0);
    assert!(!own(&mut screen, HERE, byteplus).0);
}

/// The budget's own button too: it goes to the project on screen.
#[gpui_kit::test]
fn a_budget_is_set_for_the_project_on_screen(cx: &mut TestAppContext) {
    let mut screen = over(cx);
    on_keys(&mut screen);
    let provider = Provider::ElevenLabs;
    for name in [HERE, THERE] {
        switch_to(&mut screen, name);
        type_here(&mut screen, provider, KEY);
        keys(&mut screen).update_in(screen.cx, |keys, window, cx| keys.save_typed(window, cx));
        screen.cx.run_until_parked();
    }
    let save: &'static str = format!("project-save-budget-{}", provider as usize).leak();
    for name in [HERE, THERE, HERE, THERE] {
        switch_to(&mut screen, name);
    }
    switch_to(&mut screen, HERE);
    type_budget(&mut screen, provider, "8");
    press(&mut screen, save);
    assert_eq!(budget(&mut screen, HERE, provider), Money::parse("8").ok());
    assert_eq!(budget(&mut screen, THERE, provider), None);

    // Both have one: the other's stays as it was, by the button and by the
    // question.
    switch_to(&mut screen, THERE);
    type_budget(&mut screen, provider, "5");
    press(&mut screen, save);
    switch_to(&mut screen, HERE);
    switch_to(&mut screen, THERE);
    type_budget(&mut screen, provider, "");
    let field =
        keys(&mut screen).read_with(screen.cx, |keys, _| keys.budget_input_for_tests(provider));
    field.update_in(screen.cx, |field, window, cx| {
        field.set_value("7", window, cx)
    });
    switch_to(&mut screen, HERE);
    click(&mut screen, "leaving-save");
    assert_eq!(budget(&mut screen, HERE, provider), Money::parse("8").ok());
    let there = budget(&mut screen, THERE, provider);
    assert!(
        there.is_some() && there != Money::parse("5").ok(),
        "{there:?}"
    );
}

/// A key never goes to a project it was not typed for: where one opens by
/// itself, with no question, the field is emptied.
#[gpui_kit::test]
fn a_project_that_opens_by_itself_never_gets_a_key(cx: &mut TestAppContext) {
    let mut screen = over(cx);
    on_keys(&mut screen);
    let provider = Provider::ElevenLabs;
    type_here(&mut screen, provider, KEY);
    let app = bardo(&mut screen);
    app.read_with(screen.cx, |bardo, _| {
        let there = bardo.projects().unwrap();
        let there = there.iter().find(|it| it.name() == THERE).unwrap().id;
        bardo.switch_project(there).unwrap();
    });
    // Before the shell hears of it, a save goes nowhere.
    let panel = keys(&mut screen);
    panel.update_in(screen.cx, |keys, window, cx| keys.save_typed(window, cx));
    for name in [HERE, THERE] {
        assert_eq!(own(&mut screen, name, provider), (false, false), "{name}");
    }
    on(&mut screen, Destination::Overview);
    assert!(!asks(&mut screen));
    assert_eq!(key_field(&mut screen, provider), "");
    assert_eq!(typed(&mut screen), []);
}

/// Ideas, a key and the form of a record at once: whole in every style,
/// language and width, and the key typed is nowhere in the question.
#[gpui_kit::test]
fn one_question_covers_them_with_a_record(cx: &mut TestAppContext) {
    let mut screen = over(cx);
    write_own(&mut screen, "Glowing squid");
    on(&mut screen, Destination::Channels);
    press(&mut screen, "new-channel");
    screen.cx.simulate_input("Trench");
    screen.cx.run_until_parked();
    type_key(&mut screen, Provider::ElevenLabs, KEY);
    let all = [
        Destination::Themes,
        Destination::Channels,
        Destination::Settings,
    ];
    assert_eq!(typed(&mut screen), all);
    let app = bardo(&mut screen);
    for language in UiLanguage::ALL {
        app.update(screen.cx, |bardo, cx| {
            bardo.set_ui_language(language).unwrap();
            cx.notify();
        });
        for style in UiStyle::ALL {
            for (width, height) in [(1260., 780.), (640., 600.)] {
                let said = format!("{language:?}, {style:?} at {width}");
                // Asked over Ideas for the channel, over any for a project.
                for project in [false, true] {
                    let place = GuidePlace::Screen(Destination::Themes);
                    screen.open(*style, place, width, height);
                    if project {
                        switch_to(&mut screen, THERE);
                    } else {
                        pick_channel(&mut screen, REEF);
                    }
                    assert!(asks(&mut screen), "{said}");
                    redraw(&mut screen);
                    let card = screen.cx.debug_bounds("leaving-card").unwrap();
                    assert!(card.left() >= kit::fixed(0.), "{said}");
                    assert!(card.right() <= kit::fixed(width), "{said}");
                    assert!(card.top() >= kit::fixed(0.), "{said}");
                    assert!(card.bottom() <= kit::fixed(height), "{said}");
                    click(&mut screen, "leaving-stay");
                }
            }
        }
    }
    let said = (screen.shell).read_with(screen.cx, |shell, cx| shell.leaving_words_for_tests(cx));
    assert!(said.is_empty(), "no question is up");
    switch_to(&mut screen, THERE);
    let said = (screen.shell).read_with(screen.cx, |shell, cx| shell.leaving_words_for_tests(cx));
    assert!(!said.is_empty() && !said.iter().any(|text| text.contains(KEY)));
    click(&mut screen, "leaving-save");
    assert_eq!(open_name(&mut screen).as_deref(), Some(THERE));
    assert_eq!(typed(&mut screen), []);
    assert!(own(&mut screen, HERE, Provider::ElevenLabs).0);
    id_of(&mut screen, "Trench");
    let saved = ideas(&mut screen, ABYSS, "Abyss niche");
    assert!(saved.contains(&"Glowing squid".to_owned()), "{saved:?}");
}

/// A first channel opens its project by itself: a new loose video half
/// typed is still there under *No project*.
#[gpui_kit::test]
fn a_project_that_opens_by_itself_keeps_a_loose_video(cx: &mut TestAppContext) {
    let bardo_ = two_projects();
    bardo_.open_loose_videos().unwrap();
    let (shell, cx) = shell_over(bardo_, cx);
    let mut screen = Screen { shell, cx };
    new_loose(&mut screen, "Night drive");
    let app = bardo(&mut screen);
    app.read_with(screen.cx, |bardo, _| {
        let there = bardo.projects().unwrap();
        let there = there.iter().find(|it| it.name() == THERE).unwrap().id;
        bardo.switch_project(there).unwrap();
    });
    on(&mut screen, Destination::Videos);
    assert!(!asks(&mut screen));
    redraw(&mut screen);
    assert!(screen.cx.debug_bounds("loose-create").is_none());
    assert_eq!(typed(&mut screen), [], "not of this project");
    app.read_with(screen.cx, |bardo, _| bardo.open_loose_videos().unwrap());
    on(&mut screen, Destination::Overview);
    on(&mut screen, Destination::Videos);
    redraw(&mut screen);
    assert!(screen.cx.debug_bounds("loose-create").is_some());
    assert_eq!(loose_title(&mut screen).as_deref(), Some("Night drive"));
}

/// So are the changes to a source that is already saved, though the
/// project now open does not list it; saved, they are the source's.
#[gpui_kit::test]
fn a_project_that_opens_by_itself_keeps_a_changed_source(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_over(headless::showcase(folder.path()), cx);
    let mut screen = Screen { shell, cx };
    type_on(&mut screen, Destination::Highlights);
    let app = bardo(&mut screen);
    app.read_with(screen.cx, |bardo, _| bardo.open_loose_videos().unwrap());
    on(&mut screen, Destination::Highlights);
    assert!(!asks(&mut screen));
    assert_eq!(typed(&mut screen), [Destination::Highlights]);
}

/// Two providers' budgets typed at once are both kept (#1011): opening the
/// second's field replaced the first's. The question saves both.
#[gpui_kit::test]
fn a_budget_typed_is_not_replaced_by_another_providers(cx: &mut TestAppContext) {
    let mut screen = over(cx);
    on_keys(&mut screen);
    let [one, two] = [Provider::ElevenLabs, Provider::Gemini];
    // Only a key of the project's own has a budget.
    for provider in [one, two] {
        type_here(&mut screen, provider, KEY);
        keys(&mut screen).update_in(screen.cx, |keys, window, cx| keys.save_typed(window, cx));
        screen.cx.run_until_parked();
    }
    type_budget(&mut screen, one, "8");
    type_budget(&mut screen, two, "5");
    let amounts = |screen: &mut Screen| {
        keys(screen).read_with(screen.cx, |keys, cx| {
            [one, two].map(|it| keys.budget_input_for_tests(it).read(cx).value().to_string())
        })
    };
    assert_eq!(amounts(&mut screen), ["8", "5"]);
    assert_eq!(typed(&mut screen), [Destination::Settings]);
    // The row that is closed says what waits in it.
    redraw(&mut screen);
    let marked = [one, two].map(|it| {
        let mark: &'static str = format!("key-row-unsaved-{}", it.code()).leak();
        screen.cx.debug_bounds(mark).is_some()
    });
    assert_eq!(marked, [true, false]);

    switch_to(&mut screen, THERE);
    assert!(asks(&mut screen));
    click(&mut screen, "leaving-stay");
    assert_eq!(amounts(&mut screen), ["8", "5"]);

    // One that is no amount stays, and nothing of the other is lost.
    let set = |screen: &mut Screen, provider: Provider, amount: &'static str| {
        let field =
            keys(screen).read_with(screen.cx, |keys, _| keys.budget_input_for_tests(provider));
        field.update_in(screen.cx, |field, window, cx| {
            field.set_value(amount, window, cx)
        });
        screen.cx.run_until_parked();
    };
    set(&mut screen, one, "8x");
    switch_to(&mut screen, THERE);
    assert!(screen.cx.debug_bounds("leaving-save").is_none());
    click(&mut screen, "leaving-stay");
    set(&mut screen, one, "8");
    switch_to(&mut screen, THERE);
    click(&mut screen, "leaving-save");
    assert_eq!(open_name(&mut screen).as_deref(), Some(THERE));
    for provider in [one, two] {
        assert!(own(&mut screen, HERE, provider).1);
        assert!(!own(&mut screen, THERE, provider).1);
    }
    assert_eq!(typed(&mut screen), []);

    // A field left as it opened closes when another opens.
    switch_to(&mut screen, HERE);
    on_keys(&mut screen);
    let edit = |screen: &mut Screen, provider: Provider| {
        let button: &'static str = format!("project-edit-budget-{}", provider as usize).leak();
        redraw(screen);
        if screen.cx.debug_bounds(button).is_none() {
            press(screen, format!("key-row-{}", provider.code()).leak());
        }
        press(screen, button);
    };
    edit(&mut screen, one);
    edit(&mut screen, two);
    let save: &'static str = format!("project-save-budget-{}", one as usize).leak();
    press(&mut screen, "key-row-elevenlabs");
    redraw(&mut screen);
    assert!(screen.cx.debug_bounds(save).is_none());
}
