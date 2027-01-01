//! `seed-capture`: what the capture journeys start from (#539), on top of
//! the keys `save-keys` saved. The recordings themselves, and the recorded
//! answers that go with them, are in `e2e/qa/recordings` and
//! `e2e/qa/cassettes`; the scripts here are the recordings' own.
//!
//! - "Night Sky": a channel whose narrator has a drawn look, with a video
//!   to record ("The light nobody sees") and one whose scenes wait for
//!   their clips.
//! - "Paper Moons": the same narrator, in a channel whose takes go to
//!   Seedance on BytePlus, which takes them as Mesh or Depth. Three videos
//!   to record: one for each recording.
//! - "My Own Face": the same take model, with a narrator who has no look
//!   yet.
//! - "Day Sky": a second project, empty, to switch to.
//! - The Higgsfield plan, signed in with a made-up session.
//!
//! `capture-scenes`, `expire-staged` and `recording-away` change that data
//! between two starts of Bardo, where a journey cannot reach;
//! `large-picture` and `long-recording` make files too large to keep here.

use std::path::Path;
use std::time::{Duration, SystemTime};

use anyhow::{Context as _, anyhow, bail};
use bardo_app::Bardo;
use bardo_domain::*;
use bardo_storage::{DataPaths, Database};
use serde_json::{Value, json};

use crate::seed::{self, Templates, Valid as _, make};

const UPRIGHT: &str = include_str!("../../../e2e/qa/recordings/upright.txt");
const PROBLEMS: &str = include_str!("../../../e2e/qa/recordings/problems.txt");
const SHORT: &str = include_str!("../../../e2e/qa/recordings/short.txt");

/// What the scenes of the video that waits for its clips say.
const CLIPS: &str = "The keeper lights the lamp. She counts the ships. Then she goes home.";
/// The model each of those scenes is animated with.
const CLIP_MODELS: [(Provider, &str); 3] = [
    (Provider::BytePlus, "seedance-2-6-flash/1080p"),
    (Provider::HiggsfieldPlan, "seedance_2_6_flash/720p"),
    (Provider::HiggsfieldPlan, "kling_4_0_flash/720p"),
];

/// Saves the capture journeys' data in `bardo`, whose data is at `paths`.
pub fn seed_capture(bardo: &Bardo, paths: &DataPaths) -> anyhow::Result<Value> {
    if !bardo.channels()?.is_empty() {
        bail!("seed-capture needs a Bardo with no channels yet");
    }
    let ffmpeg = ffmpeg()?;
    let profile = bardo.profile().id;
    let db = Database::open(&paths.database)?;
    let now = SystemTime::now();
    let templates = Templates::first(&db, profile, now)?;

    sign_in_to_the_plan(profile)?;
    let archivist = narrator(&db, profile, "Archivist")?;
    drawn_look(&db, archivist, &ffmpeg, now)?;
    let presenter = narrator(&db, profile, "Presenter")?;

    let home = seed::project(&db, profile, "Night Sky", ProjectColor::Teal, now)?;
    ProjectRepository::mark_opened(&db, home, now)?;
    seed::project(&db, profile, "Day Sky", ProjectColor::Teal, now)?;
    let channel = |name: &str, persona, take_model| {
        seed::channel(
            &db,
            profile,
            home,
            ChannelDraft {
                name: name.into(),
                niche: "the night sky".into(),
                themes: vec!["light above the clouds".into()],
                language: ContentLanguage::English,
                country: Country::UnitedStates,
                default_persona: Some(persona),
                take_model,
                ..ChannelDraft::default()
            },
        )
    };
    let seedance = ClipModelRef::new(Provider::BytePlus, "dreamina-seedance-2-5-260628").valid()?;
    let sky = channel("Night Sky", archivist, None)?;
    let moons = channel("Paper Moons", archivist, Some(seedance.clone()))?;
    let face = channel("My Own Face", presenter, Some(seedance))?;

    let video = |channel: &Channel, title: &str, text: &str| -> anyhow::Result<VideoProject> {
        let video = seed::start_project(&db, profile, channel, "the night sky", title, now)?;
        seed::script(&db, &templates, &video, text.trim_end(), now)?;
        Ok(video)
    };
    let clips = video(&sky, "Who keeps the light", CLIPS)?;
    video(&moons, "One quiet light", SHORT)?;
    video(&face, "A light of my own", SHORT)?;
    // Mesh and Depth need a model that takes them.
    video(&moons, "The room that never sleeps", PROBLEMS)?;
    video(&moons, "The light over the clouds", UPRIGHT)?;
    video(&sky, "The light nobody sees", UPRIGHT)?;

    let narration = spoken(&db, paths, &ffmpeg, &clips, now)?;
    scenes(
        &db,
        paths,
        &ffmpeg,
        &templates.image,
        &clips,
        &narration,
        now,
    )?;
    for (scene, (provider, model)) in CLIP_MODELS.into_iter().enumerate() {
        let model = ClipModelRef::new(provider, model).valid()?;
        bardo
            .set_scene_clip_model(clips.id, scene, Some(model))
            .map_err(|error| anyhow!("the model of scene {}: {error:?}", scene + 1))?;
    }
    // The videos get their folders, as when Bardo opens on data from before
    // project folders.
    if let Some(moving) = bardo.prepare_folders() {
        let moved = crate::wait_for(bardo, moving)?;
        if moved["state"] != "done" {
            bail!("the media did not move into the project folders: {moved}");
        }
    }
    Ok(json!({ "channels": ["Night Sky", "Paper Moons", "My Own Face"] }))
}

/// Gives the video called `title`, whose narration was captured, scenes
/// with their pictures: a take performed over one needs them.
pub fn capture_scenes(bardo: &Bardo, paths: &DataPaths, title: &str) -> anyhow::Result<Value> {
    let db = Database::open(&paths.database)?;
    let now = SystemTime::now();
    let video = video_called(bardo, &db, title)?;
    let narration =
        NarrationRepository::narration(&db, video.id)?.context("the video's narration")?;
    let template = bardo
        .current_template(TemplateKind::ImagePrompt)
        .map_err(|error| anyhow!("the image template: {error:?}"))?;
    let folder = bardo.video_folder(video.id);
    let plan = drawn_plan(
        &ffmpeg()?,
        &folder,
        &template,
        &video,
        &narration,
        Vec::new(),
        now,
    )?;
    db.save_scene_plan(&plan)?;
    Ok(json!({ "scenes": plan.scenes().len() }))
}

fn video_called(bardo: &Bardo, db: &Database, title: &str) -> anyhow::Result<VideoProject> {
    for channel in bardo.channels()? {
        let mut videos = ThemeRepository::projects(db, channel.id)?.into_iter();
        if let Some(video) = videos.find(|video| video.title == title) {
            return Ok(video);
        }
    }
    bail!("no video is called {title}")
}

/// Gives the recording of the video called `title` another name in the
/// video's folder, as a user may in Explorer, or with `back` its own again.
pub fn recording_away(
    bardo: &Bardo,
    paths: &DataPaths,
    title: &str,
    back: bool,
) -> anyhow::Result<Value> {
    let db = Database::open(&paths.database)?;
    let video = video_called(bardo, &db, title)?;
    let capture = CaptureRepository::capture(&db, video.id)?.context("the video's capture")?;
    let here = bardo.video_folder(video.id).join(&capture.video_file);
    let away = here.with_file_name("my recording, renamed.mp4");
    let (from, to) = if back { (away, here) } else { (here, away) };
    std::fs::rename(&from, &to)
        .with_context(|| format!("renaming {} to {}", from.display(), to.display()))?;
    Ok(json!({ "now": to.file_name().map(|name| name.to_string_lossy()) }))
}

/// Plays the recording `from` over and over into `out`, for almost five
/// minutes: one whose light copy takes a while to make.
pub fn long_recording(from: &Path, out: &Path) -> anyhow::Result<Value> {
    // Under the five minutes one call of the voice changer takes: a longer
    // one is sent in parts.
    const SECONDS: u32 = 290;
    if let Some(folder) = out.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let from = from.to_str().context("the recording's path")?;
    let seconds = SECONDS.to_string();
    make(
        &ffmpeg()?,
        &[
            "-stream_loop",
            "-1",
            "-i",
            from,
            // The sound from a second reading: looped together, each turn
            // waits for the sound's end, and the pictures fall under 24 a
            // second, which no capture may have.
            "-stream_loop",
            "-1",
            "-i",
            from,
            "-map",
            "0:v",
            "-map",
            "1:a",
            "-t",
            &seconds,
            "-c",
            "copy",
        ],
        out,
    )?;
    Ok(json!({ "seconds": SECONDS }))
}

/// Writes a PNG over the 50 MB a take's set may have at `out`: a small
/// picture, and nothing after it.
pub fn large_picture(out: &Path) -> anyhow::Result<Value> {
    if let Some(folder) = out.parent() {
        std::fs::create_dir_all(folder)?;
    }
    image::RgbImage::new(64, 64).save_with_format(out, image::ImageFormat::Png)?;
    let bytes = 51_000_000;
    std::fs::OpenOptions::new()
        .write(true)
        .open(out)?
        .set_len(bytes)?;
    Ok(json!({ "bytes": bytes }))
}

/// Ends the seven days of every file staged for a take, as if they had
/// passed.
pub fn expire_staged(paths: &DataPaths) -> anyhow::Result<Value> {
    let files = rusqlite::Connection::open(&paths.database)?
        .execute("UPDATE take_staging SET expires_at = staged_at", [])?;
    if files == 0 {
        bail!("no file is staged");
    }
    Ok(json!({ "files": files }))
}

fn ffmpeg() -> anyhow::Result<std::path::PathBuf> {
    Ok(bardo_media::ffmpeg::Ffmpeg::locate()
        .map_err(|error| anyhow!("the bundled ffmpeg: {error:?}"))?
        .ffmpeg_path()
        .to_path_buf())
}

/// A session of the Higgsfield plan that does not run out during a run.
fn sign_in_to_the_plan(profile: ProfileId) -> anyhow::Result<()> {
    let grant = TokenGrant {
        access_token: SecretText::new("e2e-plan-access"),
        refresh_token: Some(SecretText::new("e2e-plan-refresh")),
        expires_in: Duration::from_secs(7 * 24 * 3600),
        scopes: Vec::new(),
    };
    let tokens = TokenSet::granted(&grant, SystemTime::now());
    let session = PlanSession::new("e2e-plan-client", tokens).context("the plan's session")?;
    bardo_storage::platform_connection_secrets()?
        .set_plan_session(profile, Provider::HiggsfieldPlan, &session)
        .valid()
}

fn narrator(db: &Database, profile: ProfileId, name: &str) -> anyhow::Result<PersonaId> {
    let details = PersonaDetails::validate(PersonaDraft {
        name: name.into(),
        voice: Some(VoiceRef::new(
            Provider::ElevenLabs,
            &format!("e2eVoice{name}01"),
            &format!("{name} (made up)"),
        )?),
        tone: "Calm and curious.".into(),
        script_style: "Short sentences.".into(),
        presets: GenerationPresets::default(),
        realistic_voice: true,
    })
    .map_err(|errors| anyhow!("the narrator: {errors:?}"))?;
    let persona = Persona::new(profile, details);
    PersonaRepository::save(db, &persona)?;
    Ok(persona.id)
}

/// A drawing of boxes: hair, face, shoulders.
fn figure(ffmpeg: &Path, out: &Path) -> anyhow::Result<()> {
    make(
        ffmpeg,
        &[
            "-f",
            "lavfi",
            "-i",
            "color=c=0xe8e0d0:s=600x900,\
             drawbox=x=190:y=160:w=220:h=90:color=0x5a3b28@1:t=fill,\
             drawbox=x=200:y=230:w=200:h=240:color=0xe0ac8a@1:t=fill,\
             drawbox=x=120:y=500:w=360:h=400:color=0x24506a@1:t=fill",
            "-frames:v",
            "1",
        ],
        out,
    )
}

fn drawn_look(
    db: &Database,
    persona: PersonaId,
    ffmpeg: &Path,
    now: SystemTime,
) -> anyhow::Result<()> {
    let file = std::env::temp_dir().join(format!("bardo-look-{persona}.png"));
    figure(ffmpeg, &file)?;
    let image = LookImage::check(std::fs::read(&file)?).valid()?;
    let _ = std::fs::remove_file(&file);
    let drawing = LookDrawing {
        description: "A lighthouse keeper cut out of colored paper".into(),
        prompt: "A lighthouse keeper cut out of colored paper, plain background".into(),
        template: None,
        writer_model: "claude-fixture".into(),
        image_model: "image-fixture".into(),
        job: None,
    };
    let look = PersonaLook::drawn(persona, image, drawing, false, now);
    Ok(PersonaRepository::save_look(db, &look)?)
}

/// A narration of [`CLIPS`], 5 seconds a sentence.
fn spoken(
    db: &Database,
    paths: &DataPaths,
    ffmpeg: &Path,
    video: &VideoProject,
    now: SystemTime,
) -> anyhow::Result<Narration> {
    const SENTENCE_MS: u64 = 5_000;
    let folder = paths.projects.join(video.id.to_string());
    std::fs::create_dir_all(&folder)?;
    let mut chars = Vec::new();
    for (sentence, text) in (0..).zip(CLIPS.split_inclusive(". ")) {
        let step = SENTENCE_MS / text.chars().count() as u64;
        chars.extend((0..).zip(text.chars()).map(|(at, letter)| CharTiming {
            text: letter.to_string(),
            start: Duration::from_millis(sentence * SENTENCE_MS + at * step),
            end: Duration::from_millis(sentence * SENTENCE_MS + (at + 1) * step),
        }));
    }
    let length = SENTENCE_MS * CLIPS.split_inclusive(". ").count() as u64;
    make(
        ffmpeg,
        &[
            "-f",
            "lavfi",
            "-i",
            &format!(
                "anoisesrc=d={}:c=pink:a=0.3,volume='0.2+0.8*abs(sin(t*5))':eval=frame",
                length / 1000
            ),
        ],
        &folder.join("narration-1.mp3"),
    )?;
    let narration = Narration {
        id: NarrationId::new(),
        project: video.id,
        owner: video.owner,
        text: ScriptText::new(CLIPS).valid()?,
        source: NarrationSource::Imported {
            file_name: "the keeper.mp3".into(),
            aligner: Provider::ElevenLabs,
            model: "forced-alignment".into(),
        },
        audio_file: "narration-1.mp3".into(),
        duration: Duration::from_millis(length),
        words: WordTimings::from_alignment(CLIPS, &Alignment { chars }),
        generated_at: now,
        job: None,
    };
    db.save_narration(&narration)?;
    Ok(narration)
}

/// The scenes of `video`, each showing its keeper, whose portrait is drawn.
fn scenes(
    db: &Database,
    paths: &DataPaths,
    ffmpeg: &Path,
    template: &TemplateVersion,
    video: &VideoProject,
    narration: &Narration,
    now: SystemTime,
) -> anyhow::Result<()> {
    let folder = paths.projects.join(video.id.to_string());
    let keeper = CastDraft {
        name: "the keeper".into(),
        description: "A lighthouse keeper cut out of colored paper, brown hair, blue coat".into(),
        character: None,
        kind: CastKind::Person,
    };
    let mut plan = drawn_plan(
        ffmpeg,
        &folder,
        template,
        video,
        narration,
        vec![keeper],
        now,
    )?;
    figure(ffmpeg, &folder.join("portrait-1.png"))?;
    plan.cast_mut(0, now)?.set_portrait(SceneImage {
        file: "portrait-1.png".into(),
        generation: generation(video, template, now),
    });
    Ok(db.save_scene_plan(&plan)?)
}

fn generation(video: &VideoProject, template: &TemplateVersion, now: SystemTime) -> Generation {
    Generation {
        id: GenerationId::new(),
        owner: video.owner,
        project: video.id,
        provider: Provider::Gemini,
        model: "image-fixture".into(),
        template: TemplateUsed {
            id: template.id,
            number: template.number,
        },
        instructions: String::new(),
        prompt: "recorded fixture".into(),
        output: String::new(),
        usage: TokenUsage::default(),
        generated_at: now,
        job: None,
    }
}

/// A plan of three scenes at most, each with its picture, in `folder`.
fn drawn_plan(
    ffmpeg: &Path,
    folder: &Path,
    template: &TemplateVersion,
    video: &VideoProject,
    narration: &Narration,
    cast: Vec<CastDraft>,
    now: SystemTime,
) -> anyhow::Result<ScenePlan> {
    let shown: Vec<usize> = (0..cast.len()).collect();
    // A clip is sent the portraits its picture was drawn with.
    let portraits: Vec<DrawnReference> = (1..)
        .zip(&cast)
        .map(|(n, member)| DrawnReference {
            job: ClipReferenceJob::Person,
            name: member.name.clone(),
            file: format!("portrait-{n}.png"),
        })
        .collect();
    let drafts = [
        "A lighthouse at dusk, paper cutout",
        "Ships on a dark sea, paper cutout",
        "A path home under the stars, paper cutout",
    ]
    .into_iter()
    .enumerate()
    .map(|(sentence, prompt)| SceneDraft {
        first_sentence: sentence,
        prompt: prompt.into(),
        cast: shown.clone(),
        motion: "The light turns slowly; the camera holds.".into(),
        ..SceneDraft::default()
    })
    .collect();
    let mut plan = ScenePlan::from_drafts(
        generation(video, template, now),
        narration,
        cast,
        drafts,
        now,
    )?;
    for (index, color) in ["0xd08040", "0x206080", "0x503070"].into_iter().enumerate() {
        let file = format!("scene-{}.png", index + 1);
        make(
            ffmpeg,
            &[
                "-f",
                "lavfi",
                "-i",
                &format!(
                    "gradients=s=1280x720:c0={color}:c1=0x101418:x0=0:y0=0:x1=1280:y1=720:d=1"
                ),
                "-frames:v",
                "1",
            ],
            &folder.join(&file),
        )?;
        let scene = plan.scene_mut(index, now)?;
        let image = SceneImage {
            file,
            generation: generation(video, template, now),
        };
        scene.add_drawing_with(image, None, false, portraits.clone());
        let _ = scene.accept_image();
    }
    Ok(plan)
}
