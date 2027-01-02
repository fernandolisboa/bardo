//! What is typed on the Dossier stage (issue #1011): each field and form
//! stays with its video, one record's words are never replaced by opening
//! another's, and an import goes on when its video is left.

use bardo_app::bardo_domain::DossierText;

use super::*;

const STAGE: Stage = Stage::Dossier;

/// One of each thing typed there on a record of its own.
struct Records {
    entries: [DossierText; 2],
    questions: [DossierText; 2],
    terms: [DossierText; 2],
    files: [DossierText; 2],
    look: DossierText,
}

impl Open<'_> {
    fn dossier(&mut self) -> Entity<crate::dossier::DossierPanel> {
        (self.screen).read_with(self.cx, |screen, _| screen.dossier.clone())
    }

    fn records(&mut self) -> Records {
        self.video(self.video, STAGE);
        self.dossier().read_with(self.cx, |panel, cx| {
            let dossier = panel.dossier_for_tests();
            let media = panel.media().read(cx);
            let [questions, terms] = [
                (dossier.questions().iter())
                    .map(|question| DossierText::Question(Said::of(&question.text)))
                    .collect::<Vec<_>>(),
                (dossier.media_terms().iter())
                    .map(|term| DossierText::Term(Said::of(&term.term)))
                    .collect(),
            ];
            let entries = dossier.entries();
            Records {
                entries: [0, 1].map(|at| DossierText::Entry(entries[at].id)),
                questions: [questions[0], questions[1]],
                terms: [terms[0], terms[1]],
                files: media.assets_for_tests().map(DossierText::Import),
                look: DossierText::Look(media.pool().read(cx).reviewed_for_tests()),
            }
        })
    }

    /// Opens the editor of `of`, as its button does, and types in it.
    fn type_for(&mut self, of: DossierText) -> String {
        self.show(TypedText::Dossier(of));
        let field = TypedText::Dossier(of);
        let was = self.holds(field).expect("its editor");
        self.put(field, TYPED);
        format!("{TYPED}{was}")
    }

    fn holds_of(&mut self, of: DossierText) -> Option<String> {
        self.holds(TypedText::Dossier(of))
    }

    fn is_kept(&self, of: DossierText) -> bool {
        self.kept(TypedText::Dossier(of)).is_some()
    }

    fn keep(&mut self) {
        (self.screen).update(self.cx, |screen, cx| screen.keep_unsaved(cx));
    }

    fn discard(&mut self, of: DossierText) {
        let panel = self.dossier();
        panel.update_in(self.cx, |panel, window, cx| panel.discard(of, window, cx));
        self.cx.run_until_parked();
    }
}

/// Every way out of the stage and back leaves each field as typed; the
/// fields of another video hold none of it.
#[gpui_kit::test]
fn everything_typed_in_a_dossier_stays_with_its_video(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    let records = e.records();
    let other = e.other();
    let all = [
        DossierText::Instruction,
        DossierText::Wish,
        DossierText::NewQuestion,
        records.questions[1],
        DossierText::NewEntry,
        records.entries[1],
        DossierText::NewTerm,
        records.terms[1],
        records.files[0],
        records.files[1],
        records.look,
    ];
    // Each in turn, those before it waiting.
    let typed = all.map(|of| {
        let field = TypedText::Dossier(of);
        let says = format!("unsaved-{}", field.code());
        let typed = e.type_for(of);
        let sent = matches!(of, DossierText::Instruction | DossierText::Wish);
        if sent {
            assert!(!e.unsaved_at(STAGE), "{of:?}: sent, never saved");
        } else {
            assert!(e.unsaved_at(STAGE), "{of:?}");
        }
        assert!(!e.notices(STAGE).contains(&says), "{of:?}: in sight");

        e.video(other, STAGE);
        assert!(e.is_kept(of), "{of:?}");
        assert!(!e.unsaved_at(STAGE), "{of:?}");
        assert_eq!(e.notices(STAGE), Vec::<String>::new(), "{of:?}");
        let there = e.holds(field);
        assert!(!there.is_some_and(|text| text.contains(TYPED)), "{of:?}");
        e.video(e.video, STAGE);
        e.show(field);
        assert_eq!(e.holds(field).as_ref(), Some(&typed), "{of:?} a video");
        e.reload();
        assert_eq!(e.holds(field).as_ref(), Some(&typed), "{of:?} a job");
        assert!(!e.notices(STAGE).contains(&says), "{of:?}: in sight");
        typed
    });

    let first = e.screen.clone();
    for way in ["a project", "a restart"] {
        if way == "a project" {
            e.another_bardo_project();
            e.video(e.video, STAGE);
        } else {
            e.reopened(STAGE);
        }
        for (of, typed) in all.iter().zip(&typed) {
            e.show(TypedText::Dossier(*of));
            assert_eq!(e.holds_of(*of).as_ref(), Some(typed), "{of:?} {way}");
        }
    }
    e.screen = first;

    for of in all {
        e.discard(of);
    }
    e.keep();
    for of in all {
        assert!(!e.is_kept(of), "{of:?}");
    }
    assert!(!e.unsaved_at(STAGE));
    e.video(other, STAGE);
    e.video(e.video, STAGE);
    assert_eq!(e.notices(STAGE), Vec::<String>::new());
    for of in all {
        let now = e.holds_of(of);
        assert!(!now.is_some_and(|text| text.contains(TYPED)), "{of:?}");
    }
}

/// An editor that several records share opens on another: what was typed
/// for the first waits, a notice says so, and its *Show* brings it back.
#[gpui_kit::test]
fn opening_another_record_replaces_nothing(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    let records = e.records();
    let pairs = [
        records.entries,
        records.questions,
        records.terms,
        records.files,
        [DossierText::NewEntry, records.entries[0]],
        [DossierText::NewTerm, records.terms[0]],
    ];
    for [one, two] in pairs {
        let typed = e.type_for(one);
        e.show(TypedText::Dossier(two));
        assert!(!e.holds_of(two).unwrap().contains(TYPED), "{two:?}");
        let field = TypedText::Dossier(one);
        assert_eq!(e.notices(STAGE), [format!("unsaved-{}", field.code())]);
        // Both wait at once, and each has its own words back.
        let second = e.type_for(two);
        let other = e.other();
        e.video(other, STAGE);
        e.video(e.video, STAGE);
        e.show(field);
        assert_eq!(e.holds_of(one), Some(typed), "{one:?}");
        e.show(TypedText::Dossier(two));
        assert_eq!(e.holds_of(two), Some(second), "{two:?}");
        for of in [one, two] {
            e.discard(of);
        }
        assert_eq!(e.notices(STAGE), Vec::<String>::new());
    }
}

/// What a text was typed for is gone: the notice has the words, to copy or
/// discard. Removed by the user on the stage, they go along.
#[gpui_kit::test]
fn words_typed_for_what_is_gone_are_left_over(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    let records = e.records();
    let question = records.questions[0];
    e.type_for(question);
    e.written("UPDATE dossier_question SET text = text || ' Then?' WHERE video_project_id = ?1");
    let field = TypedText::Dossier(question);
    assert_eq!(e.notices(STAGE), [format!("unsaved-{}", field.code())]);
    assert_eq!(e.holds(field), None, "its editor closed");
    assert!(!e.shows("dossier-question-save-0"));
    e.press_notice("discard", field);
    assert_eq!(e.notices(STAGE), Vec::<String>::new());
    assert!(!e.is_kept(question));
}

/// The words of a tab that is not on screen are said, and shown on a press.
#[gpui_kit::test]
fn words_on_another_tab_are_said(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    let records = e.records();
    let typed = e.type_for(DossierText::NewQuestion);
    e.show(TypedText::Dossier(records.entries[0]));
    let field = TypedText::Dossier(DossierText::NewQuestion);
    assert_eq!(e.notices(STAGE), [format!("unsaved-{}", field.code())]);
    e.show(field);
    assert_eq!(e.notices(STAGE), Vec::<String>::new());
    assert_eq!(e.holds(field), Some(typed));
}

/// A declaration with nothing filled is refused in the form, where its
/// button is, and the reason goes with the form.
#[gpui_kit::test]
fn a_refused_declaration_says_why_in_its_form(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    e.records();
    let file = folder.path().join("one.png");
    image::RgbImage::new(64, 64).save(&file).unwrap();
    let of = DossierText::NewImport(Said::of(&file.to_string_lossy()));
    let media = e
        .dossier()
        .read_with(e.cx, |panel, _| panel.media().clone());
    media.update_in(e.cx, |media, window, cx| {
        media.choose_for_tests(file, window, cx);
        media.press_for_tests(window, cx);
    });
    e.cx.run_until_parked();
    let refused = |e: &Open| media.read_with(e.cx, |media, _| media.refused_for_tests());
    assert!(refused(&e).is_some());
    media.update_in(e.cx, |media, window, cx| media.discard(of, window, cx));
    assert!(refused(&e).is_none());
}

/// A file being imported goes on when its video is left, and its form does
/// not come back once it is in: pressed again, it would import it twice.
#[gpui_kit::test]
fn an_import_ends_once_its_video_is_left(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    e.records();
    let files = ["one.png", "two.png"].map(|name| folder.path().join(name));
    for file in &files {
        image::RgbImage::new(64, 64).save(file).unwrap();
    }
    let of = files
        .each_ref()
        .map(|file| DossierText::NewImport(Said::of(&file.to_string_lossy())));
    let media = e
        .dossier()
        .read_with(e.cx, |panel, _| panel.media().clone());
    let choose = |e: &mut Open, file: &std::path::Path| {
        let file = file.to_owned();
        media.update_in(e.cx, |media, window, cx| {
            media.choose_for_tests(file, window, cx)
        });
        e.cx.run_until_parked();
    };
    let count = |e: &Open| -> i64 {
        let sql = "SELECT COUNT(*) FROM media_asset WHERE project_id = ?1";
        (e.raw
            .query_row(sql, [e.video.to_string()], |row| row.get(0)))
        .unwrap()
    };
    let before = count(&e);

    // Another file chosen leaves what was typed for the first.
    choose(&mut e, &files[0]);
    e.put(TypedText::Dossier(of[0]), TYPED);
    choose(&mut e, &files[1]);
    assert_eq!(e.notices(STAGE).len(), 1);
    e.show(TypedText::Dossier(of[0]));
    assert_eq!(e.holds_of(of[0]).as_deref(), Some(TYPED));

    media.update_in(e.cx, |media, window, cx| media.save_for_tests(window, cx));
    let other = e.other();
    e.screen.update_in(e.cx, |screen, window, cx| {
        screen.show_project(other, window, cx);
    });
    e.cx.run_until_parked();
    assert_eq!(count(&e), before + 1);
    assert!(!e.is_kept(of[0]));
    e.video(e.video, STAGE);
    assert_eq!(e.holds_of(of[0]), None);
    assert_eq!(e.notices(STAGE), Vec::<String>::new());
}
