//! A record of the global library has a form in the project's place and one
//! in the *Global library*: what one of them saves shows in the other, and a
//! save there does not bring back what it held before (#1008).

use bardo_app::Bardo;
use bardo_app::bardo_domain::{
    ChannelDraft, LearnedStyleDraft, LookDrawing, LookImage, PersonaDraft, PersonaId, PersonaLook,
    ProductDraft, ProjectDraft, Provider, TemplateKind, VoiceRef, WorldItemDraft, WorldKind,
};
use gpui_kit::component::input::Position;
use gpui_kit::{AppContext as _, Entity, TestAppContext, VisualTestContext};

use crate::form_tests::screen;
use crate::headless;
use crate::leaving::RecordForm;
use crate::library::LibraryScope;
use crate::personas::PersonasScreen;
use crate::products::ProductsScreen;
use crate::styles::StylesScreen;
use crate::templates::TemplatesScreen;
use crate::world::{WorldScope, WorldScreen};

fn with_project() -> Bardo {
    let bardo = headless::bardo();
    let draft = ProjectDraft {
        name: "Deep sea".into(),
        ..ProjectDraft::default()
    };
    bardo.create_project(draft).unwrap();
    bardo
}

/// The two texts of a form.
type Texts = (String, String);

type Act<S> = fn(&mut S, &mut gpui_kit::Window, &mut gpui_kit::Context<S>);

/// A form in both places, and how to type in it and read it.
struct Forms<'a, S: RecordForm> {
    project: Entity<S>,
    global: Entity<S>,
    first: fn(&S, String, &mut gpui_kit::Window, &mut gpui_kit::App),
    second: fn(&S, String, &mut gpui_kit::Window, &mut gpui_kit::App),
    read: fn(&S, &gpui_kit::App) -> Texts,
    reload: Act<S>,
    /// Accepts the question of a save of what is in use.
    accept: Act<S>,
    cx: &'a mut VisualTestContext,
}

impl<S: RecordForm> Forms<'_, S> {
    fn type_first(&mut self, at: &Entity<S>, text: &str) {
        let (type_in, text) = (self.first, text.to_owned());
        at.update_in(self.cx, |form, window, cx| type_in(form, text, window, cx));
    }

    fn type_second(&mut self, at: &Entity<S>, text: &str) {
        let (type_in, text) = (self.second, text.to_owned());
        at.update_in(self.cx, |form, window, cx| type_in(form, text, window, cx));
    }

    fn save(&mut self, at: &Entity<S>) {
        let accept = self.accept;
        at.update_in(self.cx, |form, window, cx| {
            form.save_form(window, cx);
            if form.unsaved(cx) {
                accept(form, window, cx);
            }
            assert!(!form.unsaved(cx), "saved");
        });
        self.cx.run_until_parked();
    }

    /// `at` comes back on screen.
    fn come_to(&mut self, at: &Entity<S>) {
        let reload = self.reload;
        at.update_in(self.cx, reload);
        self.cx.run_until_parked();
    }

    fn holds(&mut self, at: &Entity<S>, first: &str, second: &str, unsaved: bool, said: &str) {
        let read = self.read;
        at.read_with(self.cx, |form, cx| {
            assert_eq!(read(form, cx), (first.into(), second.into()), "{said}");
            assert_eq!(form.unsaved(cx), unsaved, "{said}");
        });
    }

    /// Both ways: `Old` and `as made` are what the record holds first.
    fn keep_to_what_is_stored(mut self) {
        let (project, global) = (self.project.clone(), self.global.clone());
        self.holds(&project, "Old", "as made", false, "the project's");
        self.holds(&global, "Old", "as made", false, "the library's");
        let mut stored = "Old".to_owned();
        for (here, there, said) in [
            (&project, &global, "changed in the project"),
            (&global, &project, "changed in the library"),
        ] {
            // Nothing typed there: it shows what is stored.
            let renamed = format!("{stored} one");
            self.type_first(here, &renamed);
            self.save(here);
            self.come_to(there);
            self.holds(there, &renamed, "as made", false, said);

            // Words typed there stay, over what is stored.
            let again = format!("{renamed} two");
            self.type_second(there, "typed there");
            self.type_first(here, &again);
            self.save(here);
            self.come_to(there);
            self.holds(there, &again, "typed there", true, said);
            self.save(there);
            self.come_to(here);
            self.holds(here, &again, "typed there", false, said);

            // Saved from another place, with no look at it before.
            stored = format!("{again} three");
            self.type_second(there, "as made");
            self.type_first(here, &stored);
            self.save(here);
            self.save(there);
            self.holds(there, &stored, "as made", false, said);
            self.come_to(here);
            self.holds(here, &stored, "as made", false, said);

            // The same text typed in both: the last save is the user's.
            self.type_first(there, "Mine");
            self.type_first(here, "Theirs");
            self.save(here);
            self.come_to(there);
            self.holds(there, "Mine", "as made", true, said);
            self.save(there);
            self.come_to(here);
            stored = "Mine".to_owned();
            self.holds(here, &stored, "as made", false, said);
        }
    }
}

/// The forms of `$screen` over `$bardo`, both on `$record`.
macro_rules! forms {
    ($screen:ident, $scope:expr, $global:expr, $bardo:expr, $record:expr, $reload:ident, $accept:expr, $cx:expr) => {{
        let (project, cx) = screen(
            $bardo,
            |bardo, window, cx| $screen::new(bardo, $scope, window, cx),
            $cx,
        );
        let bardo = project.read_with(cx, |form, _| form.app().clone());
        let global = cx.update(|window, cx| cx.new(|cx| $screen::new(bardo, $global, window, cx)));
        for form in [&project, &global] {
            form.update_in(cx, |form, window, cx| {
                form.open_record($record, window, cx);
                assert!(form.on_form() == Some($record), "it is in both lists");
            });
        }
        Forms::<$screen> {
            project,
            global,
            first: |form, text, window, cx| {
                let (field, _) = form.fields_for_tests();
                field.update(cx, |field, cx| field.set_value(text, window, cx));
            },
            second: |form, text, window, cx| {
                let (_, field) = form.fields_for_tests();
                field.update(cx, |field, cx| field.set_value(text, window, cx));
            },
            read: |form, cx| {
                let (first, second) = form.fields_for_tests();
                let first = first.read(cx).value().to_string();
                (first, second.read(cx).value().to_string())
            },
            reload: $screen::$reload,
            accept: $accept,
            cx,
        }
    }};
}

#[gpui_kit::test]
fn a_narrator_reads_the_same_in_both_places(cx: &mut TestAppContext) {
    let bardo = with_project();
    let draft = PersonaDraft {
        name: "Old".into(),
        tone: "as made".into(),
        voice: Some(VoiceRef::new(Provider::ElevenLabs, "voice-1", "Rachel").unwrap()),
        ..PersonaDraft::default()
    };
    let id = bardo.create_persona_in(None, draft).unwrap().id;
    // The project lists a global one that its channels or videos use.
    let draft = ChannelDraft {
        name: "Abyss".into(),
        niche: "deep sea".into(),
        default_persona: Some(id),
        ..ChannelDraft::default()
    };
    bardo.create_channel(draft).unwrap();
    let (project, global) = (LibraryScope::Project, LibraryScope::Global);
    let accept = PersonasScreen::accept_for_tests;
    forms!(
        PersonasScreen,
        project,
        global,
        bardo,
        id,
        reload,
        accept,
        cx
    )
    .keep_to_what_is_stored();
}

#[gpui_kit::test]
fn a_product_reads_the_same_in_both_places(cx: &mut TestAppContext) {
    let bardo = with_project();
    let draft = ProductDraft {
        name: "Old".into(),
        description: "a lamp".into(),
        audience: "as made".into(),
        ..ProductDraft::default()
    };
    let id = bardo.create_product_in(None, draft).unwrap().id;
    // Both over the global library: a project lists one only once a video of
    // it is an ad for it.
    let global = LibraryScope::Global;
    forms!(
        ProductsScreen,
        global,
        global,
        bardo,
        id,
        reload,
        |_, _, _| (),
        cx
    )
    .keep_to_what_is_stored();
}

#[gpui_kit::test]
fn a_world_item_reads_the_same_in_both_places(cx: &mut TestAppContext) {
    let bardo = with_project();
    let draft = WorldItemDraft {
        name: "Old".into(),
        appearance: "tall, grey coat".into(),
        never: "as made".into(),
        ..WorldItemDraft::default()
    };
    let made = bardo.create_world_item(None, WorldKind::Character, draft);
    let id = made.unwrap().id;
    // The project lists only its own: this is what a restored backup or
    // another way of changing an item leaves.
    let global = WorldScope::Global;
    forms!(
        WorldScreen,
        global,
        global,
        bardo,
        id,
        reload,
        |_, _, _| (),
        cx
    )
    .keep_to_what_is_stored();
}

#[gpui_kit::test]
fn a_style_reads_the_same_in_both_places(cx: &mut TestAppContext) {
    let bardo = with_project();
    let draft = LearnedStyleDraft {
        name: "Old".into(),
        render_line: "as made".into(),
        ..LearnedStyleDraft::default()
    };
    let id = bardo.create_learned_style(None, draft).unwrap().id;
    let (project, global) = (LibraryScope::Project, LibraryScope::Global);
    forms!(
        StylesScreen,
        project,
        global,
        bardo,
        id,
        reload,
        |_, _, _| (),
        cx
    )
    .keep_to_what_is_stored();
}

/// A template's save is a new version of both its texts.
#[gpui_kit::test]
fn a_template_reads_the_same_in_both_places(cx: &mut TestAppContext) {
    const KIND: TemplateKind = TemplateKind::Script;
    let mut forms = {
        let bardo = with_project();
        let (project, global) = (LibraryScope::Project, LibraryScope::Global);
        let accept = TemplatesScreen::accept_for_tests;
        forms!(
            TemplatesScreen,
            project,
            global,
            bardo,
            KIND,
            come_back,
            accept,
            cx
        )
    };
    let project = forms.project.clone();
    let bardo = project.read_with(forms.cx, |form, _| form.app().clone());
    let now = |forms: &mut Forms<TemplatesScreen>| {
        bardo.read_with(forms.cx, |bardo, _| {
            let version = bardo.current_template(KIND).unwrap();
            let body = version.body;
            (body.instructions().to_owned(), body.prompt().to_owned())
        })
    };
    let (instructions, prompt) = now(&mut forms);
    let elsewhere = |forms: &mut Forms<TemplatesScreen>, texts: (&str, &str)| {
        bardo.read_with(forms.cx, |bardo, _| {
            bardo.save_template_in(KIND, None, texts, true).unwrap();
        });
    };

    let changed = format!("{instructions} Be brief.");
    elsewhere(&mut forms, (&changed, &prompt));
    forms.come_to(&project);
    forms.holds(&project, &changed, &prompt, false, "nothing typed");

    let mine = format!("{prompt} Mine.");
    forms.type_second(&project, &mine);
    let again = format!("{changed} Be kind.");
    elsewhere(&mut forms, (&again, &prompt));
    forms.come_to(&project);
    forms.holds(&project, &again, &mine, true, "the prompt typed");

    let last = format!("{again} Be done.");
    elsewhere(&mut forms, (&last, &prompt));
    project.update_in(forms.cx, |form, window, cx| {
        form.accept_for_tests(window, cx);
    });
    assert_eq!(now(&mut forms), (last, mine), "saved with no look at it");

    // Nothing changed elsewhere: the question a save asks leaves the words
    // typed, and the place in them, as they were.
    let (_, field) = project.read_with(forms.cx, |form, _| form.fields_for_tests());
    field.update_in(forms.cx, |field, window, cx| {
        field.set_value("One\nTwo\nThree", window, cx);
        field.set_cursor_position(Position::new(1, 2), window, cx);
    });
    let place = field.read_with(forms.cx, |field, _| field.cursor());
    assert_ne!(place, 0);
    project.update_in(forms.cx, |form, window, cx| {
        form.save_for_tests(window, cx);
    });
    let after = field.read_with(forms.cx, |field, _| field.cursor());
    assert_eq!(after, place, "the caret stays");
}

/// The look has a save of its own: one kept in one place shows in the
/// other, with the description it was drawn from, unless one is typed there.
#[gpui_kit::test]
fn a_look_reads_the_same_in_both_places(cx: &mut TestAppContext) {
    let repositories = headless::repositories();
    let looks = std::sync::Arc::clone(&repositories.personas);
    let bardo = headless::over(repositories);
    let draft = PersonaDraft {
        name: "Ana".into(),
        voice: Some(VoiceRef::new(Provider::ElevenLabs, "voice-1", "Rachel").unwrap()),
        ..PersonaDraft::default()
    };
    let id = bardo.create_persona_in(None, draft).unwrap().id;
    let draw = |description: &str| {
        looks.save_look(&look(id, description)).unwrap();
    };
    draw("a tall woman");
    let make = |bardo, window: &mut gpui_kit::Window, cx: &mut gpui_kit::Context<_>| {
        PersonasScreen::new(bardo, LibraryScope::Global, window, cx)
    };
    let (form, cx) = screen(bardo, make, cx);
    let reads = |cx: &mut VisualTestContext, description: &str, unsaved: bool| {
        form.update_in(cx, |form, window, cx| {
            form.reload(window, cx);
            let field = form.look_for_tests(cx);
            assert_eq!(field.read(cx).value(), description);
            assert_eq!(form.unsaved(cx), unsaved, "{description}");
        });
    };
    reads(cx, "a tall woman", false);
    draw("a short man");
    reads(cx, "a short man", false);
    form.update_in(cx, |form, window, cx| {
        let field = form.look_for_tests(cx);
        field.update(cx, |field, cx| field.set_value("an old sailor", window, cx));
    });
    draw("a tall woman");
    reads(cx, "an old sailor", true);
}

fn look(id: PersonaId, description: &str) -> PersonaLook {
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbImage::new(832, 1248)
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let drawing = LookDrawing {
        description: description.into(),
        ..LookDrawing::default()
    };
    let image = LookImage::check(png.into_inner()).unwrap();
    PersonaLook::drawn(id, image, drawing, false, std::time::SystemTime::now())
}
