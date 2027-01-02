//! Excerpts for commentary (#479): declared, picked, described, measured,
//! and followed through renders, exports, the record and a new narration.

use std::time::SystemTime;

use bardo_domain::{
    Alignment, AspectRatio, BasisKind, CharTiming, Decibels, DeclarationDraft, DeclarationError,
    ExcerptMix, ExcerptSound, ExportFiles, Network, ScriptText, WordTimings,
};
use bardo_media::ffmpeg::{AudioTrack, ClipSource, MediaInfo, VideoStream};

use super::*;
use crate::editor::EditAction;
use crate::export::tests::{Setup, generated, rendered, target, unrendered_in, unrendered_with};
use crate::render::tests::{checked, render_all};
use crate::scenes::tests::{Harness, done};
use crate::{DeclaredImportError, ExportError};

const WORK: &str = "Nosferatu, F. W. Murnau, 1922";
/// The film: 1000 seconds.
const LENGTH: u64 = 1000;

fn secs(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

fn stretch(start: u64, end: u64) -> SourceRange {
    SourceRange {
        start: secs(start),
        end: secs(end),
    }
}

fn draft(basis: BasisKind, detail: &str) -> DeclarationDraft {
    DeclarationDraft {
        basis,
        detail: detail.into(),
        credit_line: "Nosferatu (1922), directed by F. W. Murnau".into(),
        notice: String::new(),
        confirmed: true,
    }
}

fn commentary() -> DeclarationDraft {
    draft(BasisKind::Commentary, WORK)
}

fn file(s: &Setup, dir: &tempfile::TempDir, name: &str) -> std::path::PathBuf {
    let path = dir.path().join(format!("{name}.mp4"));
    std::fs::write(&path, name).unwrap();
    s.h.media.probes.lock().unwrap().insert(
        name.into(),
        MediaInfo {
            duration: secs(LENGTH),
            video: Some(VideoStream {
                codec: "h264".into(),
                width: 1440,
                height: 1080,
                frame_rate: (24, 1),
            }),
            audio: None,
        },
    );
    path
}

/// A film declared as commentary, looked at: it has a sound or is `silent`.
fn looked_at(s: &Setup, silent: bool) -> MediaAsset {
    let film = declared(s, "film", &commentary());
    let file = bardo_domain::FootageFile {
        asset: film.id,
        owner: film.owner,
        fingerprint: "film".into(),
        silent,
    };
    assert!(s.app.footage.save_footage_file(&file).unwrap());
    film
}

/// The track of the excerpts' own sound in what the preview plays.
fn own_sound(editor: &Editor) -> Option<AudioTrack> {
    editor.preview_plan().unwrap().audio.get(3).cloned()
}

fn cut_fingerprint(s: &Setup, editor: &Editor) -> String {
    s.app
        .cut_fingerprint(editor.view(), AspectRatio::Landscape)
        .unwrap()
}

/// A declared file, `draft` being what it is.
fn declared(s: &Setup, name: &str, draft: &DeclarationDraft) -> MediaAsset {
    let dir = tempfile::tempdir().unwrap();
    let path = file(s, &dir, name);
    s.app
        .declared_import(s.project.id)
        .unwrap()
        .run(&path, draft)
        .unwrap()
}

fn opened(s: &Setup) -> Editor {
    let mut editor = s.app.open_editor(s.project.id).unwrap();
    let deadline = std::time::Instant::now() + secs(10);
    loop {
        s.app.refresh_editor(&mut editor).unwrap();
        if !editor.view().is_building() {
            return editor;
        }
        assert!(std::time::Instant::now() < deadline, "proxies settle");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn excerpts(editor: &Editor) -> &EditorExcerpts {
    editor.view().excerpts.as_ref().unwrap()
}

fn on_cut(editor: &Editor) -> &ExcerptsNotice {
    excerpts(editor).on_cut.as_ref().unwrap()
}

/// A film with one excerpt over the voice at the start of the cut.
fn placed(s: &Setup) -> (MediaAsset, Editor, CommentaryExcerptId) {
    let film = declared(s, "film", &commentary());
    let mut editor = opened(s);
    editor.seek(Duration::ZERO);
    let id = s
        .app
        .place_excerpt(&mut editor, film.id, stretch(100, 102), Placing::OverVoice)
        .unwrap()
        .unwrap();
    (film, editor, id)
}

#[test]
fn a_video_without_such_footage_says_nothing_of_excerpts() {
    let s = unrendered_with(&[]);
    declared(
        &s,
        "kit",
        &draft(BasisKind::PressKit, "https://press.example.com"),
    );
    let editor = opened(&s);
    assert_eq!(editor.view().excerpts, None);
    let review = checked(&s.app, s.project.id);
    assert_eq!(review.excerpts, None);
}

#[test]
fn commentary_is_footage_of_a_named_work() {
    let s = unrendered_with(&[]);
    let dir = tempfile::tempdir().unwrap();
    let path = file(&s, &dir, "film");
    let import = s.app.declared_import(s.project.id).unwrap();
    let said = |draft: &DeclarationDraft| import.run(&path, draft).unwrap_err();
    assert!(matches!(
        said(&draft(BasisKind::Commentary, "  ")),
        DeclaredImportError::Declaration(DeclarationError::Work)
    ));

    let picture = dir.path().join("poster.png");
    std::fs::write(&picture, "poster").unwrap();
    s.h.media.probes.lock().unwrap().insert(
        "poster".into(),
        MediaInfo {
            duration: Duration::ZERO,
            video: Some(VideoStream {
                codec: "png".into(),
                width: 2000,
                height: 3000,
                frame_rate: (25, 1),
            }),
            audio: None,
        },
    );
    assert!(matches!(
        import.run(&picture, &commentary()),
        Err(DeclaredImportError::FootageOnly)
    ));
}

#[test]
fn such_footage_goes_on_the_cut_in_excerpts_only() {
    let h = Harness::new();
    *h.speech.length.lock().unwrap() = secs(20);
    let s = unrendered_in(h, &[]);
    let film = declared(&s, "film", &commentary());
    let mut editor = opened(&s);
    assert!(excerpts(&editor).takes(film.id));
    assert_eq!(excerpts(&editor).work(film.id), WORK);
    assert_eq!(excerpts(&editor).on_cut, None);
    let before = editor.view().timeline.clone().unwrap();

    let whole = EditAction::Place {
        asset: film.id,
        track: bardo_domain::Track::Video,
    };
    assert!(matches!(
        s.app.edit(&mut editor, whole),
        Err(EditorError::InExcerpts)
    ));
    let part = EditAction::PlaceStretch {
        asset: film.id,
        stretch: stretch(0, 10),
    };
    assert!(matches!(
        s.app.edit(&mut editor, part),
        Err(EditorError::InExcerpts)
    ));
    assert_eq!(editor.view().timeline.as_ref(), Some(&before));

    // Over the voice, the video is as long as it was.
    let id = s
        .app
        .place_excerpt(&mut editor, film.id, stretch(100, 102), Placing::OverVoice)
        .unwrap()
        .unwrap();
    let over = editor.view().timeline.clone().unwrap();
    assert_eq!(over.duration(), before.duration());
    let notice = on_cut(&editor);
    assert_eq!(notice.rows.len(), 1);
    assert_eq!(notice.rows[0].id, id);
    assert_eq!(notice.rows[0].work, WORK);
    assert_eq!(notice.rows[0].length, secs(2));

    // In a pause, everything after moves later.
    s.app
        .place_excerpt(&mut editor, film.id, stretch(300, 303), Placing::InPause)
        .unwrap()
        .unwrap();
    let paused = editor.view().timeline.clone().unwrap();
    assert_eq!(paused.duration(), before.duration() + secs(3));
    assert_eq!(on_cut(&editor).measures.count, 2);
    assert_eq!(on_cut(&editor).measures.works, 1);

    // One step back each, and the excerpt stays in the list.
    s.app.edit(&mut editor, EditAction::Undo).unwrap();
    assert_eq!(editor.view().timeline.as_ref(), Some(&over));
    assert_eq!(excerpts(&editor).off_cut.len(), 1);
}

#[test]
fn what_is_said_of_an_excerpt_quiets_its_warnings_and_undo_keeps_it() {
    let s = unrendered_with(&[]);
    let (_, mut editor, id) = placed(&s);
    let warned = |editor: &Editor| {
        on_cut(editor)
            .warnings_of(id)
            .map(|warning| s.app.excerpt_warning_text(warning))
            .collect::<Vec<_>>()
    };
    let nothing_said = warned(&editor);
    assert!(nothing_said.contains(&s.app.text(Text::ExcerptNoSentence).into_owned()));
    assert!(nothing_said.contains(&s.app.text(Text::ExcerptNoPurpose).into_owned()));

    let (near, count) = {
        let (sentences, count) = excerpts(&editor).sentences_for(id);
        (sentences[0].tie(), count)
    };
    assert!(count >= 1);
    let purpose = Purpose::new(Some(PurposeKind::Criticised), "The shadow comes first").unwrap();
    s.app
        .describe_excerpt(&mut editor, id, purpose.clone(), vec![near.clone()])
        .unwrap();
    assert!(warned(&editor).is_empty(), "{:?}", warned(&editor));
    assert_eq!(on_cut(&editor).rows[0].held[0].text, near.text);

    // Taken off in one step, it keeps what was said and goes back.
    s.app.take_excerpt_off(&mut editor, id).unwrap();
    assert_eq!(excerpts(&editor).on_cut, None);
    let off = &excerpts(&editor).off_cut[0];
    assert_eq!(off.excerpt.purpose, purpose);
    assert_eq!(off.back_at.as_ref().unwrap().text, near.text);
    assert_eq!(off.length(), secs(2));
    let staying = s.app.put_excerpts_back(&mut editor, &[id]).unwrap();
    assert!(staying.is_empty());
    assert_eq!(on_cut(&editor).rows[0].id, id);
}

#[test]
fn an_excerpt_over_another_says_what_it_covered() {
    let h = Harness::new();
    *h.speech.length.lock().unwrap() = secs(20);
    let s = unrendered_in(h, &[]);
    let film = declared(&s, "film", &commentary());
    let mut editor = opened(&s);
    let mut place = |at: u64, from: u64, length: u64| {
        editor.seek(secs(at));
        let before = excerpts(&editor).clone();
        let id = s
            .app
            .place_excerpt(
                &mut editor,
                film.id,
                stretch(from, from + length),
                Placing::OverVoice,
            )
            .unwrap()
            .unwrap();
        excerpts(&editor).covered_since(&before, &[id])
    };
    assert_eq!(place(2, 10, 2), CoveredExcerpts::default());
    assert_eq!(place(6, 30, 4), CoveredExcerpts::default());
    let covered = place(1, 60, 6);
    assert_eq!(covered, CoveredExcerpts { whole: 1, part: 1 });
    let said = s.app.covered_text(covered).unwrap();
    assert!(said.contains(&*s.app.text(Text::ExcerptsCoveredOne)));
    assert!(said.contains(&*s.app.text(Text::ExcerptsPartCoveredOne)));
    assert_eq!(s.app.covered_text(CoveredExcerpts::default()), None);
}

#[test]
fn a_review_gives_each_excerpt_one_line_and_names_only_the_first() {
    let h = Harness::new();
    *h.speech.length.lock().unwrap() = secs(20);
    let s = unrendered_in(h, &[]);
    let film = declared(&s, "film", &commentary());
    let mut editor = opened(&s);
    for from in 0..6 {
        editor.seek(secs(from * 3));
        s.app
            .place_excerpt(
                &mut editor,
                film.id,
                stretch(from * 100, from * 100 + 1),
                Placing::OverVoice,
            )
            .unwrap()
            .unwrap();
    }
    let notice = on_cut(&editor);
    assert!(notice.warnings.len() >= 12);
    let review = s.app.excerpt_review(notice);
    let numbers: Vec<usize> = (review.lines.iter())
        .filter_map(|(of, _)| of.map(|(number, _)| number))
        .collect();
    assert_eq!(numbers, [1, 2, 3, 4]);
    let first = &review.lines.iter().find(|(of, _)| of.is_some()).unwrap().1;
    assert!(first.contains(&*s.app.text(Text::ExcerptNoSentence)));
    assert!(first.contains(&*s.app.text(Text::ExcerptNoPurpose)));
    assert_eq!(
        review.more,
        Some(s.app.text_with(Text::ExcerptsMoreMany, &[("n", "2")]))
    );
}

#[test]
fn an_excerpt_with_no_sentence_has_no_place_to_go_back_to() {
    let s = unrendered_with(&[]);
    let (_, mut editor, id) = placed(&s);
    assert!(matches!(
        s.app.remove_excerpt(&mut editor, id),
        Err(EditorError::ExcerptOnCut)
    ));
    s.app.take_excerpt_off(&mut editor, id).unwrap();
    assert_eq!(
        s.app.put_excerpts_back(&mut editor, &[id]).unwrap(),
        vec![id]
    );
    assert_eq!(excerpts(&editor).on_cut, None);

    // Once removed, an undo cannot bring it back.
    s.app.remove_excerpt(&mut editor, id).unwrap();
    assert!(excerpts(&editor).all.is_empty());
    let cut = editor.view().timeline.clone();
    assert!(matches!(
        s.app.edit(&mut editor, EditAction::Undo),
        Err(EditorError::ExcerptGone)
    ));
    assert_eq!(editor.view().timeline, cut);
}

#[test]
fn the_limits_are_the_users_and_none_is_a_limit_too() {
    let s = unrendered_with(&[]);
    let mut app = s.app;
    let marked = app.marked_excerpt(stretch(0, 20), secs(100));
    assert_eq!(marked.too_long, Some(15));
    assert_eq!(marked.too_much, Some(10));
    assert_eq!(app.marked_excerpt_notes(&marked).len(), 2);
    app.set_excerpt_limit(ExcerptLimit::Length, None).unwrap();
    app.set_excerpt_limit(ExcerptLimit::Share, Some(20))
        .unwrap();
    let marked = app.marked_excerpt(stretch(0, 20), secs(100));
    assert_eq!((marked.too_long, marked.too_much), (None, None));
    assert_eq!(app.excerpt_limits().get(ExcerptLimit::Length), None);
}

#[test]
fn declaring_footage_on_the_cut_makes_each_clip_an_excerpt() {
    let s = unrendered_with(&[]);
    let kit = draft(BasisKind::PressKit, "https://press.example.com");
    let film = declared(&s, "film", &kit);
    let mut editor = opened(&s);
    s.app
        .edit(
            &mut editor,
            EditAction::PlaceStretch {
                asset: film.id,
                stretch: stretch(10, 14),
            },
        )
        .unwrap();
    render_all(&s.app, s.project.id);
    let current = |s: &Setup| {
        let review = s.app.render_review(s.project.id).unwrap();
        (review.targets.iter())
            .filter(|target| target.last.is_some())
            .map(|target| (target.last_current, target.basis_changed))
            .collect::<BTreeSet<_>>()
    };
    assert_eq!(current(&s), BTreeSet::from([(true, false)]));

    s.app
        .declare_basis(s.project.id, film.id, &commentary())
        .unwrap();
    let editor = opened(&s);
    let notice = on_cut(&editor);
    assert_eq!(notice.rows.len(), 1);
    assert_eq!(notice.rows[0].length, secs(4));
    let media = s.app.dossier_media(s.project.id).unwrap();
    assert_eq!(media.declared[0].excerpts, 1);
    // The picture is the same, the render out of date all the same.
    assert_eq!(current(&s), BTreeSet::from([(false, true)]));

    render_all(&s.app, s.project.id);
    assert_eq!(current(&s), BTreeSet::from([(true, false)]));
    // And back: it is no excerpt any more.
    s.app.declare_basis(s.project.id, film.id, &kit).unwrap();
    assert_eq!(opened(&s).view().excerpts, None);
    assert_eq!(current(&s), BTreeSet::from([(false, true)]));
}

#[test]
fn removing_the_footage_forgets_its_excerpts_and_leaves_what_a_render_kept() {
    let s = unrendered_with(&[]);
    let (film, mut editor, id) = placed(&s);
    render_all(&s.app, s.project.id);
    s.app.take_excerpt_off(&mut editor, id).unwrap();
    drop(editor);
    s.app.remove_declared_import(s.project.id, film.id).unwrap();
    assert_eq!(opened(&s).view().excerpts, None);
    let kept = s.app.kept_records(s.project.id).unwrap();
    assert!(!kept.is_empty());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("record.txt");
    s.app.save_record(s.project.id, &kept[0], &path).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains(&format!("1. {WORK}")), "{text}");
    let removed = s
        .app
        .text_with(Text::ExcerptsRecordRemoved, &[("file", "film.mp4")]);
    assert!(text.contains(&removed), "{text}");
}

#[test]
fn the_record_goes_with_the_export_and_follows_what_is_said() {
    let s = unrendered_with(&[]);
    let (_, mut editor, id) = placed(&s);
    render_all(&s.app, s.project.id);
    let view = generated(&s);
    assert_eq!(view.excerpts().len(), 1, "both files show the same");
    assert_eq!(view.excerpts()[0].0.len(), 2);
    let export = |s: &Setup| -> Result<(), ExportError> {
        let view = s.app.export_view(s.project.id)?;
        done(&s.app, s.app.start_export(&view, &[Network::YouTube])?);
        Ok(())
    };
    export(&s).unwrap();
    let written = || {
        String::from_utf8(
            s.exports
                .read(
                    &view.package,
                    Network::YouTube,
                    crate::export::EXCERPTS_FILE,
                )
                .unwrap(),
        )
        .unwrap()
    };
    let text = written();
    let said = |text: Text| s.app.text(text).into_owned();
    assert!(text.starts_with(&said(Text::ExcerptsRecordTitle)), "{text}");
    assert!(text.contains(&said(Text::ExcerptsRecordCommentedNone)));
    assert!(text.contains("The probe nobody found.mp4"), "{text}");
    assert!(text.ends_with("\r\n") && !text.replace("\r\n", "").contains('\n'));
    let current =
        || target(&s.app.export_view(s.project.id).unwrap(), Network::YouTube).last_current;
    assert!(current());

    // Said of the excerpt later, it is in the next one: the video is not
    // rendered again for it.
    let near = excerpts(&editor).sentences_for(id).0[0].tie();
    let purpose = Purpose::new(None, "The shadow\ncomes first").unwrap();
    s.app
        .describe_excerpt(&mut editor, id, purpose, vec![near.clone()])
        .unwrap();
    assert!(!current());
    let review = s.app.render_review(s.project.id).unwrap();
    assert!((review.targets.iter()).all(|target| target.last.is_none() || target.last_current));
    export(&s).unwrap();
    let text = written();
    assert!(text.contains("The shadow comes first"), "{text}");
    assert!(text.contains(&near.text), "{text}");
    assert!(current());

    // A cut that shows none leaves no record behind.
    s.app.take_excerpt_off(&mut editor, id).unwrap();
    render_all(&s.app, s.project.id);
    export(&s).unwrap();
    assert!(!s.exports.exists(
        &view.package,
        Network::YouTube,
        crate::export::EXCERPTS_FILE
    ));
    assert!(s.app.kept_records(s.project.id).unwrap().is_empty());
}

#[test]
fn a_new_narration_keeps_the_excerpts_off_the_cut() {
    let s = unrendered_with(&[]);
    let (_, mut editor, id) = placed(&s);
    let near = excerpts(&editor).sentences_for(id).0[0].tie();
    s.app
        .describe_excerpt(&mut editor, id, Purpose::default(), vec![near])
        .unwrap();
    done(
        &s.app,
        s.app
            .generate_narration(
                s.project.id,
                crate::scenes::tests::agreed(&s.app, &s.project),
                crate::BudgetConsent::Ask,
            )
            .unwrap(),
    );
    let editor = s.app.open_editor(s.project.id).unwrap();
    let excerpts = excerpts(&editor);
    assert_eq!(excerpts.on_cut, None);
    assert_eq!(excerpts.off_cut[0].excerpt.id, id);
}

#[test]
fn nothing_is_said_of_a_render_with_no_excerpt() {
    let s = rendered();
    let view = generated(&s);
    assert!(view.excerpts().is_empty());
    assert!(view.records.is_empty());
}

#[test]
fn an_excerpt_in_a_pause_plays_its_sound_and_the_user_turns_it_off() {
    let s = unrendered_with(&[]);
    let film = looked_at(&s, false);
    let mut editor = opened(&s);
    assert_eq!(excerpts(&editor).has_sound(film.id), Some(true));
    let before = cut_fingerprint(&s, &editor);
    editor.seek(Duration::ZERO);
    let place = |editor: &mut Editor, placing| {
        s.app
            .place_excerpt(editor, film.id, stretch(300, 303), placing)
            .unwrap()
            .unwrap()
    };
    let id = place(&mut editor, Placing::InPause);
    let track = own_sound(&editor).unwrap();
    assert_eq!((track.gain_db, track.duck), (0.0, None));
    let clip = &track.clips[0];
    assert_eq!((clip.start, clip.duration), (secs(300), secs(3)));
    assert!(clip.clocked && clip.source.ends_with(&film.file));
    assert_eq!(clip.fade_in, bardo_domain::EXCERPT_FADE);
    // Its picture is read by the clock its sound is.
    let plan = editor.preview_plan().unwrap();
    assert!(matches!(plan.video[0].source, ClipSource::Piece(_)));
    assert!(on_cut(&editor).rows[0].clips[0].heard);

    let on = cut_fingerprint(&s, &editor);
    let quiet = ExcerptSound {
        on: true,
        gain: Decibels::from_tenths(-60),
    };
    let set = |editor: &mut Editor, sound| {
        let set = EditAction::SetExcerptSound { excerpt: id, sound };
        s.app.edit(editor, set).unwrap();
    };
    set(&mut editor, quiet);
    assert_eq!(own_sound(&editor).unwrap().clips[0].gain_db, -6.0);
    assert_eq!(excerpts(&editor).get(id).unwrap().sound, quiet);
    let off = ExcerptSound { on: false, ..quiet };
    set(&mut editor, off);
    assert_eq!(own_sound(&editor), None);
    assert!(!on_cut(&editor).rows[0].clips[0].heard);
    let silent = cut_fingerprint(&s, &editor);
    assert!(silent != on && silent != before);
    s.app.edit(&mut editor, EditAction::Undo).unwrap();
    s.app.edit(&mut editor, EditAction::Undo).unwrap();
    assert_eq!(cut_fingerprint(&s, &editor), on);

    // Muted in the mix it is as if none were heard; it is kept so.
    let mute = |muted| {
        EditAction::SetExcerptMix(ExcerptMix {
            gain: Decibels::from_tenths(-30),
            muted,
        })
    };
    s.app.edit(&mut editor, mute(true)).unwrap();
    assert_eq!(own_sound(&editor), None);
    assert_eq!(cut_fingerprint(&s, &editor), silent);
    drop(editor);
    let mut editor = opened(&s);
    assert_eq!(own_sound(&editor), None);
    s.app.edit(&mut editor, mute(false)).unwrap();
    assert_eq!(own_sound(&editor).unwrap().gain_db, -3.0);

    // Off the cut and back, it sounds as it did.
    set(&mut editor, quiet);
    let said = excerpts(&editor).sentences_for(id).0[0].tie();
    s.app
        .describe_excerpt(&mut editor, id, Purpose::default(), vec![said])
        .unwrap();
    s.app.take_excerpt_off(&mut editor, id).unwrap();
    assert_eq!(own_sound(&editor), None);
    s.app.put_excerpts_back(&mut editor, &[id]).unwrap();
    assert_eq!(own_sound(&editor).unwrap().clips[0].gain_db, -6.0);

    // Over the voice, two would speak at once.
    let over = place(&mut editor, Placing::OverVoice);
    assert_eq!(
        excerpts(&editor).get(over).unwrap().sound,
        ExcerptSound::default()
    );
}

#[test]
fn a_file_with_no_sound_plays_none_and_changes_no_plan() {
    let s = unrendered_with(&[]);
    let film = looked_at(&s, true);
    let mut editor = opened(&s);
    assert_eq!(excerpts(&editor).has_sound(film.id), Some(false));
    s.app
        .place_excerpt(&mut editor, film.id, stretch(300, 303), Placing::InPause)
        .unwrap();
    assert_eq!(own_sound(&editor), None);
    assert!(!on_cut(&editor).rows[0].clips[0].heard);
    let plan = editor.preview_plan().unwrap();
    assert!(matches!(plan.video[0].source, ClipSource::Video(_)));
    assert!(!serde_json::to_string(&plan).unwrap().contains("clocked"));

    // One nobody looked at yet is not taken for either.
    let sounds = |sounds: &[(MediaAssetId, bool)]| EditorExcerpts {
        sounds: sounds.to_vec(),
        ..excerpts(&editor).clone()
    };
    assert!(!sounds(&[(film.id, false)]).is_unheard_of());
    assert!(sounds(&[]).is_unheard_of());
    assert_eq!(sounds(&[]).has_sound(film.id), None);
}

#[test]
fn turning_its_sound_off_outdates_the_render_and_the_record_follows_the_render() {
    let s = unrendered_with(&[]);
    let film = looked_at(&s, false);
    let mut editor = opened(&s);
    editor.seek(Duration::ZERO);
    let id = s
        .app
        .place_excerpt(&mut editor, film.id, stretch(300, 302), Placing::InPause)
        .unwrap()
        .unwrap();
    let said = |heard| {
        render_all(&s.app, s.project.id);
        let kept = s.app.kept_records(s.project.id).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("record.txt");
        s.app.save_record(s.project.id, &kept[0], &path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains(&*s.app.text(heard)), "{text}");
    };
    let current = || {
        let review = s.app.render_review(s.project.id).unwrap();
        (review.targets.iter()).all(|target| target.last.is_none() || target.last_current)
    };
    said(Text::ExcerptsRecordHeard);
    assert!(current());
    let off = EditAction::SetExcerptSound {
        excerpt: id,
        sound: ExcerptSound::default(),
    };
    s.app.edit(&mut editor, off).unwrap();
    assert!(!current());
    said(Text::ExcerptsRecordNotHeard);
    assert!(current());
}

#[test]
fn a_tie_follows_its_sentence_into_a_version_adapted_in_smaller_pieces() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    let text = "It is old. Dr. Voss kept one.";
    let timed = text.chars().enumerate().map(|(at, c)| CharTiming {
        text: c.to_string(),
        start: Duration::from_millis(at as u64 * 100),
        end: Duration::from_millis(at as u64 * 100 + 100),
    });
    let alignment = Alignment {
        chars: timed.collect(),
    };
    let narration = Narration {
        text: ScriptText::new(text).unwrap(),
        words: WordTimings::from_alignment(text, &alignment),
        ..app.narrations.narration(project.id).unwrap().unwrap()
    };
    let asset = MediaAssetId::new();
    let mut excerpt = CommentaryExcerpt::picked(
        project.id,
        asset,
        SourceRange {
            start: Duration::ZERO,
            end: Duration::from_secs(2),
        },
        Placing::OverVoice,
        std::time::SystemTime::UNIX_EPOCH,
    );
    excerpt.ties = vec![TiedSentence {
        text: "Dr. Voss kept one.".into(),
        place: 1,
    }];
    // The plan has a scene after `Dr.`, so the version is adapted by these.
    let whole = sentences(&narration);
    let (old, kept) = (whole[0].clone(), whole[1].clone());
    let (title, rest) = (kept.words.start, kept.words.end);
    let spoken = [
        old,
        Sentence {
            words: title..title + 1,
            ..kept.clone()
        },
        Sentence {
            words: title + 1..rest,
            ..kept
        },
    ];
    let copied = copied_excerpts(
        &[excerpt],
        VideoProjectId::new(),
        &[(asset, MediaAssetId::new())].into(),
        &narration,
        &spoken,
        &[
            "É velha.".into(),
            "O Dr.".into(),
            "Voss guardou uma.".into(),
        ],
    );
    assert_eq!(
        copied[0].ties,
        [TiedSentence {
            text: "O Dr. Voss guardou uma.".into(),
            place: 1,
        }]
    );
}
