//! Declared imports (#439): imported with a declaration, kept out of the
//! media bin and the cut until attribution, declared for footage imported
//! before, removed, and copied into a version.

use std::path::PathBuf;
use std::time::Duration;

use bardo_domain::{
    AssetSource, BasisKind, DeclarationDraft, DeclarationError, LicenceCode, LicenceRecord,
    LicenceRecordId, MediaAsset, MediaAssetId, MediaKind, MediaRightsRepository, PictureSize,
    ProfileRepository, Track, VideoProjectId,
};
use bardo_media::ffmpeg::{AudioStream, MediaInfo, VideoStream};

use super::*;
use crate::editor::{EditAction, Editor, EditorError};
use crate::scenes::tests::Harness;

fn draft(basis: BasisKind, detail: &str) -> DeclarationDraft {
    DeclarationDraft {
        basis,
        detail: detail.into(),
        credit_line: "Courtesy of the studio".into(),
        notice: "Not endorsed by the studio.".into(),
        confirmed: true,
    }
}

fn kit() -> DeclarationDraft {
    draft(BasisKind::PressKit, "https://press.example.com/kit")
}

fn still(codec: &str, width: u32, height: u32) -> MediaInfo {
    MediaInfo {
        duration: Duration::ZERO,
        video: Some(VideoStream {
            codec: codec.into(),
            width,
            height,
            frame_rate: (25, 1),
        }),
        audio: None,
    }
}

fn footage(seconds: u64) -> MediaInfo {
    MediaInfo {
        duration: Duration::from_secs(seconds),
        video: Some(VideoStream {
            codec: "h264".into(),
            width: 1920,
            height: 1080,
            frame_rate: (30, 1),
        }),
        audio: Some(AudioStream {
            codec: "aac".into(),
            sample_rate: 48_000,
            channels: 2,
        }),
    }
}

/// A file outside the project, probed (by its contents) as `info`.
fn file(h: &Harness, dir: &tempfile::TempDir, name: &str, info: Option<MediaInfo>) -> PathBuf {
    let path = dir.path().join(name);
    std::fs::write(&path, name.as_bytes()).unwrap();
    if let Some(info) = info {
        h.media.probes.lock().unwrap().insert(name.into(), info);
    }
    path
}

fn settle(app: &Bardo, editor: &mut Editor) {
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    loop {
        app.refresh_editor(editor).unwrap();
        if !editor.view().is_building() {
            return;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "proxies never settled"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn in_bin(editor: &Editor, asset: MediaAssetId) -> bool {
    editor
        .view()
        .media
        .iter()
        .any(|media| media.asset.id == asset)
}

#[test]
fn a_declared_picture_is_kept_with_its_declaration_and_waits_for_credits() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    let dir = tempfile::tempdir().unwrap();
    let path = file(&h, &dir, "Box art.PNG", Some(still("png", 2000, 3000)));

    let asset = app
        .declared_import(project.id)
        .unwrap()
        .run(&path, &kit())
        .unwrap();
    assert_eq!(asset.kind, MediaKind::Picture);
    assert_eq!(asset.source, AssetSource::Imported);
    assert_eq!(asset.duration, Duration::ZERO);
    assert_eq!(asset.picture, Some(PictureSize::new(2000, 3000)));
    assert_eq!(asset.name, "Box art.PNG");
    assert!(h.files.exists(project.id, &asset.file));

    let media = app.dossier_media(project.id).unwrap();
    assert_eq!(media.declared.len(), 1);
    let item = &media.declared[0];
    assert_eq!(item.asset.id, asset.id);
    assert_eq!(
        item.declaration.basis,
        bardo_domain::Basis::PressKit {
            address: "https://press.example.com/kit".into()
        }
    );
    assert_eq!(item.declaration.credit_line, "Courtesy of the studio");
    assert!(item.held_back() && !item.on_cut);
    assert!(media.own_footage.is_empty());

    let editor = app.open_editor(project.id).unwrap();
    assert!(!in_bin(&editor, asset.id), "not in the bin before credits");
}

#[test]
fn a_declaration_that_cannot_be_kept_copies_nothing() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    let dir = tempfile::tempdir().unwrap();
    let path = file(&h, &dir, "kit.jpg", Some(still("mjpeg", 800, 600)));
    let import = app.declared_import(project.id).unwrap();

    let mut unconfirmed = kit();
    unconfirmed.confirmed = false;
    let mut no_credit = kit();
    no_credit.credit_line = " ".into();
    for (draft, error) in [
        (unconfirmed, DeclarationError::NotConfirmed),
        (
            draft(BasisKind::PublisherRules, "the studio's site"),
            DeclarationError::Address,
        ),
        (
            draft(BasisKind::Permission, ""),
            DeclarationError::GrantedBy,
        ),
        (no_credit, DeclarationError::CreditLine),
    ] {
        let refused = import.run(&path, &draft).unwrap_err();
        assert!(
            matches!(refused, DeclaredImportError::Declaration(e) if e == error),
            "{refused:?}"
        );
        assert_eq!(refused.message(), declaration_message(error));
    }
    assert!(app.dossier_media(project.id).unwrap().declared.is_empty());
    assert!(h.db.media_assets(project.id).unwrap().is_empty());
}

#[test]
fn only_jpeg_png_and_webp_pictures_and_footage_are_declared() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    let dir = tempfile::tempdir().unwrap();
    let import = app.declared_import(project.id).unwrap();
    let run = |name: &str, info: Option<MediaInfo>| import.run(&file(&h, &dir, name, info), &kit());

    let song = MediaInfo {
        video: None,
        ..footage(30)
    };
    for (name, info) in [
        ("song.mp3", Some(song)),
        ("logo.gif", Some(still("gif", 400, 400))),
        ("scan.tiff", Some(still("tiff", 400, 400))),
        ("notes.txt", None),
    ] {
        let refused = run(name, info).unwrap_err();
        assert!(
            matches!(refused, DeclaredImportError::Unsupported(_)),
            "{name}: {refused:?}"
        );
    }
    let huge = run("huge.png", Some(still("png", 12_001, 400))).unwrap_err();
    assert!(matches!(huge, DeclaredImportError::TooLarge));
    assert_eq!(huge.message(), Text::DeclaredTooLarge);
    assert!(
        h.db.media_assets(project.id).unwrap().is_empty(),
        "nothing refused is kept"
    );
    assert!(
        h.files
            .names(project.id)
            .iter()
            .all(|name| !name.starts_with("media-"))
    );

    let webp = run("cover.webp", Some(still("webp", 12_000, 400))).unwrap();
    assert_eq!(webp.kind, MediaKind::Picture);
    let trailer = run("trailer.mp4", Some(footage(42))).unwrap();
    assert_eq!(trailer.kind, MediaKind::Video);
    assert_eq!(trailer.duration, Duration::from_secs(42));
}

#[test]
fn footage_imported_before_is_the_users_own_until_another_basis_is_declared() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    let dir = tempfile::tempdir().unwrap();
    let path = file(&h, &dir, "gameplay.mp4", Some(footage(6)));
    let gameplay = app.media_import(project.id).unwrap().run(&path).unwrap();
    let song_path = file(
        &h,
        &dir,
        "song.mp3",
        Some(MediaInfo {
            video: None,
            ..footage(30)
        }),
    );
    app.media_import(project.id)
        .unwrap()
        .run(&song_path)
        .unwrap();

    let media = app.dossier_media(project.id).unwrap();
    assert_eq!(media.own_footage.len(), 1, "footage only, not audio");
    assert_eq!(media.own_footage[0].asset.id, gameplay.id);
    let mut editor = app.open_editor(project.id).unwrap();
    assert!(in_bin(&editor, gameplay.id));

    // On the cut, it may be declared the user's own, never another basis.
    settle(&app, &mut editor);
    app.edit(
        &mut editor,
        EditAction::Place {
            asset: gameplay.id,
            track: Track::Video,
        },
    )
    .unwrap();
    assert!(app.dossier_media(project.id).unwrap().own_footage[0].on_cut);
    let publisher = draft(BasisKind::PublisherRules, "https://example.com/rules");
    assert!(matches!(
        app.declare_basis(project.id, gameplay.id, &publisher),
        Err(DeclaredImportError::OnTheCut)
    ));
    let own = app
        .declare_basis(project.id, gameplay.id, &draft(BasisKind::MyOwn, ""))
        .unwrap();
    assert!(own.basis.is_my_own());
    assert!(matches!(
        app.remove_declared_import(project.id, gameplay.id),
        Err(DeclaredImportError::StillOnTheCut)
    ));

    // Taken off the cut, another basis takes it out of the bin, and
    // undoing the removal cannot bring it back.
    app.edit(&mut editor, EditAction::Undo).unwrap();
    let declared = app
        .declare_basis(project.id, gameplay.id, &publisher)
        .unwrap();
    assert_eq!(declared.basis.kind(), BasisKind::PublisherRules);
    let media = app.dossier_media(project.id).unwrap();
    assert!(media.own_footage.is_empty());
    assert_eq!(media.declared.len(), 1);
    assert!(media.declared[0].held_back());
    app.refresh_editor(&mut editor).unwrap();
    assert!(!in_bin(&editor, gameplay.id));
    assert!(matches!(
        app.edit(&mut editor, EditAction::Redo),
        Err(EditorError::HeldBack)
    ));
    assert_eq!(EditorError::HeldBack.message(), Text::EditorHeldBack);
    let saved = h.db.saved_timeline(project.id).unwrap().unwrap();
    assert!(
        saved
            .video
            .iter()
            .all(|item| item.picture != bardo_domain::Picture::Footage(gameplay.file.clone())),
        "the cut never holds it"
    );

    // Declared its own again, it is back in the bin.
    app.declare_basis(project.id, gameplay.id, &draft(BasisKind::MyOwn, ""))
        .unwrap();
    app.refresh_editor(&mut editor).unwrap();
    assert!(in_bin(&editor, gameplay.id));
}

#[test]
fn a_basis_is_declared_only_for_pictures_and_footage_the_user_imported() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    let dir = tempfile::tempdir().unwrap();
    let song_path = file(
        &h,
        &dir,
        "song.mp3",
        Some(MediaInfo {
            video: None,
            ..footage(30)
        }),
    );
    let song = app
        .media_import(project.id)
        .unwrap()
        .run(&song_path)
        .unwrap();
    assert!(matches!(
        app.declare_basis(project.id, song.id, &kit()),
        Err(DeclaredImportError::NotDeclarable)
    ));
    assert!(matches!(
        app.declare_basis(project.id, MediaAssetId::new(), &kit()),
        Err(DeclaredImportError::AssetNotFound)
    ));
    assert!(matches!(
        app.declare_basis(VideoProjectId::new(), song.id, &kit()),
        Err(DeclaredImportError::ProjectNotFound)
    ));
    // Footage imported as before has no declaration to remove.
    let path = file(&h, &dir, "own.mp4", Some(footage(5)));
    let own = app.media_import(project.id).unwrap().run(&path).unwrap();
    assert!(matches!(
        app.remove_declared_import(project.id, own.id),
        Err(DeclaredImportError::NotDeclarable)
    ));
}

#[test]
fn removing_a_declared_import_removes_its_file_and_declaration() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    let dir = tempfile::tempdir().unwrap();
    let path = file(&h, &dir, "kit.jpg", Some(still("mjpeg", 800, 600)));
    let asset = app
        .declared_import(project.id)
        .unwrap()
        .run(&path, &kit())
        .unwrap();
    app.remove_declared_import(project.id, asset.id).unwrap();
    assert!(!h.files.exists(project.id, &asset.file));
    assert!(app.dossier_media(project.id).unwrap().declared.is_empty());
    assert!(
        h.db.media_rights(project.id)
            .unwrap()
            .declarations
            .is_empty()
    );
}

#[test]
fn undoing_after_a_removal_never_puts_the_removed_footage_back() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    let dir = tempfile::tempdir().unwrap();
    let path = file(&h, &dir, "mine.mp4", Some(footage(6)));
    let mine = app
        .declared_import(project.id)
        .unwrap()
        .run(&path, &draft(BasisKind::MyOwn, ""))
        .unwrap();
    let mut editor = app.open_editor(project.id).unwrap();
    settle(&app, &mut editor);
    assert!(in_bin(&editor, mine.id));
    app.edit(
        &mut editor,
        EditAction::Place {
            asset: mine.id,
            track: Track::Video,
        },
    )
    .unwrap();
    app.edit(&mut editor, EditAction::Undo).unwrap();
    app.remove_declared_import(project.id, mine.id).unwrap();

    // The editor still holds the history that placed it.
    assert!(matches!(
        app.edit(&mut editor, EditAction::Redo),
        Err(EditorError::HeldBack)
    ));
    let saved = h.db.saved_timeline(project.id).unwrap().unwrap();
    assert!(
        saved
            .video
            .iter()
            .all(|item| item.picture != bardo_domain::Picture::Footage(mine.file.clone())),
        "the cut never names a file it no longer has"
    );
}

#[test]
fn found_media_never_reach_the_bin() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    let id = MediaAssetId::new();
    let found = MediaAsset {
        id,
        project: project.id,
        owner: project.owner,
        kind: MediaKind::Video,
        source: AssetSource::Found,
        file: MediaAsset::file_name(id, "found.mp4"),
        name: "Launch".into(),
        duration: Duration::from_secs(8),
        picture: Some(PictureSize::new(1920, 1080)),
        imported_at: std::time::SystemTime::now(),
    };
    let licence = LicenceCode::UsGov;
    let record = LicenceRecord {
        id: LicenceRecordId::new(),
        project: project.id,
        asset: id,
        bank: "nasa".into(),
        result_id: "launch".into(),
        page: "https://images.nasa.gov/details/launch".into(),
        raw_licence: "{}".into(),
        title: "Launch".into(),
        author: "NASA".into(),
        author_page: None,
        licence,
        stated: vec![licence],
        mapping: None,
        credit_line: "Launch, NASA".into(),
        conditions: licence.conditions(),
        found_at: std::time::SystemTime::now(),
        downloaded_at: std::time::SystemTime::now(),
        size: 10,
        checksum: "b".repeat(64),
    };
    record.check(&found).unwrap();
    h.db.save_found_asset(&found, &record).unwrap();
    let editor = app.open_editor(project.id).unwrap();
    assert!(!in_bin(&editor, id));
    // Nor is a found file the user's own footage to declare.
    assert!(
        app.dossier_media(project.id)
            .unwrap()
            .own_footage
            .is_empty()
    );
    assert!(matches!(
        app.declare_basis(project.id, id, &draft(BasisKind::MyOwn, "")),
        Err(DeclaredImportError::NotDeclarable)
    ));
}

#[test]
fn allowing_sharealike_is_a_saved_setting() {
    let h = Harness::new();
    let mut app = h.start();
    assert!(!app.allow_share_alike());
    app.set_allow_share_alike(true).unwrap();
    assert!(app.allow_share_alike());
    let saved = ProfileRepository::load_default(&*h.db).unwrap().unwrap();
    assert!(saved.allow_share_alike);
}
