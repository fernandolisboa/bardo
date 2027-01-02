//! What a change of a basis says, and who hears of it (#534).

use std::cell::Cell;
use std::rc::Rc;

use bardo_app::GuidePlace;
use bardo_app::bardo_domain::{BasisKind, Stage, UiStyle};
use gpui_kit::TestAppContext;

use super::{Said, Target};
use crate::attention_tests::shell_on;
use crate::covered_tests::Screen;
use crate::dossier::DossierChanged;

#[gpui_kit::test]
fn a_refused_basis_is_said_in_its_form_and_a_changed_one_is_told(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    let mut screen = Screen { shell, cx };
    let dossier = GuidePlace::Stage(Stage::Dossier);
    screen.open(UiStyle::Bancada, dossier, 1260., 780.);
    let projects = (screen.shell).read_with(screen.cx, |shell, _| shell.projects_for_tests());
    let media = projects.read_with(screen.cx, |projects, cx| {
        projects.dossier_for_tests().read(cx).media().clone()
    });
    let told = Rc::new(Cell::new(0));
    let heard = told.clone();
    let _listening = screen.cx.update(|_, cx| {
        cx.subscribe(&media, move |_, _: &DossierChanged, _| {
            heard.set(heard.get() + 1);
        })
    });

    // Nothing confirmed: the form keeps open and says why itself.
    media.update_in(screen.cx, |media, window, cx| {
        let [_, own] = media.assets_for_tests();
        media.open_form(Target::Existing(own), "film".into(), None, window, cx);
        media.basis = BasisKind::MyOwn;
        media.save(window, cx);
        assert!(media.form_refused(), "{:?}", media.said);
    });
    assert_eq!(told.get(), 0);

    // Put away, the form takes its refusal with it.
    media.update_in(screen.cx, |media, window, cx| {
        media.close_form(window, cx);
        assert_eq!(media.said, None);
    });

    // Declared: the render and the posts are told.
    media.update_in(screen.cx, |media, window, cx| {
        let [_, own] = media.assets_for_tests();
        media.open_form(Target::Existing(own), "film".into(), None, window, cx);
        media.basis = BasisKind::MyOwn;
        media.confirmed = true;
        media.save(window, cx);
        assert!(
            matches!(media.said, Some(Said::Done(_))),
            "{:?}",
            media.said
        );
    });
    screen.cx.run_until_parked();
    assert_eq!(told.get(), 1);
}
