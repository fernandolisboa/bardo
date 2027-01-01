//! `seed-library`: a library of years, for how Bardo holds up with one:
//! beside the showcase's, ten channels with 300 videos among them, 5,000
//! pictures in their scenes and in World, and 2,000 lines of cost. Every
//! picture is a real file.

use super::*;

const CHANNELS: usize = 10;
const VIDEOS: usize = 300;
/// A video's scenes: with one picture each, 4,800 pictures.
const SCENES: usize = 16;
/// Each of World's with a picture: 200 more.
const CHARACTERS: usize = 200;
const COSTS: usize = 2_000;

const PLACES: [&str; 12] = [
    "the salt road",
    "a lighthouse nobody lit",
    "the drowned village",
    "an island sold twice",
    "the last steam ferry",
    "a city under the sand",
    "the clockmaker's street",
    "a bridge built in a night",
    "the silent mine",
    "an empty observatory",
    "the frozen canal",
    "a garden on the roof",
];
const TURNS: [&str; 5] = [
    "Who remembers",
    "What is left of",
    "The night they closed",
    "How they found",
    "Seven letters about",
];

/// Adds the library to a showcase already seeded in `bardo`.
pub fn seed_library(bardo: &mut Bardo, paths: &DataPaths) -> anyhow::Result<Value> {
    ensure!(
        bardo.channels()?.len() < CHANNELS,
        "the library is there already"
    );
    let ffmpeg = bardo_media::ffmpeg::Ffmpeg::locate()
        .map_err(|error| anyhow!("the bundled ffmpeg: {error:?}"))?
        .ffmpeg_path()
        .to_path_buf();
    let profile = bardo.profile().id;
    let db = Database::open(&paths.database)?;
    let space = (bardo.channels()?.into_iter())
        .find(|channel| channel.details.name() == "Space Archives")
        .context("seed-library comes after seed-showcase")?;
    let template = |kind| -> anyhow::Result<TemplateVersion> {
        let versions = TemplateRepository::template_versions(&db, profile, None, kind)?;
        versions.into_iter().next_back().context("no template")
    };
    let templates = Templates {
        script: template(TemplateKind::Script)?,
        image: template(TemplateKind::ImagePrompt)?,
        music: template(TemplateKind::MusicPrompt)?,
        metadata: template(TemplateKind::Metadata)?,
    };
    let now = SystemTime::now();

    // Twenty pictures, copied under every name: what counts is how many
    // files are read, not that no two are alike.
    let drawn = drawing_folder(paths)?;
    let pictures: Vec<_> = (0..20)
        .map(|n| {
            let file = drawn.join(format!("{n}.jpg"));
            let (hue, other) = (n * 18, (n * 53) % 360);
            let filter = format!(
                "gradients=s=1280x720:c0=0x{:06x}:c1=0x101418:x0={other}:y0=0:x1=1280:y1=720:d=1,hue=h={hue}",
                0x003a_5c7a + n * 0x0001_0305,
            );
            let args = ["-f", "lavfi", "-i", &filter, "-frames:v", "1", "-q:v", "8"];
            make(&ffmpeg, &args, &file).map(|()| file)
        })
        .collect::<anyhow::Result<_>>()?;
    let sound = drawn.join("narration-1.mp3");
    let silence = ["-f", "lavfi", "-i", "anullsrc=d=64", "-b:a", "8k"];
    make(&ffmpeg, &silence, &sound)?;

    let channels = (0..CHANNELS)
        .map(|n| {
            channel(
                &db,
                profile,
                space.project,
                ChannelDraft {
                    name: format!("Lost places {:02}", n + 1),
                    niche: "forgotten places".into(),
                    themes: vec!["abandoned towns".into()],
                    ..ChannelDraft::default()
                },
            )
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
    // The folders are asked of a Bardo that knows the new channels.
    let mut videos = Vec::new();
    for n in 0..VIDEOS {
        let title = format!(
            "{} {}, part {}",
            TURNS[n % TURNS.len()],
            PLACES[n % PLACES.len()],
            n / 60 + 1
        );
        let at = now - Duration::from_secs(6 * 3600) * u32::try_from(n + 4)?;
        let channel = &channels[n % CHANNELS];
        let project = start_project(&db, profile, channel, "forgotten places", &title, at)?;
        let folder = bardo.video_folder(project.id);
        std::fs::create_dir_all(&folder)?;
        scenes(&db, &templates, &project, &pictures, &sound, &folder, n, at)?;
        videos.push(project);
    }

    characters(&db, &space, &pictures, now)?;

    for n in 0..COSTS {
        let video = &videos[n % VIDEOS];
        let (provider, model, purpose) = [
            (Provider::Claude, "claude-fixture", CostPurpose::Script),
            (Provider::Gemini, "image-fixture", CostPurpose::SceneImage),
            (
                Provider::ElevenLabs,
                "voice-fixture",
                CostPurpose::Narration,
            ),
            (Provider::Kling, "clip-fixture", CostPurpose::SceneClip),
        ][n % 4];
        db.record_cost(&CostRecord {
            id: CostRecordId::new(),
            owner: profile,
            provider,
            model: model.into(),
            purpose,
            usage: Metered {
                input_tokens: 400,
                output_tokens: 900,
                ..Metered::default()
            },
            cost: Cost::Estimated(Money::from_cents(1 + n as u64 % 9)),
            channel: video.channel,
            project: Some(video.id),
            job: None,
            origin: WorkOrigin::default(),
            paid_by: KeyPayer::App,
            at: now - Duration::from_secs(60) * u32::try_from(n)?,
        })?;
    }
    std::fs::remove_dir_all(&drawn)?;
    Ok(
        json!({ "channels": CHANNELS, "videos": VIDEOS, "pictures": VIDEOS * SCENES + CHARACTERS, "costs": COSTS }),
    )
}

fn drawing_folder(paths: &DataPaths) -> anyhow::Result<std::path::PathBuf> {
    let folder = paths.projects.with_file_name("library-seed");
    std::fs::create_dir_all(&folder)?;
    Ok(folder)
}

/// A script of one sentence a scene, its narration and its pictures, all in
/// use.
#[allow(clippy::too_many_arguments)]
fn scenes(
    db: &Database,
    templates: &Templates,
    project: &VideoProject,
    pictures: &[std::path::PathBuf],
    sound: &Path,
    folder: &Path,
    nth: usize,
    at: SystemTime,
) -> anyhow::Result<()> {
    let profile = templates.script.owner;
    let text = (0..SCENES)
        .map(|n| format!("The road turns {} times before the sea.", n + 2))
        .collect::<Vec<_>>()
        .join(" ");
    script(db, templates, project, &text, at)?;
    let step = 4_000 * SCENES as u64 / text.chars().count() as u64;
    let alignment = Alignment {
        chars: (text.chars().enumerate())
            .map(|(n, c)| CharTiming {
                text: c.to_string(),
                start: Duration::from_millis(n as u64 * step),
                end: Duration::from_millis((n as u64 + 1) * step),
            })
            .collect(),
    };
    std::fs::copy(sound, folder.join("narration-1.mp3"))?;
    let narration = Narration {
        id: NarrationId::new(),
        project: project.id,
        owner: profile,
        text: ScriptText::new(&text).valid()?,
        source: NarrationSource::Imported {
            file_name: "narration.mp3".into(),
            aligner: Provider::ElevenLabs,
            model: "aligner-fixture".into(),
        },
        audio_file: "narration-1.mp3".into(),
        duration: Duration::from_millis(4_000 * SCENES as u64),
        words: WordTimings::from_alignment(&text, &alignment),
        generated_at: at,
        job: None,
    };
    db.save_narration(&narration)?;
    let template = &templates.image;
    let generation = |provider: Provider, model: &str| Generation {
        id: GenerationId::new(),
        owner: profile,
        project: project.id,
        provider,
        model: model.into(),
        template: TemplateUsed {
            id: template.id,
            number: template.number,
        },
        instructions: String::new(),
        prompt: "recorded fixture".into(),
        output: String::new(),
        usage: TokenUsage::default(),
        generated_at: at,
        job: None,
    };
    let drafts = (0..SCENES)
        .map(|n| SceneDraft {
            first_sentence: n,
            prompt: format!("An old road by the sea, {n} gulls over it"),
            ..SceneDraft::default()
        })
        .collect();
    let first = generation(Provider::Claude, "claude-fixture");
    let mut plan = ScenePlan::from_drafts(first, &narration, Vec::new(), drafts, at)?;
    for index in 0..plan.scenes().len() {
        let file = format!("scene-{}.jpg", index + 1);
        std::fs::copy(
            &pictures[(nth + index) % pictures.len()],
            folder.join(&file),
        )?;
        let scene = plan.scene_mut(index, at)?;
        scene.add_image(SceneImage {
            file,
            generation: generation(Provider::Gemini, "image-fixture"),
        });
        let _ = scene.accept_image();
    }
    db.save_scene_plan(&plan)?;
    Ok(())
}

fn characters(
    db: &Database,
    space: &Channel,
    pictures: &[std::path::PathBuf],
    now: SystemTime,
) -> anyhow::Result<()> {
    let project = ProjectRepository::project(db, space.project)?.context("the project")?;
    let world = project
        .folder
        .context("the project's folder")?
        .join("World");
    std::fs::create_dir_all(&world)?;
    for n in 0..CHARACTERS {
        let details = WorldItemDetails::validate(WorldItemDraft {
            name: format!("Keeper {:03}", n + 1),
            appearance: "A lighthouse keeper in an oilskin coat".into(),
            always: String::new(),
            never: String::new(),
        })
        .map_err(|error| anyhow!("a character: {error:?}"))?;
        let kind = WorldKind::Character;
        let one = WorldItem::new(space.owner, Some(space.project), kind, details, now);
        WorldRepository::save_character(db, &one)?;
        let id = ReferencePictureId::new();
        let file = format!("character-{id}.jpg");
        std::fs::copy(&pictures[n % pictures.len()], world.join(&file))?;
        WorldRepository::save_picture(
            db,
            &ReferencePicture {
                id,
                item: one.id,
                look: Look::of(
                    VideoLook::from_notes(),
                    Some(space.id),
                    space.details.aesthetic_notes(),
                ),
                file,
                provenance: PictureProvenance {
                    provider: Some(Provider::Gemini),
                    model: "image-fixture".into(),
                    prompt: one.details.appearance().to_owned(),
                    generated_at: now,
                    job: None,
                    origin: PictureOrigin::Video,
                    confirmed_at: None,
                },
                kept: true,
            },
        )?;
    }
    Ok(())
}
