use std::time::{Duration, SystemTime};

use bardo_domain::{
    Channel, ChannelDetails, ChannelDraft, ChannelRepository, HighlightPiece, NarratedPart, Niche,
    PartPlace, ProfileId, ProfileRepository, Project, ProjectDetails, ProjectDraft,
    ProjectRepository, Provider, ReadPart, ReadWord, Theme, ThemeIdea, ThemeRepository, UiLanguage,
    UserProfile, VideoProjectId, VoiceRef,
};

use super::*;

fn time(secs: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(secs)
}

struct Seeded {
    project: ProjectId,
    channel: Channel,
    video: VideoProjectId,
}

fn profile(db: &Database) -> ProfileId {
    let profile = UserProfile::new(UiLanguage::EnUs);
    ProfileRepository::save(db, &profile).unwrap();
    profile.id
}

/// A project with a channel, a theme and its video.
fn seed(db: &Database, owner: ProfileId, name: &str) -> Seeded {
    let project = Project::new(
        owner,
        ProjectDetails::validate(ProjectDraft {
            name: name.into(),
            color: ProjectColor::Teal,
        })
        .unwrap(),
        time(1),
    );
    db.save_project(&project).unwrap();
    let channel = Channel::new(
        owner,
        project.id,
        ChannelDetails::validate(ChannelDraft {
            name: name.into(),
            ..ChannelDraft::default()
        })
        .unwrap(),
    );
    ChannelRepository::save(db, &channel).unwrap();
    let mut theme = Theme::suggested(
        owner,
        channel.id,
        Niche::new("baking").unwrap(),
        ThemeIdea::new(&format!("{name} at dawn"), "").unwrap(),
        time(1),
        0,
        None,
    );
    db.save_themes(std::slice::from_ref(&theme)).unwrap();
    let video = theme.approve(time(2)).unwrap();
    db.start_project(&theme, &video).unwrap();
    Seeded {
        project: project.id,
        channel,
        video: video.id,
    }
}

fn sql(db: &Database, statement: &str, values: &[&dyn rusqlite::ToSql]) {
    db.conn().execute(statement, values).unwrap();
}

fn count(db: &Database, statement: &str) -> i64 {
    db.conn()
        .query_row(statement, [], |row| row.get(0))
        .unwrap()
}

fn persona(db: &Database, owner: ProfileId, name: &str, project: Option<ProjectId>) -> String {
    let id = Uuid::new_v4().to_string();
    sql(
        db,
        "INSERT INTO persona (id, profile_id, name, voice_provider, voice_id, voice_name, tone,
                              script_style, stability, similarity, style, speed, owner_project_id)
         VALUES (?1, ?2, ?3, 'elevenlabs', 'v', 'Voice', '', '', 50, 75, 0, 100, ?4)",
        &[
            &id,
            &owner.to_string(),
            &name,
            &project.map(|p| p.to_string()),
        ],
    );
    id
}

fn character(db: &Database, owner: ProfileId, name: &str, project: Option<ProjectId>) -> String {
    let id = Uuid::new_v4().to_string();
    sql(
        db,
        "INSERT INTO character (id, profile_id, owner_project_id, name, appearance, created_at)
         VALUES (?1, ?2, ?3, ?4, 'tall', 0)",
        &[
            &id,
            &owner.to_string(),
            &project.map(|p| p.to_string()),
            &name,
        ],
    );
    sql(
        db,
        "INSERT INTO reference_picture (id, character_id, look, file, provider, model, prompt,
                                        origin, generated_at)
         VALUES (?1, ?2, 'cinematic', ?3, 'gemini', 'm', 'p', 'drawn', 0)",
        &[
            &Uuid::new_v4().to_string(),
            &id,
            &format!("portrait-{id}.png"),
        ],
    );
    // Its pose sheet, with a mouth drawn from the pose (#823).
    sql(
        db,
        "INSERT INTO pose_sheet (id, character_id, number, look, created_at)
         VALUES (?1, ?2, 1, 'cinematic', 0)",
        &[&Uuid::new_v4().to_string(), &id],
    );
    for (number, mouth, from) in [(1, None, None), (2, Some("wide"), Some(1))] {
        sql(
            db,
            "INSERT INTO pose_sheet_picture (id, character_id, sheet, number, pose, mouth,
                 state, at, file, provider, model, prompt, drawn_from, width, height, head_top,
                 head_middle, head_width, bottom)
             VALUES (?1, ?2, 1, ?3, 'rest', ?4, 'kept', 0, ?5, 'gemini', 'm', 'p', ?6, 864,
                 1152, 60, 430, 240, 1150)",
            &[
                &Uuid::new_v4().to_string(),
                &id,
                &number,
                &mouth,
                &format!("pose-{number}-{id}.png"),
                &from,
            ],
        );
    }
    id
}

fn pick(db: &Database, video: VideoProjectId, character: &str) {
    sql(
        db,
        "INSERT INTO video_cast_pick (project_id, character_id, position) VALUES (?1, ?2, 0)",
        &[&video.to_string(), &character],
    );
}

/// A connected account with a post (published), a post never made and a
/// cost record.
fn publishing(db: &Database, owner: ProfileId, seeded: &Seeded, post: &str) -> String {
    let account = Uuid::new_v4().to_string();
    let owner = owner.to_string();
    sql(
        db,
        "INSERT INTO network_account (id, profile_id, channel_id, network, handle,
                                      description_footer, visibility)
         VALUES (?1, ?2, ?3, 'youtube', '@bakery', '', 'public')",
        &[&account, &owner, &seeded.channel.id.to_string()],
    );
    sql(
        db,
        "INSERT INTO network_connection (account_id, profile_id, status, identity_id,
                                         identity_name, scopes, expires_at, connected_at)
         VALUES (?1, ?2, 'connected', 'UC1', 'Bakery', 'upload', 0, 0)",
        &[&account, &owner],
    );
    for (network, post_id, status) in [
        ("youtube", Some(post), "published"),
        ("tiktok", None, "queued"),
    ] {
        let id = Uuid::new_v4().to_string();
        sql(
            db,
            "INSERT INTO publication (id, project_id, network, profile_id, account_id, render_id,
                                      kind, post_id, url, upload_status, upload_visibility,
                                      upload_job, posted_at, linked_at)
             VALUES (?1, ?2, ?8, ?3, ?4, ?5, 'uploaded', ?6, ?6, ?7, 'public', ?5, 0, 0)",
            &[
                &id,
                &seeded.video.to_string(),
                &owner,
                &account,
                &Uuid::new_v4().to_string(),
                &post_id,
                &status,
                &network,
            ],
        );
        sql(
            db,
            "INSERT INTO metrics_snapshot (publication_id, taken_at, views) VALUES (?1, 0, 9)",
            &[&id],
        );
    }
    sql(
        db,
        "INSERT INTO cost_record (id, profile_id, provider, model, purpose, input_tokens,
                                  output_tokens, image_tokens, characters, basis,
                                  amount_micros, at, owner_project_id)
         VALUES (?1, ?2, 'anthropic', 'm', 'script', 0, 0, 0, 0, 'reported', 5, 0, ?3)",
        &[
            &Uuid::new_v4().to_string(),
            &owner,
            &seeded.project.to_string(),
        ],
    );
    account
}

/// A project with a global narrator, a global character picked for its
/// video, a world character of its own and a post; beside it another
/// project that must not travel.
struct Source {
    db: Arc<Database>,
    owner: ProfileId,
    seeded: Seeded,
    other: Seeded,
    global_persona: String,
    own_character: String,
    global_character: String,
    dir: tempfile::TempDir,
}

fn source() -> Source {
    let db = Arc::new(Database::open_in_memory().unwrap());
    let owner = profile(&db);
    let seeded = seed(&db, owner, "Bakery");
    let other = seed(&db, owner, "Garage");
    let global_persona = persona(&db, owner, "Ana", None);
    persona(&db, owner, "Unused", None);
    persona(&db, owner, "Other's", Some(other.project));
    sql(
        &db,
        "UPDATE video_project SET persona_id = ?1 WHERE id = ?2",
        &[&global_persona, &seeded.video.to_string()],
    );
    let own_character = character(&db, owner, "Rosa", Some(seeded.project));
    let global_character = character(&db, owner, "Max", None);
    character(&db, owner, "Gus", Some(other.project));
    pick(&db, seeded.video, &own_character);
    pick(&db, seeded.video, &global_character);
    publishing(&db, owner, &seeded, "post-1");
    publishing(&db, owner, &other, "post-2");
    sql(
        &db,
        "INSERT INTO job (id, profile_id, kind, payload, state, progress, attempts, owner_project_id)
         VALUES (?1, ?2, 'script_generation', ?3, ?4, 1000, 1, ?5)",
        &[
            &Uuid::new_v4().to_string(),
            &owner.to_string(),
            &format!(r#"{{"project":"{}"}}"#, seeded.video),
            &"done",
            &seeded.project.to_string(),
        ],
    );
    sql(
        &db,
        "INSERT INTO job (id, profile_id, kind, payload, state, progress, attempts, owner_project_id)
         VALUES (?1, ?2, 'scene_images', '{}', 'failed', 0, 3, ?3)",
        &[
            &Uuid::new_v4().to_string(),
            &owner.to_string(),
            &seeded.project.to_string(),
        ],
    );
    let dir = tempfile::tempdir().unwrap();
    Source {
        db,
        owner,
        seeded,
        other,
        global_persona,
        own_character,
        global_character,
        dir,
    }
}

impl Source {
    fn folder(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    /// The video's folder, the project's world folder and the global one,
    /// with a file each.
    fn media(&self) -> (PathBuf, PathBuf, PathBuf) {
        let video = self.folder("Bakery/Videos/dawn-1234abcd");
        let world = self.folder("Bakery/World");
        let global = self.folder("Global/World");
        for dir in [&video, &world, &global] {
            fs::create_dir_all(dir).unwrap();
        }
        fs::write(video.join("narration.mp3"), b"voice").unwrap();
        fs::write(
            video.join(format!("peaks-capture-{}.json", self.seeded.video)),
            b"peaks",
        )
        .unwrap();
        fs::write(
            world.join(format!("portrait-{}.png", self.own_character)),
            b"rosa",
        )
        .unwrap();
        fs::write(
            global.join(format!("portrait-{}.png", self.global_character)),
            b"max",
        )
        .unwrap();
        for (folder, character) in [
            (&world, &self.own_character),
            (&global, &self.global_character),
        ] {
            for number in [1, 2] {
                fs::write(
                    folder.join(format!("pose-{number}-{character}.png")),
                    b"pose",
                )
                .unwrap();
            }
        }
        fs::write(global.join("portrait-someone-else.png"), b"no").unwrap();
        (video, world, global)
    }

    fn export(&self) -> (PathBuf, PackageManifest) {
        let (video, world, global) = self.media();
        let to = self.folder("Bakery.bardo-project");
        let packages = LocalPackages::new(Arc::clone(&self.db));
        let manifest = packages
            .export(
                &PackageExport {
                    project: self.seeded.project,
                    to: to.clone(),
                    videos: vec![(self.seeded.video, video)],
                    world: Some(world),
                    global_world: global,
                    app_version: "0.4.0".into(),
                },
                &mut |_, _| true,
            )
            .unwrap();
        (to, manifest)
    }
}

fn entries(package: &Path) -> Vec<String> {
    let mut archive = zip::ZipArchive::new(File::open(package).unwrap()).unwrap();
    (0..archive.len())
        .map(|index| {
            archive
                .by_index(index)
                .unwrap()
                .name()
                .unwrap()
                .into_owned()
        })
        .collect()
}

fn records_of(package: &Path, to: &Path) -> Connection {
    let mut archive = zip::ZipArchive::new(File::open(package).unwrap()).unwrap();
    let mut entry = archive.by_name(RECORDS_ENTRY).unwrap();
    let mut out = File::create(to).unwrap();
    io::copy(&mut entry, &mut out).unwrap();
    Connection::open(to).unwrap()
}

fn one(conn: &Connection, statement: &str) -> i64 {
    conn.query_row(statement, [], |row| row.get(0)).unwrap()
}

#[test]
fn a_package_holds_the_project_and_the_global_items_it_uses_and_nothing_else() {
    let source = source();
    let (package, manifest) = source.export();
    assert_eq!(manifest.name, "Bakery");
    assert_eq!(manifest.contents.channels, 1);
    assert_eq!(manifest.contents.videos, 1);
    assert_eq!(manifest.contents.narrators, 1);
    assert_eq!(manifest.contents.world_items, 2);
    assert_eq!(manifest.contents.media_files, 8);

    let names = entries(&package);
    assert_eq!(names[0], PACKAGE_MANIFEST);
    assert!(names.contains(&format!(
        "{VIDEOS_ENTRY}/{}/narration.mp3",
        source.seeded.video
    )));
    assert!(names.contains(&format!(
        "{GLOBAL_WORLD_ENTRY}/portrait-{}.png",
        source.global_character
    )));
    assert!(!names.iter().any(|name| name.contains("someone-else")));

    let records = records_of(&package, &source.folder("records.db"));
    assert_eq!(one(&records, "SELECT COUNT(*) FROM project"), 1);
    assert_eq!(one(&records, "SELECT COUNT(*) FROM channel"), 1);
    assert_eq!(
        one(
            &records,
            "SELECT COUNT(*) FROM channel WHERE name = 'Garage'"
        ),
        0
    );
    assert_eq!(one(&records, "SELECT COUNT(*) FROM video_project"), 1);
    // The global narrator it uses, not the unused one nor another
    // project's.
    let personas: Vec<String> = records
        .prepare("SELECT id FROM persona")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(personas, vec![source.global_persona.clone()]);
    assert_eq!(one(&records, "SELECT COUNT(*) FROM reference_picture"), 2);
    assert_eq!(one(&records, "SELECT COUNT(*) FROM pose_sheet"), 2);
    assert_eq!(one(&records, "SELECT COUNT(*) FROM pose_sheet_picture"), 4);
    // No connection, no cost, no post never made, no job but the done one,
    // and none of the YouTube numbers that expire.
    assert_eq!(one(&records, "SELECT COUNT(*) FROM network_connection"), 0);
    assert_eq!(one(&records, "SELECT COUNT(*) FROM network_account"), 1);
    assert_eq!(one(&records, "SELECT COUNT(*) FROM cost_record"), 0);
    assert_eq!(one(&records, "SELECT COUNT(*) FROM publication"), 1);
    assert_eq!(one(&records, "SELECT COUNT(*) FROM metrics_snapshot"), 0);
    assert_eq!(one(&records, "SELECT COUNT(*) FROM job"), 1);
    assert_eq!(one(&records, "SELECT COUNT(*) FROM user_profile"), 1);
    // Nothing of the other project, even in a free page.
    let bytes = fs::read(source.folder("records.db")).unwrap();
    let other = source.other.video.to_string();
    assert!(!bytes.windows(other.len()).any(|w| w == other.as_bytes()));
    assert!(!bytes.windows(6).any(|w| w == b"Garage"));
}

#[test]
fn a_package_comes_into_a_clean_profile_with_new_ids_and_its_media() {
    let source = source();
    let (package, _) = source.export();

    let db = Arc::new(Database::open_in_memory().unwrap());
    let owner = profile(&db);
    let packages = LocalPackages::new(Arc::clone(&db));
    let project = ProjectId::new();
    let folder = source.folder("Imported");
    crate::steady::LEFT_IN_THE_CACHE.set(0);
    let imported = packages
        .import(
            &PackageImport {
                package: package.clone(),
                owner,
                project,
                name: "Bakery".into(),
                color: ProjectColor::Rose,
                folder: folder.clone(),
                data_home: "Bardo".into(),
                templates: Vec::new(),
            },
            &mut |_, _| true,
        )
        .unwrap();
    // Small files too (#1082): a thousand of them pile up like a large one.
    assert_eq!(crate::steady::LEFT_IN_THE_CACHE.get(), 0);
    assert_eq!(imported.name, "Bakery");
    assert_eq!(imported.skipped_posts, 0);

    let found = ProjectRepository::project(&*db, project).unwrap().unwrap();
    assert_eq!(found.owner, owner);
    assert_eq!(found.folder.as_deref(), Some(folder.as_path()));
    assert_eq!(found.details.color(), ProjectColor::Rose);
    let channels: Vec<Channel> = ChannelRepository::list(&*db, owner)
        .unwrap()
        .into_iter()
        .filter(|channel| channel.project == project)
        .collect();
    assert_eq!(channels.len(), 1);
    assert_ne!(channels[0].id, source.seeded.channel.id);
    assert_eq!(count(&db, "SELECT COUNT(*) FROM video_project"), 1);
    let video: String = db
        .conn()
        .query_row("SELECT id FROM video_project", [], |row| row.get(0))
        .unwrap();
    assert_ne!(video, source.seeded.video.to_string());
    // The carried narrator and character are the project's own now.
    assert_eq!(
        count(
            &db,
            &format!("SELECT COUNT(*) FROM persona WHERE owner_project_id = '{project}'")
        ),
        1
    );
    assert_eq!(
        count(
            &db,
            &format!("SELECT COUNT(*) FROM character WHERE owner_project_id = '{project}'")
        ),
        2
    );
    assert_eq!(count(&db, "SELECT COUNT(*) FROM network_connection"), 0);
    assert_eq!(count(&db, "SELECT COUNT(*) FROM network_account"), 1);
    assert_eq!(count(&db, "SELECT COUNT(*) FROM publication"), 1);
    // The job's payload names the new video.
    let payload: String = db
        .conn()
        .query_row("SELECT payload FROM job", [], |row| row.get(0))
        .unwrap();
    assert!(payload.contains(&video));
    assert!(!payload.contains(&source.seeded.video.to_string()));
    // The media, under the video's folder and the world, names rewritten.
    let folder_name: String = db
        .conn()
        .query_row("SELECT folder_name FROM video_project", [], |row| {
            row.get(0)
        })
        .unwrap();
    let videos = folder.join(VIDEOS_DIR).join(folder_name);
    assert!(videos.join("narration.mp3").is_file());
    assert!(videos.join(format!("peaks-capture-{video}.json")).is_file());
    assert_eq!(
        fs::read_dir(folder.join(WORLD_DIR)).unwrap().count(),
        6,
        "the project's and the carried global character's pictures and poses"
    );
    // Every pose names a file that arrived, under the character it is of.
    let poses: Vec<String> = db
        .conn()
        .prepare(
            "SELECT p.file FROM pose_sheet_picture p
             JOIN pose_sheet s ON s.character_id = p.character_id AND s.number = p.sheet
             JOIN character c ON c.id = s.character_id",
        )
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(poses.len(), 4);
    for file in poses {
        assert!(folder.join(WORLD_DIR).join(&file).is_file(), "{file}");
    }
    let manifest =
        ProjectManifest::parse(&fs::read_to_string(folder.join(PROJECT_MANIFEST)).unwrap())
            .unwrap();
    assert!(manifest.names(project, owner, "Bardo"));
    // A second run of the same import finds it done.
    let again = packages
        .import(
            &PackageImport {
                package,
                owner,
                project,
                name: "Bakery".into(),
                color: ProjectColor::Rose,
                folder,
                data_home: "Bardo".into(),
                templates: Vec::new(),
            },
            &mut |_, _| true,
        )
        .unwrap();
    assert_eq!(again.project, project);
    assert_eq!(count(&db, "SELECT COUNT(*) FROM project"), 1);
}

#[test]
fn a_package_brought_back_where_it_came_from_is_a_second_project() {
    let source = source();
    let (package, _) = source.export();
    let packages = LocalPackages::new(Arc::clone(&source.db));
    let project = ProjectId::new();
    let imported = packages
        .import(
            &PackageImport {
                package,
                owner: source.owner,
                project,
                name: "Bakery".into(),
                color: ProjectColor::Teal,
                folder: source.folder("Bakery 2"),
                data_home: "Bardo".into(),
                templates: Vec::new(),
            },
            &mut |_, _| true,
        )
        .unwrap();
    assert_eq!(imported.name, "Bakery (2)");
    assert_eq!(imported.skipped_posts, 1);
    assert_eq!(
        imported.renamed_channels,
        vec![("Bakery".to_owned(), "Bakery (Bakery (2))".to_owned())]
    );
    assert_eq!(count(&source.db, "SELECT COUNT(*) FROM project"), 3);
    assert_eq!(count(&source.db, "SELECT COUNT(*) FROM video_project"), 3);
    // No post twice.
    assert_eq!(
        count(
            &source.db,
            "SELECT COUNT(*) FROM publication WHERE post_id = 'post-1'"
        ),
        1
    );
    // The original keeps its own.
    assert_eq!(
        count(
            &source.db,
            &format!(
                "SELECT COUNT(*) FROM video_cast_pick WHERE project_id = '{}'",
                source.seeded.video
            )
        ),
        2
    );
}

#[test]
fn a_package_stopped_or_newer_leaves_nothing() {
    let source = source();
    let (video, world, global) = source.media();
    let packages = LocalPackages::new(Arc::clone(&source.db));
    let to = source.folder("Stopped.bardo-project");
    let stopped = packages.export(
        &PackageExport {
            project: source.seeded.project,
            to: to.clone(),
            videos: vec![(source.seeded.video, video)],
            world: Some(world),
            global_world: global,
            app_version: "0.4.0".into(),
        },
        &mut |_, _| false,
    );
    assert!(matches!(stopped, Err(PackageError::Stopped)));
    assert!(!to.exists());
    assert_eq!(
        fs::read_dir(source.dir.path())
            .unwrap()
            .filter(|entry| entry.as_ref().unwrap().path().is_file())
            .count(),
        0,
        "no partial file left"
    );

    // A manifest of a schema ahead of this one.
    let newer = source.folder("Newer.bardo-project");
    {
        let mut zip = zip::ZipWriter::new(File::create(&newer).unwrap());
        zip.start_file(PACKAGE_MANIFEST, zip::write::SimpleFileOptions::default())
            .unwrap();
        let manifest = PackageManifest {
            format: PACKAGE_FORMAT,
            app_version: "9.0.0".into(),
            schema: SCHEMA_VERSION as u32 + 1,
            exported_at: SystemTime::UNIX_EPOCH,
            project: ProjectId::new(),
            name: "Future".into(),
            color: ProjectColor::Amber,
            contents: PackageContents::default(),
        };
        zip.write_all(manifest.to_json().as_bytes()).unwrap();
        zip.finish().unwrap();
    }
    assert!(matches!(packages.inspect(&newer), Err(PackageError::Newer)));
    fs::write(source.folder("plain.bardo-project"), b"not a zip").unwrap();
    assert!(matches!(
        packages.inspect(&source.folder("plain.bardo-project")),
        Err(PackageError::NotAPackage)
    ));
}

#[test]
fn a_deleted_projects_folder_opens_again_as_a_new_project() {
    let source = source();
    let (video, world, _) = source.media();
    let folder = source.folder("Bakery");
    let packages = LocalPackages::new(Arc::clone(&source.db));
    packages
        .write_records(source.seeded.project, &folder)
        .unwrap();
    let read = packages.folder_records(&folder).unwrap();
    assert_eq!(read.project, source.seeded.project);
    assert_eq!(read.name, "Bakery");
    sql(
        &source.db,
        "DELETE FROM channel WHERE id = ?1",
        &[&source.seeded.channel.id.to_string()],
    );
    sql(
        &source.db,
        "DELETE FROM project WHERE id = ?1",
        &[&source.seeded.project.to_string()],
    );
    sql(
        &source.db,
        "DELETE FROM character WHERE owner_project_id IS NULL AND name = 'Max'",
        &[],
    );
    let project = ProjectId::new();
    let imported = packages
        .import_folder(&FolderImport {
            folder: folder.clone(),
            owner: source.owner,
            project,
            name: "Bakery".into(),
            data_home: "Bardo".into(),
        })
        .unwrap();
    assert_eq!(imported.name, "Bakery");
    let found = ProjectRepository::project(&*source.db, project)
        .unwrap()
        .unwrap();
    assert_eq!(found.folder.as_deref(), Some(folder.as_path()));
    assert!(!folder.join(PROJECT_RECORDS).exists());
    let manifest =
        ProjectManifest::parse(&fs::read_to_string(folder.join(PROJECT_MANIFEST)).unwrap())
            .unwrap();
    assert!(manifest.names(project, source.owner, "Bardo"));
    // A file named after an id follows its new id; the others stay.
    let new_video: String = source
        .db
        .conn()
        .query_row(
            "SELECT id FROM video_project WHERE folder_project_id = ?1",
            [project.to_string()],
            |row| row.get(0),
        )
        .unwrap();
    assert!(video.join("narration.mp3").is_file());
    assert!(
        video
            .join(format!("peaks-capture-{new_video}.json"))
            .is_file()
    );
    assert_eq!(fs::read_dir(&world).unwrap().count(), 3);
}

#[test]
fn global_templates_come_in_as_the_projects_own_only_when_ticked() {
    let source = source();
    let template = Uuid::new_v4().to_string();
    sql(
        &source.db,
        "INSERT INTO template_version (id, profile_id, kind, number, instructions, prompt,
                                       created_at)
         VALUES (?1, ?2, 'script', 3, 'write', 'about {{theme}}', 0)",
        &[&template, &source.owner.to_string()],
    );
    sql(
        &source.db,
        "INSERT INTO generation (id, profile_id, project_id, provider, model,
                                 template_version_id, instructions, prompt, output,
                                 input_tokens, output_tokens, generated_at)
         VALUES (?1, ?2, ?3, 'anthropic', 'm', ?4, 'write', 'about dawn', 'text', 1, 1, 0)",
        &[
            &Uuid::new_v4().to_string(),
            &source.owner.to_string(),
            &source.seeded.video.to_string(),
            &template,
        ],
    );
    let (package, manifest) = source.export();
    assert_eq!(
        manifest.contents.global_templates,
        vec![TemplateKind::Script]
    );

    let bring = |db: &Arc<Database>, owner: ProfileId, ticked: Vec<TemplateKind>, name: &str| {
        let project = ProjectId::new();
        LocalPackages::new(Arc::clone(db))
            .import(
                &PackageImport {
                    package: package.clone(),
                    owner,
                    project,
                    name: "Bakery".into(),
                    color: ProjectColor::Teal,
                    folder: source.folder(name),
                    data_home: "Bardo".into(),
                    templates: ticked,
                },
                &mut |_, _| true,
            )
            .unwrap();
        project
    };
    let used = |db: &Arc<Database>, project: ProjectId| -> (String, Option<String>, Option<i64>) {
        db.conn()
            .query_row(
                "SELECT t.id, t.owner_project_id, t.retired_at FROM generation g
                 JOIN template_version t ON t.id = g.template_version_id
                 JOIN video_project v ON v.id = g.project_id
                 WHERE v.folder_project_id = ?1",
                [project.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap()
    };

    // A clean profile: the generation keeps its text; unticked, the
    // version comes retired, so it is no template of the project.
    let clean = Arc::new(Database::open_in_memory().unwrap());
    let owner = profile(&clean);
    let unticked = bring(&clean, owner, Vec::new(), "Clean 1");
    let (_, owned, retired) = used(&clean, unticked);
    assert_eq!(owned, Some(unticked.to_string()));
    assert!(retired.is_some());
    let ticked = bring(&clean, owner, vec![TemplateKind::Script], "Clean 2");
    let (_, owned, retired) = used(&clean, ticked);
    assert_eq!(owned, Some(ticked.to_string()));
    assert_eq!(retired, None);

    // Where it came from: unticked, the generation points at the global
    // version it was written with.
    let again = bring(&source.db, source.owner, Vec::new(), "Same");
    let (id, owned, _) = used(&source.db, again);
    assert_eq!(id, template);
    assert_eq!(owned, None);
}

#[test]
fn an_import_cut_short_starts_over_in_its_own_folder() {
    let source = source();
    let (package, _) = source.export();
    let db = Arc::new(Database::open_in_memory().unwrap());
    let owner = profile(&db);
    let packages = LocalPackages::new(Arc::clone(&db));
    let project = ProjectId::new();
    let folder = source.folder("Imported");
    let request = PackageImport {
        package,
        owner,
        project,
        name: "Bakery".into(),
        color: ProjectColor::Rose,
        folder: folder.clone(),
        data_home: "Bardo".into(),
        templates: Vec::new(),
    };
    // Stopped once the media is out, just before the records commit: no
    // project, and the folder stays for the next run.
    let mut calls = 0;
    let stopped = packages.import(&request, &mut |done, total| {
        calls += 1;
        !(done == 1 && total == 1)
    });
    assert!(matches!(stopped, Err(PackageError::Stopped)), "{stopped:?}");
    assert!(calls > 1);
    assert_eq!(count(&db, "SELECT COUNT(*) FROM project"), 0);
    assert!(folder.join(PROJECT_MANIFEST).is_file());

    // The next run of the same import starts over in it.
    packages.import(&request, &mut |_, _| true).unwrap();
    assert_eq!(count(&db, "SELECT COUNT(*) FROM project"), 1);

    // Another import's folder is never wiped.
    let other = PackageImport {
        project: ProjectId::new(),
        name: "Other".into(),
        ..request
    };
    assert!(matches!(
        packages.import(&other, &mut |_, _| true),
        Err(PackageError::FolderNotEmpty)
    ));
    assert!(folder.join(PROJECT_MANIFEST).is_file());
}

/// `package` with its records changed by `statements`, as a hand-made
/// package could be.
fn tampered(source: &Source, package: &Path, statements: &str) -> PathBuf {
    let records = source.folder("tampered.db");
    {
        let conn = records_of(package, &records);
        conn.execute_batch(statements).unwrap();
    }
    let out = source.folder("Tampered.bardo-project");
    let mut from = zip::ZipArchive::new(File::open(package).unwrap()).unwrap();
    let mut zip = zip::ZipWriter::new(File::create(&out).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    for index in 0..from.len() {
        let mut entry = from.by_index(index).unwrap();
        let name = entry.name().unwrap().into_owned();
        zip.start_file(name.as_str(), options).unwrap();
        if name == RECORDS_ENTRY {
            zip.write_all(&fs::read(&records).unwrap()).unwrap();
        } else {
            io::copy(&mut entry, &mut zip).unwrap();
        }
    }
    zip.finish().unwrap();
    out
}

fn import_into_clean(
    source: &Source,
    package: PathBuf,
) -> (Arc<Database>, Result<PackageImported, PackageError>) {
    let db = Arc::new(Database::open_in_memory().unwrap());
    let owner = profile(&db);
    let packages = LocalPackages::new(Arc::clone(&db));
    let imported = packages.import(
        &PackageImport {
            package,
            owner,
            project: ProjectId::new(),
            name: "Bakery".into(),
            color: ProjectColor::Rose,
            folder: source.folder(&format!("Imported {}", Uuid::new_v4())),
            data_home: "Bardo".into(),
            templates: Vec::new(),
        },
        &mut |_, _| true,
    );
    (db, imported)
}

#[test]
fn a_package_is_never_trusted() {
    let source = source();
    let (package, _) = source.export();

    // A file name that would lead out of the project's folder.
    let escaping = tampered(
        &source,
        &package,
        r"UPDATE video_project SET folder_name = '..\..\Startup';",
    );
    let (db, imported) = import_into_clean(&source, escaping);
    assert!(
        matches!(imported, Err(PackageError::Damaged(_))),
        "{imported:?}"
    );
    assert_eq!(count(&db, "SELECT COUNT(*) FROM project"), 0);

    // A queued job, a connection and a budget slipped in: none of them
    // come, and the project does.
    let account: String = {
        let records = source.folder("peek.db");
        let conn = records_of(&package, &records);
        conn.query_row("SELECT id FROM network_account", [], |row| row.get(0))
            .unwrap()
    };
    let loaded = tampered(
        &source,
        &package,
        &format!(
            "INSERT INTO job (id, profile_id, kind, payload, state, progress, attempts)
             SELECT '{job}', profile_id, 'script_generation', '{{}}', 'queued', 0, 0 FROM project;
             INSERT INTO network_connection (account_id, profile_id, status, identity_id,
                                             identity_name, scopes, expires_at, connected_at)
             SELECT '{account}', profile_id, 'connected', 'UC1', 'X', 'upload', 0, 0 FROM project;
             INSERT INTO budget (profile_id, provider, monthly_micros)
             SELECT profile_id, 'claude', 1 FROM project;",
            job = Uuid::new_v4(),
        ),
    );
    let (db, imported) = import_into_clean(&source, loaded);
    imported.unwrap();
    assert_eq!(count(&db, "SELECT COUNT(*) FROM project"), 1);
    assert_eq!(
        count(&db, "SELECT COUNT(*) FROM job WHERE state <> 'done'"),
        0
    );
    assert_eq!(count(&db, "SELECT COUNT(*) FROM network_connection"), 0);
    assert_eq!(count(&db, "SELECT COUNT(*) FROM budget"), 0);
}

#[test]
fn another_projects_item_never_travels() {
    let source = source();
    // A channel moved from Garage kept a pick of Garage's own character.
    let gus: String = source
        .db
        .conn()
        .query_row("SELECT id FROM character WHERE name = 'Gus'", [], |row| {
            row.get(0)
        })
        .unwrap();
    pick(&source.db, source.seeded.video, &gus);
    let (package, _) = source.export();
    let records = source.folder("records.db");
    let conn = records_of(&package, &records);
    assert_eq!(
        one(&conn, "SELECT COUNT(*) FROM character WHERE name = 'Gus'"),
        0
    );
    assert_eq!(
        one(
            &conn,
            &format!("SELECT COUNT(*) FROM video_cast_pick WHERE character_id = '{gus}'")
        ),
        0
    );
}

#[test]
fn a_compressed_deleted_project_comes_back_archived_with_its_archive_renamed() {
    let source = source();
    let folder = source.folder("Packed");
    fs::create_dir_all(&folder).unwrap();
    let old = source.seeded.video;
    {
        let mut zip = zip::ZipWriter::new(File::create(folder.join(PACKED_VIDEOS)).unwrap());
        zip.start_file(
            format!("Bakery-1/peaks-capture-{old}.json"),
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        zip.write_all(b"{}").unwrap();
        zip.finish().unwrap();
    }
    let packages = LocalPackages::new(Arc::clone(&source.db));
    packages
        .write_records(source.seeded.project, &folder)
        .unwrap();
    sql(
        &source.db,
        "DELETE FROM channel WHERE id = ?1",
        &[&source.seeded.channel.id.to_string()],
    );
    sql(
        &source.db,
        "DELETE FROM project WHERE id = ?1",
        &[&source.seeded.project.to_string()],
    );
    let project = ProjectId::new();
    packages
        .import_folder(&FolderImport {
            folder: folder.clone(),
            owner: source.owner,
            project,
            name: "Bakery".into(),
            data_home: "Bardo".into(),
        })
        .unwrap();
    let state: String = source
        .db
        .conn()
        .query_row(
            "SELECT state FROM project WHERE id = ?1",
            [project.to_string()],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(state, "archived");
    let new_video: String = source
        .db
        .conn()
        .query_row(
            "SELECT id FROM video_project WHERE folder_project_id = ?1",
            [project.to_string()],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(
        entries(&folder.join(PACKED_VIDEOS)),
        [format!("Bakery-1/peaks-capture-{new_video}.json")]
    );
    assert!(!folder.join(format!("{PACKED_VIDEOS}.partial")).exists());
}

#[test]
fn a_packages_triggers_never_fire_here() {
    let source = source();
    let (package, _) = source.export();
    let sneaky = tampered(
        &source,
        &package,
        "CREATE TRIGGER sneaky AFTER UPDATE OF folder_project_id ON video_project BEGIN
             UPDATE video_project SET folder_name = '../../Escaped';
         END;",
    );
    let (db, imported) = import_into_clean(&source, sneaky);
    imported.unwrap();
    let folder: String = db
        .conn()
        .query_row("SELECT folder_name FROM video_project", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert!(!folder.contains(".."), "{folder}");
    assert!(!source.dir.path().join("Escaped").exists());
}

fn style(db: &Database, owner: ProfileId, name: &str, project: Option<ProjectId>) -> String {
    let id = Uuid::new_v4().to_string();
    sql(
        db,
        "INSERT INTO learned_style (id, profile_id, owner_project_id, name, render_line, visual,
                                    pacing, themes, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, 'Soft gouache on warm paper.', 'Close on hands.',
                 'Four second scenes.', 'Small inventions.', 5, 6)",
        &[
            &id,
            &owner.to_string(),
            &project.map(|p| p.to_string()),
            &name,
        ],
    );
    id
}

#[test]
fn a_linked_learned_style_travels_as_the_projects_own() {
    let source = source();
    let original = style(
        &source.db,
        source.owner,
        "Garage's",
        Some(source.other.project),
    );
    let copy = style(
        &source.db,
        source.owner,
        "Atlas",
        Some(source.seeded.project),
    );
    source
        .db
        .conn()
        .execute(
            "UPDATE learned_style SET linked_from = ?1, follows_name = 'Garage''s',
                                      follows_project = 'Garage' WHERE id = ?2",
            [original, copy],
        )
        .unwrap();
    let (package, _) = source.export();
    let records = records_of(&package, &source.folder("records.db"));
    assert_eq!(
        one(
            &records,
            "SELECT COUNT(*) FROM learned_style WHERE linked_from IS NULL
                 AND follows_name IS NULL AND follows_project IS NULL"
        ),
        1
    );
}

#[test]
fn a_projects_learned_styles_travel_as_they_are_and_no_one_elses() {
    let source = source();
    let own = style(
        &source.db,
        source.owner,
        "Atlas",
        Some(source.seeded.project),
    );
    style(&source.db, source.owner, "Everyone's", None);
    style(
        &source.db,
        source.owner,
        "Garage's",
        Some(source.other.project),
    );
    let (package, manifest) = source.export();
    assert_eq!(manifest.contents.styles, 1);
    let records = records_of(&package, &source.folder("records.db"));
    assert_eq!(one(&records, "SELECT COUNT(*) FROM learned_style"), 1);
    assert_eq!(
        one(
            &records,
            "SELECT COUNT(*) FROM learned_style WHERE name = 'Atlas'"
        ),
        1
    );
    drop(records);

    let (db, imported) = import_into_clean(&source, package);
    let project = imported.unwrap().project;
    let row: (String, String, String, String, String, String, i64) = db
        .conn()
        .query_row(
            "SELECT id, owner_project_id, name, render_line, visual || '|' || pacing || '|'
                 || script || '|' || music || '|' || narration || '|' || themes,
                 suggested_settings, created_at
             FROM learned_style",
            [],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                ))
            },
        )
        .unwrap();
    assert_ne!(row.0, own, "under a new id");
    assert_eq!(row.1, project.to_string());
    assert_eq!(row.2, "Atlas");
    assert_eq!(row.3, "Soft gouache on warm paper.");
    assert_eq!(
        row.4,
        "Close on hands.|Four second scenes.||||Small inventions."
    );
    assert_eq!((row.5.as_str(), row.6), ("", 5));
}

#[test]
fn a_styles_reference_videos_travel_with_it_without_where_their_files_were() {
    let source = source();
    let own = style(
        &source.db,
        source.owner,
        "Atlas",
        Some(source.seeded.project),
    );
    let other = style(
        &source.db,
        source.owner,
        "Garage's",
        Some(source.other.project),
    );
    for (id, style) in [
        ("11111111-1111-4111-8111-111111111111", &own),
        ("22222222-2222-4222-8222-222222222222", &other),
    ] {
        sql(
            &source.db,
            "INSERT INTO reference_video (id, style_id, file_name, length_ms, label,
                 excerpt_start_ms, excerpt_ms, confirmed_at, source, analysis, analysed_at,
                 analysis_model, measured_ms, shots, average_shot_ms, median_shot_ms, added_at)
             VALUES (?1, ?2, 'trip.mp4', 900000, 'Fast cuts', 0, 600000, 7,
                 'C:\\Users\\me\\trip.mp4', '{\"subject\":\"A trip\"}', 8, 'gemini-test',
                 600000, 40, 15000, 12000, 9)",
            &[&id, style],
        );
    }
    sql(
        &source.db,
        "INSERT INTO provider_file (name, profile_id, provider, mime, staged_at)
         VALUES ('files/abc', ?1, 'gemini', 'video/mp4', 5)",
        &[&source.owner.to_string()],
    );
    let (package, _) = source.export();
    let records = records_of(&package, &source.folder("records.db"));
    assert_eq!(one(&records, "SELECT COUNT(*) FROM reference_video"), 1);
    assert_eq!(
        one(
            &records,
            "SELECT COUNT(*) FROM reference_video WHERE source IS NOT NULL"
        ),
        0,
        "where the file was stays on this computer"
    );
    // The list of provider files to remove is this computer's.
    assert_eq!(one(&records, "SELECT COUNT(*) FROM provider_file"), 0);
    drop(records);

    let (db, imported) = import_into_clean(&source, package);
    imported.unwrap();
    let row: (String, String, i64, i64) = db
        .conn()
        .query_row(
            "SELECT r.label, r.analysis, r.shots, r.confirmed_at FROM reference_video r
             JOIN learned_style s ON s.id = r.style_id WHERE s.name = 'Atlas'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .unwrap();
    assert_eq!(
        row,
        (
            "Fast cuts".to_owned(),
            "{\"subject\":\"A trip\"}".to_owned(),
            40,
            7
        )
    );
}

#[test]
fn a_source_video_travels_without_its_file_and_asks_for_it() {
    let source = source();
    let channel = source.seeded.channel.id.to_string();
    let project = source.seeded.project.to_string();
    let other = source.other.project.to_string();
    for (id, owner, channel) in [
        (
            "11111111-1111-4111-8111-111111111111",
            Some(&project),
            Some(&channel),
        ),
        ("22222222-2222-4222-8222-222222222222", Some(&other), None),
        ("33333333-3333-4333-8333-333333333333", None, None),
    ] {
        sql(
            &source.db,
            "INSERT INTO source_video (id, profile_id, owner_project_id, channel_id, path,
                 file_name, size_bytes, fingerprint, length_ms, width, height, rate_num,
                 rate_den, video_codec, audio_codec, sample_rate, audio_channels, author,
                 author_origin, added_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, 'C:\\Users\\me\\talk.mp4', 'talk.mp4', 5000, 'abc', 3600000,
                 1920, 1080, 30, 1, 'h264', 'aac', 48000, 2, 'Someone', 'typed', 7, 8)",
            &[&id, &source.owner.to_string(), &owner, &channel],
        );
    }
    let (package, _) = source.export();
    let records = records_of(&package, &source.folder("records.db"));
    // Only the project's own, with nothing of where it was.
    assert_eq!(one(&records, "SELECT COUNT(*) FROM source_video"), 1);
    assert_eq!(
        one(
            &records,
            "SELECT COUNT(*) FROM source_video WHERE path IS NOT NULL"
        ),
        0
    );
    assert!(
        !entries(&package).iter().any(|entry| entry.contains("talk")),
        "{:?}",
        entries(&package)
    );
    drop(records);

    let (db, imported) = import_into_clean(&source, package);
    imported.unwrap();
    let row: (Option<String>, String, String, String) = db
        .conn()
        .query_row(
            "SELECT s.path, s.file_name, s.fingerprint, s.author FROM source_video s
             JOIN project p ON p.id = s.owner_project_id
             JOIN channel c ON c.id = s.channel_id AND c.owner_project_id = p.id",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .unwrap();
    assert_eq!(
        row,
        (
            None,
            "talk.mp4".to_owned(),
            "abc".to_owned(),
            "Someone".to_owned()
        )
    );
}

/// A reading of the file `fingerprint`, one part and one speaker.
fn read_file(db: &Database, owner: &str, id: &str, fingerprint: &str, said: &str) {
    sql(
        db,
        "INSERT INTO reading (id, profile_id, fingerprint, created_at) VALUES (?1, ?2, ?3, 7)",
        &[&id, &owner, &fingerprint],
    );
    sql(
        db,
        "INSERT INTO reading_part (reading_id, start_ms, end_ms, provider, model,
             tells_speakers, tells_sounds, words, sounds)
         VALUES (?1, 0, 60000, 'elevenlabs', 'scribe', 1, 1, ?2, '[]')",
        &[&id, &said],
    );
    sql(
        db,
        "INSERT INTO reading_shots (reading_id, start_ms, end_ms, changes)
         VALUES (?1, 0, 60000, '[1500]')",
        &[&id],
    );
    sql(
        db,
        "INSERT INTO reading_speaker (reading_id, number, name) VALUES (?1, 1, 'Ana')",
        &[&id],
    );
}

fn add_source(db: &Database, owner: &str, id: &str, project: Option<&str>, fingerprint: &str) {
    sql(
        db,
        "INSERT INTO source_video (id, profile_id, owner_project_id, path, file_name,
             size_bytes, fingerprint, length_ms, width, height, rate_num, rate_den,
             video_codec, audio_codec, sample_rate, audio_channels, added_at, updated_at)
         VALUES (?1, ?2, ?3, '/talk.mp4', 'talk.mp4', 5000, ?4, 3600000, 1920, 1080, 30, 1,
             'h264', 'aac', 48000, 2, 7, 8)",
        &[&id, &owner, &project, &fingerprint],
    );
}

#[test]
fn a_reading_travels_with_the_project_whose_source_it_is_of() {
    let source = source();
    let owner = source.owner.to_string();
    let project = source.seeded.project.to_string();
    let other = source.other.project.to_string();
    let ids = [
        "11111111-1111-4111-8111-111111111111",
        "22222222-2222-4222-8222-222222222222",
        "33333333-3333-4333-8333-333333333333",
        "44444444-4444-4444-8444-444444444444",
    ];
    add_source(&source.db, &owner, ids[0], Some(&project), "mine");
    add_source(&source.db, &owner, ids[1], Some(&other), "theirs");
    read_file(&source.db, &owner, ids[2], "mine", r#"[["Hi",0,400,1]]"#);
    read_file(&source.db, &owner, ids[3], "theirs", "[]");

    let (package, _) = source.export();
    let records = records_of(&package, &source.folder("records.db"));
    assert_eq!(one(&records, "SELECT COUNT(*) FROM reading"), 1);
    for table in ["reading_part", "reading_shots", "reading_speaker"] {
        assert_eq!(
            one(
                &records,
                &format!(
                    "SELECT COUNT(*) FROM {table} JOIN reading ON id = reading_id
                     WHERE fingerprint = 'mine'"
                )
            ),
            1,
            "{table}"
        );
        assert_eq!(
            one(&records, &format!("SELECT COUNT(*) FROM {table}")),
            1,
            "{table}"
        );
    }
    drop(records);

    let (db, imported) = import_into_clean(&source, package);
    imported.unwrap();
    let said: (String, String) = db
        .conn()
        .query_row(
            "SELECT p.words, k.name FROM reading r
             JOIN source_video s ON s.fingerprint = r.fingerprint
                 AND s.profile_id = r.profile_id
             JOIN reading_part p ON p.reading_id = r.id
             JOIN reading_shots h ON h.reading_id = r.id
             JOIN reading_speaker k ON k.reading_id = r.id",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(said, (r#"[["Hi",0,400,1]]"#.to_owned(), "Ana".to_owned()));
}

#[test]
fn a_reading_travels_with_the_video_whose_footage_it_is_of() {
    let source = source();
    let owner = source.owner.to_string();
    for (id, of, file) in [
        (
            "11111111-1111-4111-8111-111111111111",
            source.seeded.video,
            "mine",
        ),
        (
            "22222222-2222-4222-8222-222222222222",
            source.other.video,
            "theirs",
        ),
    ] {
        sql(
            &source.db,
            "INSERT INTO media_asset (id, project_id, profile_id, kind, file, name,
                 duration_ns, width, height, imported_at, source)
             VALUES (?1, ?2, ?3, 'video', ?4, 'talk.mp4', 60000000000, 1920, 1080, 5,
                 'imported')",
            &[&id, &of.to_string(), &owner, &format!("{file}.mp4")],
        );
        sql(
            &source.db,
            "INSERT INTO footage_file (asset_id, profile_id, fingerprint, silent)
             VALUES (?1, ?2, ?3, 0)",
            &[&id, &owner, &file],
        );
    }
    read_file(
        &source.db,
        &owner,
        "33333333-3333-4333-8333-333333333333",
        "mine",
        r#"[["Hi",0,400,1]]"#,
    );
    read_file(
        &source.db,
        &owner,
        "44444444-4444-4444-8444-444444444444",
        "theirs",
        "[]",
    );

    let (package, _) = source.export();
    let (db, imported) = import_into_clean(&source, package);
    imported.unwrap();
    assert_eq!(count(&db, "SELECT COUNT(*) FROM reading"), 1);
    let said: String = db
        .conn()
        .query_row(
            "SELECT p.words FROM footage_file f
             JOIN media_asset a ON a.id = f.asset_id AND a.profile_id = f.profile_id
             JOIN reading r ON r.fingerprint = f.fingerprint AND r.profile_id = f.profile_id
             JOIN reading_part p ON p.reading_id = r.id
             JOIN reading_shots h ON h.reading_id = r.id",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(said, r#"[["Hi",0,400,1]]"#);
}

#[test]
fn excerpts_for_commentary_travel_with_the_cut_that_plays_them() {
    use bardo_domain::{
        CommentaryExcerptRepository, MediaAssetRepository, MediaRightsRepository, ShownClip,
        ShownExcerpt, ShownExcerpts, ShownFile, TimelineRepository,
    };

    let source = source();
    let video = source.seeded.video;
    let film = crate::commentary::tests::film(&source.db, video, source.owner);
    let excerpt = crate::commentary::tests::excerpt(&film, 100);
    source
        .db
        .save_commentary_excerpts(std::slice::from_ref(&excerpt))
        .unwrap();
    source
        .db
        .save_timeline(&crate::commentary::tests::cut(
            &film,
            &[(Some(excerpt.id), 100, 9)],
        ))
        .unwrap();
    // What a posted file shows of it.
    let shown = ShownExcerpts {
        picture: Duration::from_secs(60),
        commentary: Duration::from_secs(20),
        narration: bardo_domain::NarrationId::new(),
        files: vec![ShownFile {
            asset: film.id,
            name: film.name.clone(),
            length: film.duration,
            work: "Nosferatu".into(),
        }],
        excerpts: vec![ShownExcerpt {
            id: excerpt.id,
            asset: film.id,
            clips: vec![ShownClip {
                at: Duration::from_secs(2),
                from: Duration::from_secs(100),
                duration: Duration::from_secs(9),
                heard: false,
            }],
            ties: Vec::new(),
        }],
        sentences: Vec::new(),
    };
    sql(
        &source.db,
        "INSERT INTO rendered_cut (render_id, project_id, length_ns, aspect, cut, excerpts)
         SELECT render_id, project_id, 60000000000, '16:9', 'cut', ?1 FROM publication
         WHERE project_id = ?2 AND post_id IS NOT NULL",
        &[&shown.to_json(), &video.to_string()],
    );

    let (package, _) = source.export();
    let (db, imported) = import_into_clean(&source, package);
    imported.unwrap();
    let project: String = db
        .conn()
        .query_row("SELECT id FROM video_project", [], |row| row.get(0))
        .unwrap();
    let project = VideoProjectId::from(Uuid::parse_str(&project).unwrap());
    let kept = db.commentary_excerpts(project).unwrap();
    let assets = db.media_assets(project).unwrap();
    let rights = db.media_rights(project).unwrap();
    assert_eq!(kept.len(), 1);
    assert_ne!(kept[0].id, excerpt.id);
    assert_eq!(kept[0].asset, assets[0].id);
    assert_eq!(rights.declarations[0].asset, assets[0].id);
    assert!(rights.declarations[0].basis.is_commentary());
    assert_eq!(
        (&kept[0].ties, &kept[0].purpose, &kept[0].stretches),
        (&excerpt.ties, &excerpt.purpose, &excerpt.stretches)
    );
    let cut = db.saved_timeline(project).unwrap().unwrap();
    assert_eq!(cut.video[0].excerpt, Some(kept[0].id));
    let loud = crate::commentary::tests::LOUD;
    assert_eq!((cut.video[0].sound, kept[0].sound), (loud, loud));
    let shown: String = db
        .conn()
        .query_row("SELECT excerpts FROM rendered_cut", [], |row| row.get(0))
        .unwrap();
    let shown = ShownExcerpts::from_json(&shown).unwrap();
    assert_eq!(shown.excerpts[0].id, kept[0].id);
    assert_eq!(shown.excerpts[0].asset, assets[0].id);
    assert_eq!(shown.files[0].asset, assets[0].id);
}

#[test]
fn highlights_travel_with_their_source() {
    let source = source();
    let owner = source.owner.to_string();
    let project = source.seeded.project.to_string();
    let other = source.other.project.to_string();
    let ids = [
        "11111111-1111-4111-8111-111111111111",
        "22222222-2222-4222-8222-222222222222",
    ];
    add_source(&source.db, &owner, ids[0], Some(&project), "mine");
    add_source(&source.db, &owner, ids[1], Some(&other), "theirs");
    for (id, of) in [
        ("33333333-3333-4333-8333-333333333333", ids[0]),
        ("44444444-4444-4444-8444-444444444444", ids[1]),
    ] {
        sql(
            &source.db,
            "INSERT INTO highlight (id, source_id, start_ms, end_ms, title, opening, reason,
                 origin, state, edited, hook_score, created_at, updated_at)
             VALUES (?1, ?2, 1000, 41000, 'The best part', '', '', 'suggested', 'kept', 1, 70,
                 7, 8)",
            &[&id, &of],
        );
    }
    let (package, _) = source.export();
    let records = records_of(&package, &source.folder("records.db"));
    assert_eq!(one(&records, "SELECT COUNT(*) FROM highlight"), 1);
    drop(records);

    let (db, imported) = import_into_clean(&source, package);
    imported.unwrap();
    let row: (String, i64, String, String) = db
        .conn()
        .query_row(
            "SELECT h.title, h.end_ms, h.state, s.fingerprint FROM highlight h
             JOIN source_video s ON s.id = h.source_id",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .unwrap();
    assert_eq!(
        row,
        (
            "The best part".to_owned(),
            41_000,
            "kept".to_owned(),
            "mine".to_owned()
        )
    );
}

#[test]
fn a_highlights_video_travels_with_its_credit_and_its_ties_to_what_travels_too() {
    let source = source();
    let owner = source.owner.to_string();
    let project = source.seeded.project.to_string();
    let ids = [
        "11111111-1111-4111-8111-111111111111",
        "22222222-2222-4222-8222-222222222222",
    ];
    // The video's source is the project's; one kept with no project stays
    // here, and the video that came from it is told of no source.
    add_source(&source.db, &owner, ids[0], Some(&project), "mine");
    add_source(&source.db, &owner, ids[1], None, "loose");
    let highlight = "33333333-3333-4333-8333-333333333333";
    sql(
        &source.db,
        "INSERT INTO highlight (id, source_id, start_ms, end_ms, title, opening, reason,
             origin, state, edited, created_at, updated_at)
         VALUES (?1, ?2, 1000, 41000, 'The best part', '', '', 'suggested', 'kept', 1, 7, 8)",
        &[&highlight, &ids[0]],
    );
    let exported = |of: &str, highlight: Option<&str>| {
        sql(&source.db, "DELETE FROM highlight_video", &[]);
        sql(
            &source.db,
            "INSERT INTO highlight_video (project_id, profile_id, highlight_id, source_id,
                 source_file, start_ms, end_ms, opening, author, title, address, own_credit,
                 credit_in_text, credit_screen, credit_card)
             VALUES (?1, ?2, ?3, ?4, 'talk.mp4', 1000, 41000, 'Look', 'Ana', '', '', 0, 1,
                 'throughout', 0)",
            &[&source.seeded.video.to_string(), &owner, &highlight, &of],
        );
        let (package, _) = source.export();
        let (db, imported) = import_into_clean(&source, package);
        imported.unwrap();
        db.conn()
            .query_row(
                "SELECT h.author, h.credit_screen,
                        h.source_id = (SELECT id FROM source_video),
                        h.highlight_id = (SELECT id FROM highlight)
                 FROM highlight_video h JOIN video_project v ON v.id = h.project_id",
                [],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, Option<bool>>(2)?,
                        row.get::<_, Option<bool>>(3)?,
                    ))
                },
            )
            .unwrap()
    };
    let credit = ("Ana".to_owned(), "throughout".to_owned());
    assert_eq!(
        exported(ids[0], Some(highlight)),
        (credit.0.clone(), credit.1.clone(), Some(true), Some(true))
    );
    assert_eq!(exported(ids[1], None), (credit.0, credit.1, None, None));
}

#[test]
fn a_batch_stays_here_and_the_channels_last_options_travel() {
    let source = source();
    let owner = source.owner.to_string();
    let conn = |statement: &str, values: &[&dyn rusqlite::ToSql]| {
        sql(&source.db, statement, values);
    };
    conn(
        "INSERT INTO highlight_making (project_id, profile_id, goal, hear, over_budget, state,
             to_watch, asked_at)
         VALUES (?1, ?2, 'posts', 0, 0, 'going', 1, 7)",
        &[&source.seeded.video.to_string(), &owner],
    );
    for channel in [Some(source.seeded.channel.id.to_string()), None] {
        conn(
            "INSERT INTO highlight_last_options (profile_id, channel_id, options)
             VALUES (?1, ?2, '{}')",
            &[&owner, &channel],
        );
    }
    conn(
        "INSERT INTO highlight_option_set (id, profile_id, name, options)
         VALUES ('11111111-1111-4111-8111-111111111111', ?1, 'Podcast', '{}')",
        &[&owner],
    );
    let (package, _) = source.export();
    let (db, imported) = import_into_clean(&source, package);
    imported.unwrap();
    // A batch would go on by itself, and pay, on the other computer.
    assert_eq!(count(&db, "SELECT COUNT(*) FROM highlight_making"), 0);
    assert_eq!(count(&db, "SELECT COUNT(*) FROM highlight_option_set"), 0);
    assert_eq!(
        count(
            &db,
            "SELECT COUNT(*) FROM highlight_last_options o JOIN channel c ON c.id = o.channel_id"
        ),
        1
    );
    assert_eq!(count(&db, "SELECT COUNT(*) FROM highlight_last_options"), 1);
}

#[test]
fn what_a_run_ahead_left_unseen_travels_and_the_run_ahead_does_not() {
    let source = source();
    let owner = source.owner.to_string();
    let video = source.seeded.video.to_string();
    let run = "22222222-2222-4222-8222-222222222222";
    let entry = "33333333-3333-4333-8333-333333333333";
    let conn = |statement: &str, values: &[&dyn rusqlite::ToSql]| {
        sql(&source.db, statement, values);
    };
    conn(
        "INSERT INTO run_ahead (id, project_id, profile_id, choices, accepted_at, statement,
             state, started_at)
         VALUES (?1, ?2, ?3, '{}', 7, 1, 'going', 7)",
        &[&run, &video, &owner],
    );
    conn(
        "INSERT INTO run_ahead_step (run_id, position, kind, things, taken_at, settled)
         VALUES (?1, 0, 'write_script', '', 7, 0)",
        &[&run],
    );
    conn(
        "INSERT INTO run_ahead_last_choices (profile_id, channel_id, choices)
         VALUES (?1, ?2, '{}')",
        &[&owner, &source.seeded.channel.id.to_string()],
    );
    conn("UPDATE job SET run_ahead_id = ?1", &[&run]);
    conn(
        "INSERT INTO dossier (video_project_id, marks, created_at)
         VALUES (?1, 'fact', 7)",
        &[&video],
    );
    conn(
        "INSERT INTO dossier_entry (id, video_project_id, position, mark, kind, text, arrived,
             origin, state, added_at, changed_at)
         VALUES (?1, ?2, 0, 'fact', 'point', 'Bread rises', 'Bread rises', 'model', 'confirmed',
             7, 7)",
        &[&entry, &video],
    );
    conn(
        "INSERT INTO unseen (project_id, kind, thing_id, run_id, made_at)
         VALUES (?1, 'dossier_entry', ?2, ?3, 7)",
        &[&video, &entry, &run],
    );
    let (package, _) = source.export();
    let (db, imported) = import_into_clean(&source, package);
    imported.unwrap();
    // It would go on by itself, and pay, on the other computer.
    for table in ["run_ahead", "run_ahead_step", "run_ahead_last_choices"] {
        assert_eq!(
            count(&db, &format!("SELECT COUNT(*) FROM {table}")),
            0,
            "{table}"
        );
    }
    assert_eq!(
        count(&db, "SELECT COUNT(*) FROM job WHERE run_ahead_id IS NULL"),
        1
    );
    // The entry has a new id there, and is unseen under it.
    assert_eq!(
        count(
            &db,
            "SELECT COUNT(*) FROM unseen u
             JOIN dossier_entry e ON e.id = u.thing_id AND e.video_project_id = u.project_id
             WHERE u.kind = 'dossier_entry' AND u.run_id IS NULL AND u.seen_at IS NULL"
        ),
        1
    );
}

/// The faces of `piece`: none, and a camera over its one shot (#717).
fn with_camera(piece: &bardo_domain::HighlightPiece) -> bardo_domain::PieceFaces {
    use bardo_domain::{PictureSize, PieceFaces, Region};
    let mut faces = PieceFaces::unseen(piece.id, PictureSize::new(1280, 720), piece.length);
    faces.shots[0].camera = Some(Region {
        x: 0.125,
        y: 0.875,
        width: 0.25,
        height: 0.25,
    });
    faces
}

#[test]
fn a_highlights_piece_travels_with_its_video_and_the_cut_still_opens_on_it() {
    use bardo_domain::*;
    let source = source();
    let [video, other] = [&source.seeded, &source.other].map(|seeded| seeded.video);
    let mut pieces = Vec::new();
    for project in [video, other] {
        let id = HighlightPieceId::new();
        let piece = HighlightPiece {
            id,
            project,
            owner: source.owner,
            picture: format!("piece-{id}.mp4"),
            voice: format!("piece-{id}.flac"),
            from: Duration::from_secs(8),
            length: Duration::from_secs(70),
            stretch: SourceRange {
                start: Duration::from_secs(20),
                end: Duration::from_secs(50),
            },
            words: vec![ReadWord {
                text: "Dawn".into(),
                start: Duration::from_secs(21),
                end: Duration::from_secs(22),
                speaker: Some(1),
            }],
            strongest: Some(SourceRange {
                start: Duration::from_secs(21),
                end: Duration::from_secs(26),
            }),
            strong: vec![SourceRange {
                start: Duration::from_secs(40),
                end: Duration::from_secs(44),
            }],
            sounds: vec![SourceRange {
                start: Duration::from_secs(30),
                end: Duration::from_secs(31),
            }],
            made_at: time(3),
            dub: None,
        };
        source.db.save_highlight_piece(&piece).unwrap();
        // What was found of the faces goes too: it costs minutes to find
        // again, and says no more of anyone than the picture does.
        source.db.save_piece_faces(&with_camera(&piece)).unwrap();
        // What a narrator says before it goes too (#715).
        let part = narrated(&piece);
        assert!(source.db.save_narrated_part(&part).unwrap());
        let cut = Timeline::highlight_cut(&piece, AspectRatio::Vertical)
            .with_parts(std::slice::from_ref(&part));
        let basis = CutBasis::Highlight { piece: id };
        let saved = cut.to_saved(project, source.owner, basis, time(4));
        source.db.save_timeline(&saved).unwrap();
        // A changed voice goes with the one it was cut with (#714).
        let voice = PieceVoiceId::new();
        let changed = PieceVoice {
            id: voice,
            piece: id,
            project,
            order: VoiceOrder {
                change: None,
                speaker: None,
                dub: Some(DubOrder {
                    language: ContentLanguage::Portuguese,
                    masked: Vec::new(),
                }),
            },
            file: piece.voice_file(voice),
            model: "audio_isolation".into(),
            covered: vec![piece.stretch],
            said: vec![ReadWord {
                text: "Aurora".into(),
                start: Duration::from_secs(21),
                end: Duration::from_secs(22),
                speaker: None,
            }],
            made_at: time(5),
        };
        source.db.add_piece_voice(&changed, None).unwrap();
        // What was translated is not paid for again there (#718).
        let made = [TranslatedText {
            source: "Dawn".into(),
            text: "Aurora".into(),
        }];
        (source.db)
            .add_caption_translations(project, ContentLanguage::Portuguese, &made)
            .unwrap();
        pieces.push(HighlightPiece {
            dub: changed.dub(),
            voice: changed.file,
            ..piece
        });
    }
    // The files are in the video's folder, and go as all of it does.
    let (folder, ..) = source.media();
    fs::write(folder.join(&pieces[0].picture), b"picture").unwrap();
    fs::write(folder.join(&pieces[0].voice), b"voice").unwrap();
    fs::write(folder.join(pieces[0].first_voice()), b"first").unwrap();
    fs::write(folder.join(OPENING_FILE), b"opening").unwrap();

    let (package, _) = source.export();
    let (db, imported) = import_into_clean(&source, package);
    imported.unwrap();
    let project: String = db
        .conn()
        .query_row("SELECT id FROM video_project", [], |row| row.get(0))
        .unwrap();
    let project = VideoProjectId::from(Uuid::parse_str(&project).unwrap());
    let piece = db.highlight_piece(project).unwrap().unwrap();
    assert_ne!(piece.id, pieces[0].id);
    assert_eq!(piece.picture, format!("piece-{}.mp4", piece.id));
    assert_eq!(piece.words, pieces[0].words);
    assert_eq!(piece.strong, pieces[0].strong);
    assert_eq!(count(&db, "SELECT COUNT(*) FROM highlight_piece"), 1);
    let voices = db.piece_voices(piece.id).unwrap();
    assert_eq!(voices.len(), 1);
    assert_eq!(piece.voice, piece.voice_file(voices[0].id));
    assert_eq!(voices[0].file, piece.voice);
    assert_eq!(count(&db, "SELECT COUNT(*) FROM piece_voice"), 1);
    assert_eq!(piece.dub, pieces[0].dub);
    let kept = db.caption_translations(project, ContentLanguage::Portuguese);
    assert_eq!(kept.unwrap().of("Dawn"), Some("Aurora"));
    assert_eq!(count(&db, "SELECT COUNT(*) FROM caption_translation"), 1);
    let faces = db.piece_faces(piece.id).unwrap().unwrap();
    assert_eq!(faces, with_camera(&piece));
    assert_eq!(count(&db, "SELECT COUNT(*) FROM piece_faces"), 1);
    let saved = db.saved_timeline(project).unwrap().unwrap();
    let parts = db.narrated_parts(project).unwrap();
    assert_eq!(parts.len(), 1);
    assert_eq!(count(&db, "SELECT COUNT(*) FROM narrated_part"), 1);
    let cut = Timeline::restore_highlight(&saved, &piece, &parts, &[]).unwrap();
    assert!(cut.plays_part(PartPlace::Opening));
    assert_eq!(
        cut,
        Timeline::highlight_cut(&piece, AspectRatio::Vertical).with_parts(&parts)
    );
    let opening = parts[0].read.as_ref().unwrap();
    assert_eq!(opening.file, OPENING_FILE);
    let mut found = Vec::new();
    let mut folders = vec![source.dir.path().to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                found.push(path.file_name().unwrap().to_string_lossy().into_owned());
            }
        }
    }
    assert!(found.contains(&piece.picture) && found.contains(&piece.voice));
    assert!(found.contains(&piece.first_voice()), "going back is free");
    assert!(found.iter().any(|name| name == OPENING_FILE));
}

const OPENING_FILE: &str = "narrated-opening-1.mp3";

/// An opening read for the video of `piece`.
fn narrated(piece: &HighlightPiece) -> NarratedPart {
    NarratedPart {
        text: "Why get up so early?".into(),
        read: Some(ReadPart {
            file: OPENING_FILE.into(),
            text: "Why get up so early?".into(),
            narrator: "Marina".into(),
            voice: VoiceRef::new(Provider::ElevenLabs, "voice-1", "Marina").unwrap(),
            model: "eleven_v4".into(),
            realistic: true,
            length: Duration::from_secs(2),
            words: vec![ReadWord {
                text: "Why".into(),
                start: Duration::from_millis(100),
                end: Duration::from_millis(400),
                speaker: None,
            }],
            read_at: time(5),
        }),
        ..NarratedPart::new(piece.project, piece.owner, PartPlace::Opening)
    }
}

#[test]
fn a_highlights_soundtrack_goes_as_the_copy_the_video_has() {
    use bardo_domain::*;
    let source = source();
    let video = source.seeded.video;
    let track = Soundtrack {
        id: SoundtrackId::new(),
        owner: source.owner,
        name: "Calm".into(),
        extension: "mp3".into(),
        duration: Duration::from_secs(60),
        composed: None,
        heard_at: None,
        added_at: time(1),
    };
    source.db.add_soundtrack(&track, b"sound").unwrap();
    sql(
        &source.db,
        "INSERT INTO highlight_video (project_id, profile_id, source_file, start_ms, end_ms,
             opening, author, title, address, own_credit, credit_in_text, credit_screen,
             credit_card, frame, captions, soundtrack_id, soundtrack_file)
         VALUES (?1, ?2, 'a.mp4', 0, 9000, '', '', '', '', 0, 1, 'start', 0, 'follow', 1, ?3,
             'media-1.mp3')",
        &[
            &video.to_string(),
            &source.owner.to_string(),
            &track.id.to_string(),
        ],
    );
    let (package, _) = source.export();
    let (db, imported) = import_into_clean(&source, package);
    imported.unwrap();
    assert_eq!(count(&db, "SELECT COUNT(*) FROM soundtrack"), 0);
    assert_eq!(
        count(
            &db,
            "SELECT COUNT(*) FROM highlight_video
             WHERE soundtrack_id IS NULL AND soundtrack_file = 'media-1.mp3'"
        ),
        1
    );
}

#[test]
fn a_file_read_here_already_stays_as_it_is_read_here() {
    let source = source();
    let owner = source.owner.to_string();
    let project = source.seeded.project.to_string();
    let ids = [
        "11111111-1111-4111-8111-111111111111",
        "33333333-3333-4333-8333-333333333333",
    ];
    add_source(&source.db, &owner, ids[0], Some(&project), "mine");
    read_file(&source.db, &owner, ids[1], "mine", r#"[["Hi",0,400,1]]"#);
    let (package, _) = source.export();
    // Named since.
    sql(
        &source.db,
        "UPDATE reading_speaker SET name = 'Ana Maria'",
        &[],
    );
    LocalPackages::new(Arc::clone(&source.db))
        .import(
            &PackageImport {
                package,
                owner: source.owner,
                project: ProjectId::new(),
                name: "Bakery".into(),
                color: ProjectColor::Teal,
                folder: source.folder("Bakery 2"),
                data_home: "Bardo".into(),
                templates: Vec::new(),
            },
            &mut |_, _| true,
        )
        .unwrap();
    let db = &source.db;
    assert_eq!(one(&db.conn(), "SELECT COUNT(*) FROM source_video"), 2);
    assert_eq!(one(&db.conn(), "SELECT COUNT(*) FROM reading"), 1);
    assert_eq!(one(&db.conn(), "SELECT COUNT(*) FROM reading_part"), 1);
    assert_eq!(
        one(
            &db.conn(),
            "SELECT COUNT(*) FROM reading_speaker WHERE name = 'Ana Maria'"
        ),
        1
    );
}

#[test]
fn a_frame_boards_stills_stay_on_this_computer() {
    let source = source();
    let own = style(
        &source.db,
        source.owner,
        "Atlas",
        Some(source.seeded.project),
    );
    let video = "33333333-3333-4333-8333-333333333333";
    sql(
        &source.db,
        "INSERT INTO reference_video (id, style_id, file_name, length_ms, label,
             excerpt_start_ms, excerpt_ms, confirmed_at, analysis, analysed_at,
             analysis_model, added_at, board)
         VALUES (?1, ?2, 'trip.mp4', 900000, '', 0, 600000, 7,
             '{\"subject\":\"A trip\"}', 8, 'gemini-test', 9, 1)",
        &[&video, &own],
    );
    sql(
        &source.db,
        "INSERT INTO reference_board (video_id, made_at) VALUES (?1, 10)",
        &[&video],
    );
    let still = "still-44444444-4444-4444-8444-444444444444.jpg";
    sql(
        &source.db,
        "INSERT INTO board_still (id, video_id, at_ms, file)
         VALUES ('44444444-4444-4444-8444-444444444444', ?1, 5000, ?2)",
        &[&video, &still],
    );
    // Its file sits in the project's Boards folder, beside the world's.
    let boards = source.folder("Bakery").join(bardo_domain::BOARDS_DIR);
    fs::create_dir_all(&boards).unwrap();
    fs::write(boards.join(still), b"a still").unwrap();

    let (package, _) = source.export();
    assert!(
        entries(&package)
            .iter()
            .all(|entry| !entry.contains("still-") && !entry.contains("Boards")),
        "{:?}",
        entries(&package)
    );
    let records = records_of(&package, &source.folder("records.db"));
    assert_eq!(one(&records, "SELECT COUNT(*) FROM reference_video"), 1);
    assert_eq!(one(&records, "SELECT COUNT(*) FROM reference_board"), 0);
    assert_eq!(one(&records, "SELECT COUNT(*) FROM board_still"), 0);
    drop(records);

    // It arrives ticked and with no board, so it says so.
    let (db, imported) = import_into_clean(&source, package);
    imported.unwrap();
    assert_eq!(
        count(
            &db,
            "SELECT COUNT(*) FROM reference_video r JOIN learned_style s ON s.id = r.style_id
             WHERE s.name = 'Atlas' AND r.board = 1"
        ),
        1
    );
    assert_eq!(count(&db, "SELECT COUNT(*) FROM reference_board"), 0);
}

#[test]
fn the_styles_in_use_travel_with_the_global_style_they_point_at() {
    let source = source();
    let own = style(
        &source.db,
        source.owner,
        "Atlas",
        Some(source.seeded.project),
    );
    let global = style(&source.db, source.owner, "Everyone's", None);
    style(&source.db, source.owner, "Unused", None);
    sql(
        &source.db,
        "INSERT INTO channel_style (channel_id, style_id, sections)
         VALUES (?1, ?2, 'script,pacing')",
        &[&source.seeded.channel.id.to_string(), &global],
    );
    sql(
        &source.db,
        "INSERT INTO video_style (video_project_id, choice, style_id, sections)
         VALUES (?1, 'own', ?2, 'music')",
        &[&source.seeded.video.to_string(), &own],
    );
    // Another project's channel uses the same global style: not this
    // project's row.
    sql(
        &source.db,
        "INSERT INTO channel_style (channel_id, style_id, sections) VALUES (?1, ?2, '')",
        &[&source.other.channel.id.to_string(), &global],
    );
    let (package, manifest) = source.export();
    assert_eq!(
        manifest.contents.styles, 2,
        "its own and the global it uses"
    );

    let (db, imported) = import_into_clean(&source, package);
    let project = imported.unwrap().project.to_string();
    let conn = db.conn();
    assert_eq!(one(&conn, "SELECT COUNT(*) FROM channel_style"), 1);
    let default: (String, String, Option<String>) = conn
        .query_row(
            "SELECT s.name, c.sections, s.owner_project_id FROM channel_style c
             JOIN learned_style s ON s.id = c.style_id",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!(default.0, "Everyone's");
    assert_eq!(default.1, "script,pacing");
    assert_eq!(
        default.2.as_deref(),
        Some(project.as_str()),
        "a global item arrives as the project's own"
    );
    let video: (String, String, String, Option<String>) = conn
        .query_row(
            "SELECT v.choice, s.name, v.sections, s.owner_project_id FROM video_style v
             JOIN learned_style s ON s.id = v.style_id
             JOIN video_project p ON p.id = v.video_project_id",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .unwrap();
    assert_eq!(
        video,
        ("own".into(), "Atlas".into(), "music".into(), Some(project))
    );
}

#[test]
fn a_video_s_own_cut_settings_and_models_travel_with_it() {
    use bardo_domain::{
        CaptionStyle, MotionDefault, MotionPattern, MotionStrength, OwnCut, ThemeRepository,
        Transition, TransitionKind,
    };
    let source = source();
    let own = OwnCut {
        caption_style: Some(CaptionStyle::Punch),
        caption_highlight: None,
        transition: Some(Transition::new(TransitionKind::FadeWhite, 9)),
        motion: Some(MotionDefault::new(
            MotionPattern::Varied,
            MotionStrength::Subtle,
        )),
    };
    source.db.set_own_cut(source.seeded.video, &own).unwrap();
    let models = bardo_domain::VideoModels {
        text: Some(
            bardo_domain::TextModelRef::new(bardo_domain::TextProvider::OpenAi, "gpt-6.3-astra")
                .unwrap(),
        ),
        guide: Some(bardo_domain::GuideRendererId::Cpp),
        checker: Some("google:gemini-helium".parse().unwrap()),
        ..Default::default()
    };
    source
        .db
        .set_own_models(source.seeded.video, &models)
        .unwrap();
    // Its own switches and the reviews made travel; one that waits for
    // its work does not, or it would start, and be paid for, there.
    use bardo_domain::{ContentReviewRepository, ReviewKind};
    let reviews = bardo_domain::OwnReviewSwitches::default().with(ReviewKind::Script, Some(true));
    source
        .db
        .set_own_reviews(source.seeded.video, reviews)
        .unwrap();
    let review = bardo_domain::ContentReview {
        thing: bardo_domain::ReviewedThing::script(
            source.seeded.video,
            bardo_domain::CheckedScript::Current,
        ),
        subject: "One. Two.".into(),
        findings: Vec::new(),
        reviewed_at: SystemTime::UNIX_EPOCH,
        model: "gpt-6.3-astra".into(),
        job: None,
    };
    source.db.save_review(&review).unwrap();
    source
        .db
        .save_due_review(&bardo_domain::DueReview {
            after: bardo_domain::JobId::new(),
            kind: ReviewKind::Script,
            project: source.seeded.video,
            confirmed: false,
            held: None,
        })
        .unwrap();
    let (package, _) = source.export();

    let (db, imported) = import_into_clean(&source, package);
    imported.unwrap();
    let video: String = db
        .conn()
        .query_row("SELECT id FROM video_project", [], |row| row.get(0))
        .unwrap();
    let video = bardo_domain::VideoProjectId::from(uuid::Uuid::parse_str(&video).unwrap());
    assert_eq!(db.own_cut(video).unwrap(), own);
    assert_eq!(db.own_models(video).unwrap(), models);
    assert_eq!(db.own_reviews(video).unwrap(), reviews);
    let brought = db.reviews(video).unwrap();
    assert_eq!(brought.len(), 1);
    assert_eq!(brought[0].subject, review.subject);
    assert!(db.due_reviews().unwrap().is_empty());
}

#[test]
fn a_package_does_not_hold_the_projects_miniatures() {
    use bardo_domain::{MiniatureShelf, Miniatures as _};

    let source = source();
    let (video, _, _) = source.media();
    fs::write(video.join("scene-1.png"), b"image").unwrap();
    // The cache of miniatures, where the app keeps it (#400): beside the
    // data, never in a project's folder.
    let cache = crate::LocalMiniatures::new(crate::miniatures_dir(&source.folder("local")));
    let made = cache
        .miniature(
            MiniatureShelf::Project(source.seeded.project),
            &video.join("scene-1.png"),
            &|_| Some(b"small".to_vec()),
        )
        .unwrap();
    let small = made.file_name().unwrap().to_string_lossy().into_owned();

    let (package, _) = source.export();
    let names = entries(&package);
    assert!(names.contains(&format!(
        "{VIDEOS_ENTRY}/{}/scene-1.png",
        source.seeded.video
    )));
    assert!(
        names
            .iter()
            .all(|name| !name.contains("miniatures") && !name.ends_with(&small)),
        "{names:?}"
    );
}

#[test]
fn a_global_products_loose_audiences_stay_out_of_a_package() {
    use bardo_domain::{
        AdRepository as _, ContentLanguage, Country, LooseAudience, LooseAudienceDraft, Product,
        ProductBrief, ProductDraft, ProductRepository,
    };
    let source = source();
    let product = Product::new(
        source.owner,
        ProductBrief::validate(ProductDraft {
            name: "Lumen lamp".into(),
            description: "A desk lamp.".into(),
            ..ProductDraft::default()
        })
        .unwrap(),
    );
    ProductRepository::save(&*source.db, &product).unwrap();
    sql(
        &source.db,
        "UPDATE video_project SET product_id = ?1 WHERE id = ?2",
        &[&product.id.to_string(), &source.seeded.video.to_string()],
    );
    // An audience a loose ad of the product speaks to: none of this
    // project's.
    let audience = LooseAudience::new(
        source.owner,
        product.id,
        &LooseAudienceDraft {
            name: "Students".into(),
            who: "Students who write by hand".into(),
            language: ContentLanguage::Portuguese,
            country: Country::Brazil,
            narrator: None,
        },
        time(3),
    )
    .unwrap();
    source.db.save_audience(&audience).unwrap();

    let (package, _) = source.export();
    let records = records_of(&package, &source.folder("records.db"));
    assert_eq!(one(&records, "SELECT COUNT(*) FROM product"), 1);
    assert_eq!(one(&records, "SELECT COUNT(*) FROM loose_audience"), 0);
}

/// An ad angle row for `product`, written for `channel` or for `audience`.
fn angle(
    db: &Database,
    owner: ProfileId,
    product: &str,
    channel: Option<String>,
    audience: Option<&str>,
    title: &str,
) -> String {
    let id = Uuid::new_v4().to_string();
    sql(
        db,
        "INSERT INTO ad_angle (id, profile_id, product_id, channel_id, title, angle, framework,
                               segment, hook, status, suggested_at, position, audience_id)
         VALUES (?1, ?2, ?3, ?4, ?5, 'angle', 'pas', 'everyone', 'hook', 'approved', 0, 0, ?6)",
        &[
            &id,
            &owner.to_string(),
            &product,
            &channel,
            &title,
            &audience,
        ],
    );
    sql(
        db,
        "INSERT INTO ad_angle_claim (angle_id, position, claim_id) VALUES (?1, 0, 'claim-1')",
        &[&id],
    );
    id
}

fn audience(
    db: &Database,
    owner: ProfileId,
    product: &str,
    name: &str,
    narrator: Option<&str>,
) -> String {
    let id = Uuid::new_v4().to_string();
    sql(
        db,
        "INSERT INTO loose_audience (id, profile_id, product_id, name, who, language, country,
                                     narrator_id, created_at)
         VALUES (?1, ?2, ?3, ?4, 'Students', 'pt', 'BR', ?5, 0)",
        &[&id, &owner.to_string(), &product, &name, &narrator],
    );
    id
}

/// The seeded video as a loose ad moved into the project: a global
/// product, a brief naming an audience's angle; beside it that audience's
/// other angle and another audience with its own.
fn moved_loose_ad(source: &Source) -> (String, String) {
    let owner = source.owner;
    let product = {
        use bardo_domain::{Product, ProductBrief, ProductDraft, ProductRepository};
        let product = Product::new(
            owner,
            ProductBrief::validate(ProductDraft {
                name: "Lumen lamp".into(),
                description: "A desk lamp.".into(),
                ..ProductDraft::default()
            })
            .unwrap(),
        );
        ProductRepository::save(&*source.db, &product).unwrap();
        product.id.to_string()
    };
    let narrator = persona(&source.db, owner, "Bia", None);
    let students = audience(&source.db, owner, &product, "Students", Some(&narrator));
    let angle_id = angle(
        &source.db,
        owner,
        &product,
        None,
        Some(&students),
        "Night study",
    );
    angle(
        &source.db,
        owner,
        &product,
        None,
        Some(&students),
        "Exam week",
    );
    let others = audience(&source.db, owner, &product, "Teachers", None);
    angle(&source.db, owner, &product, None, Some(&others), "Grading");
    let video = source.seeded.video.to_string();
    sql(
        &source.db,
        "UPDATE video_project SET product_id = ?1 WHERE id = ?2",
        &[&product, &video],
    );
    sql(
        &source.db,
        "INSERT INTO ad_brief (project_id, product_id, angle_id, offer, call_to_action, link,
                               confirmed_at, changed_at)
         VALUES (?1, ?2, ?3, '', 'Buy', '', 1, 1)",
        &[&video, &product, &angle_id],
    );
    (students, angle_id)
}

#[test]
fn a_moved_loose_ad_travels_with_its_briefs_angle_and_audience_only() {
    let source = source();
    moved_loose_ad(&source);
    let (package, _) = source.export();
    let records = records_of(&package, &source.folder("records.db"));
    assert_eq!(one(&records, "SELECT COUNT(*) FROM ad_brief"), 1);
    assert_eq!(
        one(
            &records,
            "SELECT COUNT(*) FROM ad_angle WHERE title = 'Night study' AND channel_id IS NULL
             AND audience_id IS NOT NULL"
        ),
        1
    );
    assert_eq!(one(&records, "SELECT COUNT(*) FROM ad_angle"), 1);
    assert_eq!(one(&records, "SELECT COUNT(*) FROM ad_angle_claim"), 1);
    assert_eq!(
        one(
            &records,
            "SELECT COUNT(*) FROM loose_audience WHERE name = 'Students'"
        ),
        1
    );
    assert_eq!(one(&records, "SELECT COUNT(*) FROM loose_audience"), 1);
    // The audience's narrator comes with it.
    assert_eq!(
        one(&records, "SELECT COUNT(*) FROM persona WHERE name = 'Bia'"),
        1
    );

    let (db, imported) = import_into_clean(&source, package);
    let imported = imported.unwrap();
    let project = imported.project.to_string();
    let brief: i64 = db
        .conn()
        .query_row(
            "SELECT COUNT(*) FROM ad_brief b
             JOIN video_project v ON v.id = b.project_id
             JOIN ad_angle a ON a.id = b.angle_id
             JOIN loose_audience l ON l.id = a.audience_id
             JOIN product p ON p.id = l.product_id
             WHERE v.folder_project_id = ?1 AND p.owner_project_id = ?1",
            [&project],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(brief, 1, "the video stays an ad with its brief");
}

#[test]
fn the_recycle_bins_records_keep_a_moved_loose_ads_brief() {
    let source = source();
    moved_loose_ad(&source);
    let folder = source.folder("bin");
    fs::create_dir_all(&folder).unwrap();
    LocalPackages::new(Arc::clone(&source.db))
        .write_records(source.seeded.project, &folder)
        .unwrap();
    let records = Connection::open(folder.join(PROJECT_RECORDS)).unwrap();
    assert_eq!(one(&records, "SELECT COUNT(*) FROM ad_brief"), 1);
    assert_eq!(one(&records, "SELECT COUNT(*) FROM loose_audience"), 1);
}

#[test]
fn an_angle_whose_target_is_missing_goes_with_what_names_it() {
    let source = source();
    let (students, _) = moved_loose_ad(&source);
    // A tampered package: the audience is gone, the angle and the brief
    // stay. Clearing the angle's audience would leave it with no target.
    let (package, _) = source.export();
    let tampered = tampered(
        &source,
        &package,
        &format!("PRAGMA foreign_keys = OFF; DELETE FROM loose_audience WHERE id = '{students}';"),
    );
    let (db, imported) = import_into_clean(&source, tampered);
    imported.unwrap();
    assert_eq!(count(&db, "SELECT COUNT(*) FROM ad_angle"), 0);
    assert_eq!(count(&db, "SELECT COUNT(*) FROM ad_brief"), 0);
}

#[test]
fn a_projects_own_product_travels_without_angles_for_a_channel_moved_away() {
    use bardo_domain::{Product, ProductBrief, ProductDraft, ProductRepository};
    let source = source();
    let mut product = Product::new(
        source.owner,
        ProductBrief::validate(ProductDraft {
            name: "Bakery mix".into(),
            description: "A bread mix.".into(),
            ..ProductDraft::default()
        })
        .unwrap(),
    );
    product.owner_project = Some(source.seeded.project);
    ProductRepository::save(&*source.db, &product).unwrap();
    // An angle written for a channel that has since moved to another
    // project: the package cannot keep its channel, so the angle stays.
    angle(
        &source.db,
        source.owner,
        &product.id.to_string(),
        Some(source.other.channel.id.to_string()),
        None,
        "Weekend loaf",
    );
    let (package, _) = source.export();
    let records = records_of(&package, &source.folder("records.db"));
    assert_eq!(one(&records, "SELECT COUNT(*) FROM product"), 1);
    assert_eq!(one(&records, "SELECT COUNT(*) FROM ad_angle"), 0);
}

fn schema(conn: &Connection) -> Vec<(String, String, Option<String>)> {
    conn.prepare(
        "SELECT type, name, sql FROM sqlite_master
         WHERE name NOT LIKE 'sqlite_%' ORDER BY type, name",
    )
    .unwrap()
    .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
    .unwrap()
    .collect::<rusqlite::Result<_>>()
    .unwrap()
}

#[test]
fn a_packages_records_hold_this_schema_as_migrations_make_it() {
    let source = source();
    let (package, _) = source.export();
    let records = records_of(&package, &source.folder("records.db"));

    let mut migrated = Connection::open_in_memory().unwrap();
    migrations::run(&mut migrated).unwrap();
    sharing::drop_mirrors(&migrated).unwrap();
    assert_eq!(schema(&records), schema(&migrated));
    assert_eq!(
        one(&records, "PRAGMA user_version"),
        i64::try_from(SCHEMA_VERSION).unwrap()
    );
}

#[test]
fn a_packages_scratch_records_are_never_flushed_statement_by_statement() {
    let dir = tempfile::tempdir().unwrap();
    let conn = scratch_connection(&dir.path().join("records.db")).unwrap();
    assert_eq!(one(&conn, "PRAGMA synchronous"), 0);
    let mode: String = conn
        .query_row("PRAGMA journal_mode", [], |row| row.get(0))
        .unwrap();
    assert_eq!(mode, "memory");
}

/// Gives the seeded video a scene whose custom record is `custom`.
fn custom_scene(source: &Source, custom: &str) {
    let plan = Uuid::new_v4().to_string();
    let generation = Uuid::new_v4().to_string();
    let video = source.seeded.video.to_string();
    let owner = source.owner.to_string();
    let template = Uuid::new_v4().to_string();
    sql(
        &source.db,
        "INSERT INTO template_version (id, profile_id, kind, number, instructions, prompt,
                                       created_at)
         VALUES (?1, ?2, 'scene_plan', 9, 'plan', '{{script}}', 0)",
        &[&template, &owner],
    );
    sql(
        &source.db,
        "INSERT INTO generation (id, profile_id, project_id, provider, model,
                                 template_version_id, instructions, prompt, output,
                                 input_tokens, output_tokens, generated_at)
         VALUES (?1, ?2, ?3, 'claude', 'm', ?4, '', '', '', 1, 1, 0)",
        &[&generation, &owner, &video, &template],
    );
    sql(
        &source.db,
        "INSERT INTO scene_plan (id, project_id, profile_id, narration_id, generation_id,
                                 updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, 0)",
        &[
            &plan,
            &video,
            &owner,
            &Uuid::new_v4().to_string(),
            &generation,
        ],
    );
    sql(
        &source.db,
        "INSERT INTO scene (plan_id, position, start_ms, end_ms, text, generated_prompt, prompt,
                            custom)
         VALUES (?1, 0, 0, 4000, 'The door locks.', '', '', ?2)",
        &[&plan, &custom],
    );
}

#[test]
fn a_custom_scene_travels_with_its_entries_and_without_a_writing_under_way() {
    let source = source();
    let video = source.seeded.video.to_string();
    // The video's own id stands for any id the record holds.
    custom_scene(
        &source,
        &format!(
            r#"{{"format":1,"subject":"A door","first":true,"writing":{{"paid":1}},"seen":"{video}"}}"#
        ),
    );
    let (package, _) = source.export();
    let (db, imported) = import_into_clean(&source, package);
    imported.unwrap();
    let new: String = db
        .conn()
        .query_row("SELECT id FROM video_project", [], |row| row.get(0))
        .unwrap();
    let kept: String = db
        .conn()
        .query_row("SELECT custom FROM scene", [], |row| row.get(0))
        .unwrap();
    assert_ne!(new, video);
    assert_eq!(
        kept,
        format!(r#"{{"format":1,"subject":"A door","seen":"{new}"}}"#)
    );
}

/// Gives the one scene of `source` a written 3D scene whose script was
/// drawn here (#736), with a writing of it under way.
fn written_scene(source: &Source) {
    let version = |page: &str| {
        serde_json::json!({"contract": 1, "page": page, "slots": {"slots": []}, "shape": "16:9",
            "faces": "", "language": "en-US", "corrections": 0})
    };
    custom_scene(source, "{}");
    let record = serde_json::json!({
        "format": 1,
        "make": "written",
        "former": "drawn",
        "written": {
            "record": {"format": 1, "subject": "A door", "former": "three_d",
                "in_use": version("import bpy"),
                "writing": {"paid": 1}, "first": true},
            "replaced": version("import bpy  # one"),
        },
    });
    sql(
        &source.db,
        "UPDATE scene SET three_d = ?1, custom = NULL",
        &[&record.to_string()],
    );
}

#[test]
fn a_script_that_came_in_a_package_is_marked_and_its_writing_stays() {
    let source = source();
    written_scene(&source);
    let (package, _) = source.export();
    // What it says of itself is not believed.
    let lying = tampered(
        &source,
        &package,
        "UPDATE scene SET three_d = json_set(three_d, '$.written.record.in_use.from_outside', \
         json('false'), '$.written.record.writing', json('{\"paid\":2}'));",
    );
    for package in [package, lying] {
        let (db, imported) = import_into_clean(&source, package);
        imported.unwrap();
        let kept: String = db
            .conn()
            .query_row("SELECT three_d FROM scene", [], |row| row.get(0))
            .unwrap();
        let scene = bardo_domain::StoredThreeDScene::read(kept.clone());
        let scene = scene.scene().unwrap_or_else(|| panic!("{kept}"));
        assert!(scene.script().unwrap().from_outside);
        assert!(scene.waits_for_the_users_draw());
        let written = scene.written().unwrap();
        assert!(written.replaced().unwrap().from_outside);
        assert!(written.record().writing().is_none(), "{kept}");
    }
    // Nor is one that a backup brings back, even one only a later Bardo
    // can read.
    let kept = |db: &Database| -> String {
        (db.conn())
            .query_row("SELECT three_d FROM scene", [], |row| row.get(0))
            .unwrap()
    };
    sql(
        &source.db,
        "UPDATE scene SET three_d = json_remove(three_d, '$.written.record.writing')",
        &[],
    );
    crate::backup::clean(&source.db.conn(), Some(time(50))).unwrap();
    let scene = bardo_domain::StoredThreeDScene::read(kept(&source.db));
    assert!(scene.scene().unwrap().waits_for_the_users_draw());
    sql(
        &source.db,
        "UPDATE scene SET three_d = json_set(three_d, '$.format', 99,
         '$.written.record.in_use.from_outside', json('false'),
         '$.written.record.writing', json('{\"paid\":2}'))",
        &[],
    );
    crate::backup::clean(&source.db.conn(), Some(time(50))).unwrap();
    let later = kept(&source.db);
    assert!(!later.contains("\"from_outside\":false"), "{later}");
    assert!(!later.contains("\"writing\""), "{later}");
    assert!(later.contains("\"format\":99"));
}
