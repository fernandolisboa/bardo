//! With another than Claude picked to write, no screen says that Claude
//! does (issue #1055): every place is drawn with the showcase's data and
//! each text laid out is read.

use std::collections::BTreeMap;
use std::sync::Arc;

use bardo_app::bardo_domain::{
    Provider, ResearchProvider, Stage, TextModelRef, TextProvider, TourId, UiLanguage, UiStyle,
};
use bardo_app::{Bardo, Destination, GuidePlace, SettingsTab, ShowcasePlace};
use gpui_kit::{Entity, TestAppContext, TestDispatcher, VisualTestContext, size};

use crate::guide::GuideEvent;
use crate::shell::Shell;
use crate::text_roles::Watch;
use crate::{appearance, headless, kit, layout};

const OPENAI_KEY: &str = "sk-proj-test-who-writes-0001";

fn open(
    bardo: Bardo,
) -> (
    TestAppContext,
    impl FnOnce(&mut TestAppContext) -> Screen<'_>,
) {
    let watch = Arc::new(Watch::default());
    let cx = TestAppContext::build_with_text_system(TestDispatcher::new(0), None, watch.clone());
    cx.update(|cx| {
        gpui_kit::init(cx);
        appearance::init(UiStyle::Bancada, appearance::Choices::of(&bardo), cx);
        crate::guide_screen::init(cx);
        crate::command_palette::init(cx);
        crate::kit::init_stops(cx);
        layout::follow(&bardo, cx);
    });
    (cx, move |cx| {
        let (shell, cx) = cx.add_window_view(|window, cx| Shell::new(bardo, window, cx));
        shell.update(cx, |shell, cx| shell.prepare_showcase(cx));
        cx.simulate_resize(size(kit::fixed(1260.), kit::fixed(2300.)));
        Screen { shell, cx, watch }
    })
}

struct Screen<'a> {
    shell: Entity<Shell>,
    cx: &'a mut VisualTestContext,
    watch: Arc<Watch>,
}

impl Screen<'_> {
    /// The texts of `place` that name `name`.
    fn naming(&mut self, place: ShowcasePlace, name: &str) -> Vec<String> {
        self.watch.take();
        self.shell.update_in(self.cx, |shell, window, cx| {
            shell.show_place(place, window, cx);
        });
        self.cx.run_until_parked();
        self.seen(name)
    }

    fn seen(&mut self, name: &str) -> Vec<String> {
        let mut texts: Vec<String> = self
            .watch
            .take()
            .into_iter()
            .map(|(text, _)| text)
            .filter(|text| text.contains(name))
            .collect();
        texts.sort();
        texts.dedup();
        texts
    }
}

/// Where Claude is named for what it is: one of the providers to pick, and
/// whose key, budget or job it is. The Guide's pages name it where they tell of its plan.
fn names_every_provider(place: ShowcasePlace) -> bool {
    matches!(
        place,
        ShowcasePlace::Guide
            | ShowcasePlace::Place(
                GuidePlace::Settings(SettingsTab::Keys | SettingsTab::Work | SettingsTab::Project)
                    | GuidePlace::Screen(Destination::Costs | Destination::Jobs)
            )
    )
}

fn no_screen_says_claude(language: UiLanguage) {
    let folder = tempfile::tempdir().unwrap();
    let mut bardo = headless::showcase(folder.path());
    bardo.set_ui_language(language).unwrap();
    bardo
        .save_provider_key(Provider::OpenAi, OPENAI_KEY)
        .unwrap();
    bardo.set_text_provider(TextProvider::OpenAi).unwrap();
    bardo
        .set_research_provider(ResearchProvider::OpenAi)
        .unwrap();
    let (mut cx, open) = open(bardo);
    let mut screen = open(&mut cx);
    let mut found = BTreeMap::new();
    for place in ShowcasePlace::all() {
        if names_every_provider(place) {
            continue;
        }
        let said = screen.naming(place, "Claude");
        if !said.is_empty() {
            found.insert(format!("{place:?}"), said);
        }
    }
    assert!(found.is_empty(), "{language}: {found:#?}");
}

#[test]
fn no_screen_says_claude_in_english() {
    no_screen_says_claude(UiLanguage::EnUs);
}

#[test]
fn no_screen_says_claude_in_portuguese() {
    no_screen_says_claude(UiLanguage::PtBr);
}

/// Claude writes in Settings, and every video picked OpenAI for itself: its
/// stages, the dossier in them and the tours over them go by the video.
#[test]
fn a_video_with_its_own_writer_never_says_claude() {
    let folder = tempfile::tempdir().unwrap();
    let mut bardo = headless::showcase(folder.path());
    bardo
        .save_provider_key(Provider::OpenAi, OPENAI_KEY)
        .unwrap();
    bardo
        .set_research_provider(ResearchProvider::OpenAi)
        .unwrap();
    let astra = TextModelRef::new(TextProvider::OpenAi, "gpt-6.3-astra").unwrap();
    for channel in bardo.channels().unwrap() {
        for video in bardo.video_projects(channel.id).unwrap() {
            bardo
                .set_video_text_model(video.id, Some(astra.clone()))
                .unwrap();
        }
    }
    let (mut cx, open) = open(bardo);
    let mut screen = open(&mut cx);
    let mut found = BTreeMap::new();
    for place in ShowcasePlace::all() {
        if matches!(place, ShowcasePlace::Place(GuidePlace::Stage(_))) {
            let said = screen.naming(place, "Claude");
            if !said.is_empty() {
                found.insert(format!("{place:?}"), said);
            }
        }
    }
    assert!(found.is_empty(), "{found:#?}");

    let script = ShowcasePlace::Place(GuidePlace::Stage(Stage::Script));
    screen.naming(script, "OpenAI");
    screen.shell.update_in(screen.cx, |shell, window, cx| {
        shell.guide_event(GuideEvent::Start(TourId::Script), window, cx);
    });
    screen.cx.run_until_parked();
    let mut said = screen.seen("OpenAI");
    for _ in 0..3 {
        screen.shell.update_in(screen.cx, |shell, window, cx| {
            shell.guide_event(GuideEvent::Next, window, cx);
        });
        screen.cx.run_until_parked();
        said.extend(screen.seen("OpenAI"));
    }
    assert!(
        said.iter().any(|text| text.contains("Or OpenAI writes it")),
        "{said:#?}"
    );
}
