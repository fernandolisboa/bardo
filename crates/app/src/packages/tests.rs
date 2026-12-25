use std::path::Path;
use std::time::SystemTime;

use bardo_domain::{
    ChannelDraft, JobState, Project, ProjectColor, ProjectDraft, VideoProject, WorldItemDraft,
    WorldKind,
};
use bardo_storage::{Database, LocalProjectFiles, LocalProjectFolders, MemorySecretStore};

use super::*;
use crate::testing::arriving::ended;
use crate::{BudgetConsent, Removable, Repositories, testing};

/// Bardo with its media in real folders under `dir`.
fn on_disk(dir: &Path) -> Bardo {
    on_disk_with(dir, testing::providers())
}

fn on_disk_with(dir: &Path, providers: crate::Providers) -> Bardo {
    let db = Arc::new(Database::open_in_memory().unwrap());
    let files = Arc::new(LocalProjectFiles::with_folders(
        dir.join("old"),
        Arc::clone(&db) as _,
    ));
    let repositories = Repositories {
        project_folders: Arc::new(LocalProjectFolders::new()),
        world_files: Arc::new(bardo_storage::LocalWorldFiles),
        places: FolderPlaces {
            documents: Some(dir.join("Documents")),
            home: dir.to_owned(),
            synced: Vec::new(),
            data_home: "Bardo".into(),
            old_media: dir.join("old"),
        },
        ..Repositories::shared_with_files(db, Arc::new(MemorySecretStore::default()), files)
    };
    Bardo::start(repositories, providers, Some("en-US")).unwrap()
}

fn project(app: &Bardo, name: &str) -> Project {
    app.create_project(ProjectDraft {
        name: name.into(),
        color: ProjectColor::Teal,
    })
    .unwrap()
}

/// A project with a channel, a video whose folder holds a file, and a
/// place in its world.
fn filled(app: &Bardo, name: &str) -> (Project, VideoProject) {
    let project = project(app, name);
    let channel = app
        .create_channel(ChannelDraft {
            name: format!("{name} channel"),
            ..ChannelDraft::default()
        })
        .unwrap();
    let mut theme = bardo_domain::Theme::suggested(
        app.profile().id,
        channel.id,
        bardo_domain::Niche::new("baking").unwrap(),
        bardo_domain::ThemeIdea::new("Sourdough", "The starter.").unwrap(),
        SystemTime::now(),
        0,
        None,
    );
    app.themes
        .save_themes(std::slice::from_ref(&theme))
        .unwrap();
    let video = theme.approve(SystemTime::now()).unwrap();
    app.themes.start_project(&theme, &video).unwrap();
    let folder = app.video_folder(video.id);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("script.json"), b"{\"lines\":[]}").unwrap();
    app.create_world_item(
        Some(project.id),
        WorldKind::Place,
        WorldItemDraft {
            name: "The bakery".into(),
            appearance: "A small bakery with a blue door".into(),
            ..WorldItemDraft::default()
        },
    )
    .unwrap();
    (project, video)
}

fn exported(app: &Bardo, project: ProjectId, to: &Path) {
    let job = app.export_project_package(project, to.to_owned()).unwrap();
    assert_eq!(ended(app, job).state(), JobState::Done);
    assert!(to.is_file());
}

/// Imports `package` under the name offered, and waits for the job.
fn imported(app: &Bardo, package: &Path) -> ProjectId {
    let offer = app.inspect_package(package).unwrap();
    let before: Vec<_> = app.jobs().iter().map(|job| job.id()).collect();
    let project = app
        .import_package(PackageChoice {
            id: ProjectId::new(),
            package: package.to_owned(),
            name: offer.name,
            color: offer.manifest.color,
            place: None,
            templates: Vec::new(),
        })
        .unwrap();
    let job = app
        .jobs()
        .into_iter()
        .find(|job| !before.contains(&job.id()))
        .unwrap();
    assert_eq!(ended(app, job.id()).state(), JobState::Done);
    project
}

fn videos(app: &Bardo, project: ProjectId) -> Vec<VideoProject> {
    app.project_channels(project)
        .unwrap()
        .iter()
        .flat_map(|channel| app.video_projects(channel.id).unwrap())
        .collect()
}

#[test]
fn an_exported_project_opens_on_another_profile_with_its_media() {
    let dir = tempfile::tempdir().unwrap();
    let from = on_disk(&dir.path().join("a"));
    let (bakery, video) = filled(&from, "Bakery");
    let package = dir.path().join(bardo_domain::package_file_name("Bakery"));
    exported(&from, bakery.id, &package);

    let to = on_disk(&dir.path().join("b"));
    let offer = to.inspect_package(&package).unwrap();
    assert_eq!(offer.name, "Bakery");
    assert_eq!(offer.manifest.contents.videos, 1);
    assert_eq!(offer.manifest.contents.world_items, 1);
    let id = imported(&to, &package);

    let project = to.projects().unwrap().into_iter().find(|p| p.id == id);
    assert_eq!(project.unwrap().name(), "Bakery");
    let came = videos(&to, id);
    assert_eq!(came.len(), 1);
    assert_ne!(came[0].id, video.id, "every record gets a new id");
    assert_eq!(came[0].title, "Sourdough");
    let script = to.video_folder(came[0].id).join("script.json");
    assert_eq!(std::fs::read(script).unwrap(), b"{\"lines\":[]}");
    let world = to
        .world_book
        .world
        .characters(to.profile().id, Some(id))
        .unwrap();
    assert_eq!(world.len(), 1);
    assert_eq!(world[0].name(), "The bakery");
}

#[test]
fn importing_into_the_same_profile_makes_a_second_project() {
    let dir = tempfile::tempdir().unwrap();
    let app = on_disk(dir.path());
    let (bakery, video) = filled(&app, "Bakery");
    let package = dir.path().join("bakery.bardo-project");
    exported(&app, bakery.id, &package);

    let offer = app.inspect_package(&package).unwrap();
    assert_eq!(offer.name, "Bakery (2)");
    let copy = imported(&app, &package);
    assert_ne!(copy, bakery.id);
    let names: Vec<_> = app
        .projects()
        .unwrap()
        .iter()
        .map(|p| p.name().to_owned())
        .collect();
    assert!(names.contains(&"Bakery".to_owned()));
    assert!(names.contains(&"Bakery (2)".to_owned()));
    assert_eq!(videos(&app, bakery.id)[0].id, video.id, "the first stays");
    assert_ne!(videos(&app, copy)[0].id, video.id);
}

#[test]
fn a_taken_name_or_a_package_that_will_not_read_is_refused_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let app = on_disk(dir.path());
    let (bakery, _) = filled(&app, "Bakery");
    let package = dir.path().join("bakery.bardo-project");
    exported(&app, bakery.id, &package);

    let taken = app.import_package(PackageChoice {
        id: ProjectId::new(),
        package: package.clone(),
        name: "bakery".into(),
        color: ProjectColor::Teal,
        place: None,
        templates: Vec::new(),
    });
    assert!(matches!(
        taken,
        Err(PackageProblem::Project(ProjectError::NameTaken))
    ));

    let junk = dir.path().join("junk.bardo-project");
    std::fs::write(&junk, b"not a zip").unwrap();
    let error = app.inspect_package(&junk).unwrap_err();
    assert_eq!(error.message(), Text::PackageNotAPackage);
}

#[test]
fn a_deleted_project_restored_from_the_bin_opens_from_its_folder() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = on_disk(dir.path());
    let (bakery, _) = filled(&app, "Bakery");
    let folder = app.project_folder(bakery.id).unwrap();
    app.deletion(Removable::Project(bakery.id), "Bakery", false)
        .unwrap()
        .run()
        .unwrap();
    assert!(!app.projects().unwrap().iter().any(|p| p.id == bakery.id));
    // The bin here is in memory: the folder stays where it was, as it
    // does once restored.
    assert!(folder.join(bardo_domain::PROJECT_RECORDS).is_file());

    let opened = app.open_project_folder(&folder).unwrap();
    let FolderOpened::Imported(back) = opened else {
        panic!("{opened:?}");
    };
    assert_eq!(back.name, "Bakery");
    assert_eq!(videos(&app, back.project).len(), 1);
    assert!(!folder.join(bardo_domain::PROJECT_RECORDS).exists());
    assert_eq!(app.project_folder(back.project).as_deref(), Some(&*folder));
}

#[test]
fn a_moved_known_project_is_relinked_and_a_stray_folder_refused() {
    let dir = tempfile::tempdir().unwrap();
    let app = on_disk(dir.path());
    let (bakery, _) = filled(&app, "Bakery");
    let folder = app.project_folder(bakery.id).unwrap();
    let moved = dir.path().join("Moved");
    std::fs::rename(&folder, &moved).unwrap();

    let opened = app
        .open_project_folder(&moved.join(PROJECT_MANIFEST))
        .unwrap();
    assert_eq!(opened, FolderOpened::Relinked(bakery.id));
    assert_eq!(app.project_folder(bakery.id).as_deref(), Some(&*moved));

    let stray = dir.path().join("Stray");
    std::fs::create_dir_all(&stray).unwrap();
    let error = app.open_project_folder(&stray).unwrap_err();
    assert!(matches!(error, OpenFolderError::NotAProjectFolder));
    assert_eq!(error.message(), Text::OpenFolderNotAProject);

    let other = on_disk(&dir.path().join("other"));
    let error = other.open_project_folder(&moved).unwrap_err();
    assert!(matches!(error, OpenFolderError::OtherCopy));
}

#[test]
fn a_second_export_of_the_same_project_waits_for_the_first() {
    let dir = tempfile::tempdir().unwrap();
    let app = on_disk(dir.path());
    let (bakery, _) = filled(&app, "Bakery");
    app.jobs.pause(true);
    app.export_project_package(bakery.id, dir.path().join("one.bardo-project"))
        .unwrap();
    assert!(app.project_export_job(bakery.id).is_some());
    let busy = app.export_project_package(bakery.id, dir.path().join("two.bardo-project"));
    assert!(matches!(busy, Err(PackageProblem::Busy)));
}

#[test]
fn a_deleted_project_with_packed_media_comes_back_archived() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = on_disk(dir.path());
    let (bakery, _) = filled(&app, "Bakery");
    let folder = app.project_folder(bakery.id).unwrap();
    // As *Compress media* leaves it.
    zip::ZipWriter::new(std::fs::File::create(folder.join(bardo_domain::PACKED_VIDEOS)).unwrap())
        .finish()
        .unwrap();
    app.deletion(Removable::Project(bakery.id), "Bakery", false)
        .unwrap()
        .run()
        .unwrap();

    let FolderOpened::Imported(back) = app.open_project_folder(&folder).unwrap() else {
        panic!("not imported");
    };
    let project = app
        .projects()
        .unwrap()
        .into_iter()
        .find(|p| p.id == back.project)
        .unwrap();
    assert!(!project.is_active(), "Unarchive unpacks its media");
}

#[test]
fn a_package_holds_no_key_and_the_imported_project_has_none() {
    use bardo_domain::Provider;

    const OWN: &str = "sk-ant-api03-project-own-key-0002";
    let dir = tempfile::tempdir().unwrap();
    let mut from = on_disk(&dir.path().join("a"));
    let (bakery, _) = filled(&from, "Bakery");
    from.save_project_key(bakery.id, Provider::Claude, OWN)
        .unwrap();
    from.set_project_budget(bakery.id, Provider::Claude, "7")
        .unwrap();
    let package = dir.path().join(bardo_domain::package_file_name("Bakery"));
    exported(&from, bakery.id, &package);

    // The file and every entry in it, unpacked.
    let mut contents = vec![std::fs::read(&package).unwrap()];
    let mut archive = zip::ZipArchive::new(std::fs::File::open(&package).unwrap()).unwrap();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).unwrap();
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut entry, &mut bytes).unwrap();
        contents.push(bytes);
    }
    for bytes in &contents {
        assert!(
            !bytes
                .windows(OWN.len())
                .any(|window| window == OWN.as_bytes()),
            "a key reached the package"
        );
    }

    let to = on_disk(&dir.path().join("b"));
    let id = imported(&to, &package);
    assert!(
        to.project_keys(id)
            .iter()
            .all(|status| status.key.state == crate::KeyState::NotSet && status.budget.is_none())
    );
}

#[test]
fn a_videos_files_with_no_account_and_its_render_settings_come_along() {
    use bardo_domain::{
        Network, NetworkAccount, PresetOverrides, Render, RenderId, RenderRepository as _,
        Resolution, VideoFormat,
    };
    let dir = tempfile::tempdir().unwrap();
    let app = on_disk(dir.path());
    let (bakery, video) = filled(&app, "Bakery");
    let file = NetworkAccount::file_target(video.owner, video.id, Network::TikTok);
    app.renders
        .save_render(&Render {
            id: RenderId::new(),
            owner: video.owner,
            project: video.id,
            account: file.id,
            network: Network::TikTok,
            preset: file.render_preset(VideoFormat::Short),
            file: "render-tiktok.mp4".into(),
            encoder: "libopenh264".into(),
            duration: std::time::Duration::from_secs(30),
            size_bytes: 1_000,
            loudness: None,
            cut: "0123".into(),
            timing: None,
            credits: Default::default(),
            graphics: None,
            shows: Vec::new(),
            job: None,
            warnings: Vec::new(),
            excerpts: None,
            rendered_at: SystemTime::now(),
        })
        .unwrap();
    let settings = PresetOverrides {
        resolution: Some(Resolution::Hd720),
        ..PresetOverrides::default()
    };
    app.set_render_settings(video.id, Network::TikTok, &settings)
        .unwrap();
    let package = dir.path().join("bakery.bardo-project");
    exported(&app, bakery.id, &package);

    let copy = imported(&app, &package);
    let came = &videos(&app, copy)[0];
    let renders = app.renders(came.id).unwrap();
    assert_eq!(renders.len(), 1);
    assert_eq!(
        renders[0].account,
        NetworkAccount::file_target_id(came.id, Network::TikTok),
        "the file follows the video's new id"
    );
    assert_eq!(
        app.renders.render_settings(came.id).unwrap(),
        [(Network::TikTok, settings)]
    );
    // The first video keeps its own.
    assert_eq!(app.renders(video.id).unwrap()[0].account, file.id);
}

#[test]
fn a_projects_learned_styles_come_along_as_they_are() {
    let dir = tempfile::tempdir().unwrap();
    let from = on_disk(&dir.path().join("a"));
    let (bakery, _) = filled(&from, "Bakery");
    let mut draft = bardo_domain::LearnedStyleDraft {
        name: "Warm kitchen".into(),
        render_line: "Soft gouache shapes on warm paper.".into(),
        ..Default::default()
    };
    *draft.section_mut(bardo_domain::StyleSection::Pacing) = "Four second scenes.".into();
    let own = from
        .create_learned_style(Some(bakery.id), draft.clone())
        .unwrap();
    // A global style nothing uses stays where it is.
    draft.name = "Everyone's".into();
    from.create_learned_style(None, draft).unwrap();
    let package = dir.path().join("bakery.bardo-project");
    exported(&from, bakery.id, &package);

    let to = on_disk(&dir.path().join("b"));
    let id = imported(&to, &package);
    let styles = to.learned_styles(Some(id)).unwrap();
    assert_eq!(styles.len(), 1);
    assert_eq!(styles[0].owner_project, Some(id));
    assert_eq!(styles[0].text, own.text);
    assert_ne!(styles[0].id, own.id);
}

#[test]
fn a_videos_dossier_comes_along_with_its_entries_and_sources() {
    let dir = tempfile::tempdir().unwrap();
    let from = on_disk(&dir.path().join("a"));
    let (bakery, video) = filled(&from, "Bakery");
    from.start_dossier(
        video.id,
        bardo_domain::Marks::of(&[bardo_domain::Mark::Fact]),
    )
    .unwrap();
    let draft = bardo_domain::EntryDraft {
        mark: bardo_domain::Mark::Fact,
        kind: bardo_domain::EntryKind::Person,
        name: "Ada Baker".into(),
        when: String::new(),
        text: "Opened the first bakery in town.".into(),
        address: "https://example.com/bakery".into(),
    };
    from.add_dossier_entry(video.id, &draft).unwrap();
    let package = dir.path().join("bakery.bardo-project");
    exported(&from, bakery.id, &package);

    let to = on_disk(&dir.path().join("b"));
    let id = imported(&to, &package);
    let copy = videos(&to, id).pop().unwrap();
    let dossier = to.dossier_view(copy.id).unwrap().dossier.unwrap();
    assert_eq!(dossier.entries().len(), 1);
    let entry = &dossier.entries()[0];
    assert_eq!(entry.text, draft.text);
    assert_eq!(entry.sources[0].address, draft.address);
    assert_eq!(
        to.real_people(copy.id).unwrap().names(),
        ["Ada Baker".to_owned()]
    );
}

#[test]
fn found_media_their_records_declarations_and_derived_links_come_along() {
    use bardo_domain::{
        AssetSource, BasisKind, Declaration, DeclarationDraft, LicenceCode, LicenceRecord,
        LicenceRecordId, MediaAsset, MediaAssetId, MediaKind, MediaRightsRepository, PictureSize,
    };
    let dir = tempfile::tempdir().unwrap();
    let from = on_disk(&dir.path().join("a"));
    let (bakery, video) = filled(&from, "Bakery");
    let folder = from.video_folder(video.id);
    let asset = |kind: MediaKind, source: AssetSource, name: &str| {
        let id = MediaAssetId::new();
        let file = MediaAsset::file_name(id, name);
        std::fs::write(folder.join(&file), name.as_bytes()).unwrap();
        MediaAsset {
            id,
            project: video.id,
            owner: video.owner,
            kind,
            source,
            file,
            name: name.into(),
            duration: std::time::Duration::ZERO,
            picture: Some(PictureSize::new(800, 600)),
            imported_at: SystemTime::now(),
        }
    };
    let found = asset(MediaKind::Picture, AssetSource::Found, "loaf.jpg");
    let licence = LicenceCode::Cc0;
    let record = LicenceRecord {
        id: LicenceRecordId::new(),
        project: video.id,
        asset: found.id,
        bank: "openverse".into(),
        result_id: "abc".into(),
        page: "https://openverse.org/image/abc".into(),
        raw_licence: "cc0 1.0".into(),
        title: "Loaf".into(),
        author: "Baker".into(),
        author_page: None,
        licence,
        stated: vec![licence],
        mapping: None,
        credit_line: "Loaf, Baker".into(),
        conditions: licence.conditions(),
        found_at: SystemTime::now(),
        downloaded_at: SystemTime::now(),
        size: 8,
        checksum: "c".repeat(64),
    };
    from.media_rights.save_found_asset(&found, &record).unwrap();
    from.media_rights
        .link_derived_clip(video.id, "bridge-x.mp4", &[record.id])
        .unwrap();
    let kit = asset(MediaKind::Picture, AssetSource::Imported, "kit.png");
    let declaration = Declaration::new(
        kit.id,
        video.id,
        &DeclarationDraft {
            basis: BasisKind::PressKit,
            detail: "https://press.example.com".into(),
            credit_line: "Courtesy of the bakery".into(),
            notice: String::new(),
            confirmed: true,
        },
        SystemTime::now(),
    )
    .unwrap();
    from.media_rights
        .save_declared_import(&kit, &declaration)
        .unwrap();
    // The pool comes along too: the approved candidate still points at
    // its found asset, the rejected one stays rejected.
    let candidate = |state: bardo_domain::CandidateState, asset: Option<MediaAssetId>| {
        bardo_domain::MediaCandidate {
            id: bardo_domain::CandidateId::new(),
            project: video.id,
            bank: bardo_domain::BankCode::Openverse,
            result_id: format!("{state:?}"),
            kind: bardo_domain::FoundKind::Picture,
            page: "https://api.openverse.org/page".into(),
            file: "https://live.staticflickr.com/file.jpg".into(),
            thumbnail: "https://api.openverse.org/thumb.jpg".into(),
            preview: None,
            title: "Loaf".into(),
            author: "Baker".into(),
            author_page: None,
            width: Some(800),
            height: Some(600),
            seconds: None,
            licence,
            stated: vec![licence],
            raw_licence: "cc0 1.0".into(),
            restrictions: Vec::new(),
            term: "loaf".into(),
            state,
            found_at: SystemTime::now(),
            asset,
            // The media review travels with its candidate (#441).
            review: Some(bardo_domain::CandidateReview {
                summary: "A loaf".into(),
                look: "warm colour photo".into(),
                fit: 77,
                reason: "Shows bread".into(),
                illustrates: Vec::new(),
                warnings: vec![bardo_domain::Warning::Text],
                reviewed_at: SystemTime::UNIX_EPOCH,
                model: "claude-haiku-5-5".into(),
            }),
        }
    };
    from.media_pool
        .add_candidates(&[
            candidate(bardo_domain::CandidateState::Approved, Some(found.id)),
            candidate(bardo_domain::CandidateState::Rejected, None),
        ])
        .unwrap();
    let package = dir.path().join("bakery.bardo-project");
    exported(&from, bakery.id, &package);

    let to = on_disk(&dir.path().join("b"));
    let id = imported(&to, &package);
    let copy = videos(&to, id).pop().unwrap();
    let rights = to.media_rights.media_rights(copy.id).unwrap();
    let assets = to.media_assets(copy.id).unwrap();
    assert_eq!(assets.len(), 2);
    let new_found = assets
        .iter()
        .find(|asset| asset.source == AssetSource::Found)
        .unwrap();
    assert_ne!(new_found.id, found.id, "every id is new");
    assert!(to.video_folder(copy.id).join(&new_found.file).is_file());
    assert_eq!(rights.licences.len(), 1);
    let kept = &rights.licences[0];
    assert_eq!(kept.asset, new_found.id);
    assert_eq!(
        (kept.checksum.as_str(), kept.licence),
        (record.checksum.as_str(), licence)
    );
    assert_eq!(rights.derived.len(), 1);
    assert_eq!(rights.derived[0].record, kept.id);
    assert_eq!(rights.derived[0].file, "bridge-x.mp4");
    assert_eq!(rights.declarations.len(), 1);
    assert_eq!(rights.declarations[0].basis, declaration.basis);
    let new_kit = assets
        .iter()
        .find(|asset| asset.source == AssetSource::Imported)
        .unwrap();
    assert_eq!(rights.declarations[0].asset, new_kit.id);
    let mut pool = to.media_pool.candidates(copy.id).unwrap();
    pool.sort_by_key(|candidate| candidate.result_id.clone());
    assert_eq!(pool.len(), 2);
    assert_eq!(pool[0].state, bardo_domain::CandidateState::Approved);
    assert_eq!(pool[0].asset, Some(new_found.id));
    assert_eq!(pool[1].state, bardo_domain::CandidateState::Rejected);
    assert_eq!(pool[0].review.as_ref().map(|review| review.fit), Some(77));
}

/// A scene's posed character and backdrop come along when both are global,
/// with every picture it shows, and it composes on a profile that never
/// had them (#825).
#[test]
fn a_global_character_and_place_a_scene_shows_come_along_and_compose() {
    use bardo_domain::{
        Composition, Look, PoseKey, PoseSlot, ScenePlanRepository as _, VisualStyle,
    };

    const LOOK: Look = Look::Style(VisualStyle::InkDrawing);
    let dir = tempfile::tempdir().unwrap();
    let mut h = crate::scenes::tests::Harness::new();
    h.media = Arc::new(crate::editor::testing::FakeMedia::default());
    let mut from = on_disk_with(&dir.path().join("a"), h.providers());
    h.save_keys(&mut from);
    let bakery = project(&from, "Bakery");
    let (video, _) = h.drawn_project(&from);
    let item = |kind, name: &str| {
        from.create_world_item(
            None,
            kind,
            WorldItemDraft {
                name: name.into(),
                appearance: "As it always looks, drawn in ink".into(),
                ..WorldItemDraft::default()
            },
        )
        .unwrap()
    };
    let (rosa, harbor) = (
        item(WorldKind::Character, "Rosa"),
        item(WorldKind::Place, "The harbor"),
    );
    for slot in [PoseSlot::FIRST, PoseSlot::pose(PoseKey::Point)] {
        let job = from
            .draw_poses(rosa.id, &LOOK, &[slot], false, BudgetConsent::Ask)
            .unwrap();
        assert_eq!(ended(&from, job).state(), JobState::Done);
        let sheet = from.pose_sheets(rosa.id).unwrap().remove(0);
        let waiting = sheet.pictures.iter().find(|p| p.is_waiting()).unwrap();
        from.keep_pose(rosa.id, sheet.id, waiting.id).unwrap();
    }
    let sheet = from.pose_sheets(rosa.id).unwrap().remove(0);
    let job = from
        .draw_world_picture(harbor.id, LOOK, BudgetConsent::Ask)
        .unwrap();
    assert_eq!(ended(&from, job).state(), JobState::Done);
    let picture = from.world_book.world.pictures(harbor.id).unwrap().remove(0);
    from.keep_world_picture(harbor.id, picture.id).unwrap();
    let composition = serde_json::json!({
        "format": 2, "design": "character", "sheet": sheet.id.to_string(),
        "poses": [{ "pose": "rest" }], "backdrop": picture.id.to_string(),
        "title": "Why the signal fades",
    });
    let mut plan = from.scene_plans.scene_plan(video.id).unwrap().unwrap();
    plan.set_scene_composed(
        0,
        Some(Composition::read(&composition.to_string()).unwrap()),
        SystemTime::now(),
    )
    .unwrap();
    from.scene_plans.save_scene_plan(&plan).unwrap();
    let package = dir.path().join("bakery.bardo-project");
    exported(&from, bakery.id, &package);

    let media = Arc::new(crate::editor::testing::FakeMedia::default());
    let mut there = testing::providers();
    there.media = Arc::clone(&media) as _;
    let to = on_disk_with(&dir.path().join("b"), there);
    let id = imported(&to, &package);
    let copy = videos(&to, id).pop().unwrap();
    let plan = to.scene_plans.scene_plan(copy.id).unwrap().unwrap();
    assert_eq!(
        to.missing_picture(copy.id, &plan.scenes()[0]).unwrap(),
        None
    );
    // Opening the package may have started it already.
    let _ = to.compose_waiting(copy.id).unwrap();
    crate::composed_scenes::tests::settle(&to);
    let plan = to.scene_plans.scene_plan(copy.id).unwrap().unwrap();
    assert!(plan.scenes()[0].composed_clip().is_some());
    assert!(to.scenes(copy.id).unwrap().to_compose.is_empty());
    let drawn = media.composed.lock().unwrap();
    let frame = &drawn.last().unwrap().last;
    assert!(
        frame
            .as_chunks::<4>()
            .0
            .iter()
            .any(|pixel| pixel[..3] == [60, 80, 120]),
        "the figure's coat"
    );
}
