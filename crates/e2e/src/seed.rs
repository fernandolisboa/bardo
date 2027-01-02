//! `seed-showcase`: the data the look and media jobs show and work on,
//! written as the providers' answers would have left it (recorded
//! fixtures), with media made by the bundled ffmpeg. No provider is called.
//!
//! - "Space Archives" (English, United States): YouTube, TikTok, X and
//!   Instagram accounts; four published videos with their numbers; ranked
//!   theme ideas; niche research for four seeds; a project ready to render
//!   and publish ("The probe that never came back"): a 24 s narration
//!   captured from a recording of the user and voiced by the persona's
//!   realistic voice, with word timings and analyzed takes, five scenes with
//!   stills, imported music, a sound effect and portrait footage on the
//!   cut, a music prompt and every network's title and text. X renders
//!   landscape at 720p. The project has a dossier of facts and myths,
//!   some entries waiting for review.
//! - "Vozes do Mar" (Portuguese, Brazil): one project with a script.
//! - A persona, this month's spend against two budgets, and a finished and
//!   a failed job.
//! - A product to advertise, with a photo, a screen and a logo, the
//!   sheet its facts make, two ad angles for the first channel and the ad
//!   project one of them started, waiting at its Brief stage; and an
//!   archived product.
//! - Three source videos on Highlights (#705): one credited from its link,
//!   one with nobody credited yet, and one whose file is gone. The first
//!   is read, with highlights suggested, kept and discarded, and one
//!   marked by hand that is a video already (#709).
//! - A saved question to Ask Bardo in each language, with steps that show
//!   a place, for the Ask panel (#423).

use std::path::Path;
use std::process::Command;
use std::time::{Duration, SystemTime};

use anyhow::{Context as _, anyhow, bail, ensure};
use bardo_app::{Bardo, BudgetConsent};
use bardo_domain::*;
use bardo_storage::{DataPaths, Database};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

mod library;
pub mod stage;

pub use library::seed_library;

/// Fixture values are valid by construction; a refusal still names itself.
pub(crate) trait Valid<T> {
    fn valid(self) -> anyhow::Result<T>;
}

impl<T, E: std::fmt::Debug> Valid<T> for Result<T, E> {
    fn valid(self) -> anyhow::Result<T> {
        self.map_err(|error| anyhow!("{error:?}"))
    }
}

const DAY: Duration = Duration::from_secs(24 * 3600);

/// The project the media job renders and exports.
pub const PROJECT_TITLE: &str = "The probe that never came back";
/// Its three YouTube titles: what is at stake, a question and the plain
/// fact. The longest is close to the limit of 100.
pub const OFFERED_TITLES: [&str; 3] = [
    PROJECT_TITLE,
    "Who answered when a probe silent since 1977 called home, and why did it take the antennas decades?",
    "A probe launched in 1977 was heard again",
];

/// The narration's words, read over [`NARRATION_MS`].
const NARRATION: &str = "In 1977 a small probe left Earth on a mission nobody expected to last. \
    It crossed the orbit of Mars within a year. Then the signal grew faint. \
    Engineers listened every night for a voice from the dark. \
    Decades later, one quiet morning, the antennas heard it again.";
const NARRATION_MS: u64 = 24_000;
/// The recording the narration was captured from, as the user named it.
const CAPTURE_NAME: &str = "IMG_4412.MOV";
/// The persona's made-up voice.
const VOICE_ID: &str = "e2eVoiceArchivist01";
const VOICE_NAME: &str = "Archivist (made up)";

/// Saves the showcase's data in `bardo`, whose data is at `paths`.
pub fn seed_showcase(bardo: &mut Bardo, paths: &DataPaths) -> anyhow::Result<Value> {
    if !bardo.channels()?.is_empty() {
        bail!("seed-showcase needs a Bardo with no channels yet");
    }
    let ffmpeg = bardo_media::ffmpeg::Ffmpeg::locate()
        .map_err(|error| anyhow!("the bundled ffmpeg: {error:?}"))?
        .ffmpeg_path()
        .to_path_buf();
    let profile = bardo.profile().id;
    let db = Database::open(&paths.database)?;
    let projects_dir = paths.projects.clone();
    let now = SystemTime::now();

    let templates = Templates::first(&db, profile, now)?;
    let persona = persona(&db, profile)?;
    // Both channels in one project, the open one; two more in the
    // switcher, one of them a favorite.
    let archives = project(&db, profile, "Archives", ProjectColor::Teal, now)?;
    let kitchen = project(&db, profile, "Kitchen Lab", ProjectColor::Amber, now)?;
    project(&db, profile, "Product Ads", ProjectColor::Violet, now)?;
    ProjectRepository::mark_opened(&db, kitchen, now - Duration::from_secs(3600))?;
    ProjectRepository::mark_opened(&db, archives, now)?;
    ProjectRepository::set_favorites(&db, profile, &[kitchen])?;
    let space = channel(
        &db,
        profile,
        archives,
        ChannelDraft {
            name: "Space Archives".into(),
            niche: "space history".into(),
            themes: vec!["lost missions".into()],
            aesthetic_notes: "archival photos, cold blues".into(),
            language: ContentLanguage::English,
            country: Country::UnitedStates,
            default_persona: Some(persona),
            ..ChannelDraft::default()
        },
    )?;
    let sea = channel(
        &db,
        profile,
        archives,
        ChannelDraft {
            name: "Vozes do Mar".into(),
            niche: "naufrágios".into(),
            themes: vec!["navios perdidos".into()],
            language: ContentLanguage::Portuguese,
            country: Country::Brazil,
            // Settings › Dossier lists it as a channel with a depth of its
            // own.
            research_depth: Some(ResearchDepth::Exhaustive),
            ..ChannelDraft::default()
        },
    )?;
    // X renders landscape at 720p: the media job checks both shapes.
    for (network, handle, aspect, resolution) in [
        (Network::YouTube, "@spacearchives", None, None),
        (Network::TikTok, "@spacearchives", None, None),
        (Network::InstagramReels, "spacearchives", None, None),
        (
            Network::X,
            "@space_archives",
            Some(AspectRatio::Landscape),
            Some(Resolution::Hd720),
        ),
    ] {
        let details = NetworkAccountDetails::validate(
            network,
            NetworkAccountDraft {
                handle: handle.into(),
                aspect,
                resolution,
                ..NetworkAccountDraft::default()
            },
        )
        .map_err(|errors| anyhow!("the {network:?} account: {errors:?}"))?;
        NetworkAccountRepository::save(
            &db,
            &NetworkAccount::new(profile, space.id, network, details),
        )?;
    }

    let niche = Niche::new("space history").valid()?;
    past_posts(&db, profile, &space, now)?;
    ranked_ideas(&db, profile, &space, &niche, now)?;
    research(&db, profile, &space, now)?;
    let ship = start_project(
        &db,
        profile,
        &sea,
        "naufrágios",
        "O navio que sumiu duas vezes",
        now,
    )?;
    script(
        &db,
        &templates,
        &ship,
        "Em 1872 um veleiro foi encontrado à deriva, intacto e sem ninguém a bordo. \
         Dez anos depois, um navio com o mesmo nome desapareceu de novo.",
        now,
    )?;
    let probe = render_ready(&db, &templates, &space, &projects_dir, &ffmpeg, now)?;
    dossier(&db, profile, &probe, now)?;
    products(&db, profile, &space, &ffmpeg, now)?;
    spend(&db, profile, &space, &sea, &probe, &ship, now)?;
    jobs(&db, profile, now)?;
    // The projects get their folders and the media moves into them, as
    // when Bardo opens on data from before project folders.
    if let Some(moving) = bardo.prepare_folders() {
        let moved = crate::wait_for(bardo, moving)?;
        if moved["state"] != "done" {
            bail!("the media did not move into the project folders: {moved}");
        }
    }
    world(&db, profile, &space, &probe, &ffmpeg, now)?;
    composed_scene(bardo, &probe)?;
    post_texts_review(bardo, &db, &probe, now)?;
    declared_imports(bardo, &probe, &ffmpeg)?;
    media_pool(&db, &probe, &ffmpeg, now)?;
    custom_bank(&db, profile, now)?;
    styles(&db, profile, &space, &ffmpeg, now)?;
    source_videos(bardo, &db, &probe, &projects_dir, &ffmpeg)?;
    help_questions(&db, profile, now)?;
    // A loose video under No project, from the channel's settings (#341).
    bardo
        .start_loose_video(bardo_app::LooseVideoDraft {
            title: "Why the Moon drifts away".into(),
            angle: "a few centimetres a year, measured with mirrors".into(),
            copy_from: Some(space.id),
        })
        .map_err(|error| anyhow!("the loose video: {error}"))?;

    Ok(json!({
        "profile": profile.to_string(),
        "project": probe.id.to_string(),
        "project_folder": bardo.video_folder(probe.id),
        "channels": [space.details.name(), sea.details.name()],
    }))
}

/// A conversation with Ask Bardo in each language, as a help job saves
/// its checked answer: the motivating question, answered in three steps.
fn help_questions(db: &Database, profile: ProfileId, now: SystemTime) -> anyhow::Result<()> {
    use bardo_app::{
        AnswerKind, CatalogPlace, Control, HelpAnswer, HelpPointer, HelpStep, TourAnchor,
    };
    let switcher = HelpPointer {
        place: CatalogPlace::EveryScreen,
        anchor: Some(TourAnchor::Control(Control::OpenProject)),
    };
    let products = HelpPointer {
        place: CatalogPlace::At(bardo_app::GuidePlace::Library(
            bardo_app::LibraryTab::Products,
        )),
        anchor: Some(TourAnchor::Control(Control::NewProduct)),
    };
    let answers = [
        (
            UiLanguage::EnUs,
            "Why can't I create a product?",
            "Products belong to a project, or to the Global library when none is open.",
            [
                "Open a project from the **project switcher**, or keep none open.",
                "With no project open, go to **Global library › Products**.",
                "Click **New product** and fill in its brief.",
            ],
        ),
        (
            UiLanguage::PtBr,
            "Por que não consigo criar um produto?",
            "Os produtos são de um projeto, ou da Biblioteca global quando nenhum está aberto.",
            [
                "Abra um projeto no **seletor de projetos**, ou deixe nenhum aberto.",
                "Sem projeto aberto, vá para **Biblioteca global › Produtos**.",
                "Clique em **Novo produto** e preencha o briefing.",
            ],
        ),
    ];
    for (minutes, (language, question, reply, steps)) in (1u64..).zip(answers) {
        let answer = HelpAnswer {
            kind: AnswerKind::Answer,
            reply: reply.into(),
            steps: steps
                .iter()
                .zip([Some(switcher), Some(products), None])
                .map(|(text, pointer)| HelpStep {
                    text: (*text).into(),
                    pointer,
                })
                .collect(),
            sources: vec!["products#library".into()],
            unconfirmed: false,
            unknown_names: false,
        };
        HelpRepository::save_help_question(
            db,
            &SavedHelpQuestion {
                id: HelpQuestionId::new(),
                owner: profile,
                conversation: HelpConversationId::new(),
                question: question.into(),
                asked_from: Some("products".into()),
                language,
                answer: answer.to_saved(),
                model: "claude-haiku-5-5".into(),
                version: env!("CARGO_PKG_VERSION").into(),
                costs: Vec::new(),
                billed: Some(Money::from_micros(1_400)),
                job: None,
                asked_at: now - Duration::from_secs(60 * minutes),
            },
        )?;
    }
    Ok(())
}

/// The templates the recorded generations name, as a first generation
/// saves them.
pub(crate) struct Templates {
    pub(crate) script: TemplateVersion,
    pub(crate) image: TemplateVersion,
    music: TemplateVersion,
    metadata: TemplateVersion,
}

impl Templates {
    pub(crate) fn first(
        db: &Database,
        profile: ProfileId,
        now: SystemTime,
    ) -> anyhow::Result<Templates> {
        let first = |kind| -> anyhow::Result<TemplateVersion> {
            let version = TemplateVersion::first(profile, bardo_app::default_template(kind), now);
            db.add_template_version(&version)?;
            Ok(version)
        };
        Ok(Templates {
            script: first(TemplateKind::Script)?,
            image: first(TemplateKind::ImagePrompt)?,
            music: first(TemplateKind::MusicPrompt)?,
            metadata: first(TemplateKind::Metadata)?,
        })
    }
}

fn persona(db: &Database, profile: ProfileId) -> anyhow::Result<PersonaId> {
    let details = PersonaDetails::validate(PersonaDraft {
        name: "Archivist".into(),
        voice: Some(VoiceRef::new(Provider::ElevenLabs, VOICE_ID, VOICE_NAME)?),
        tone: "Calm, curious, a little wry.".into(),
        script_style: "Short sentences, one surprising fact per scene.".into(),
        presets: GenerationPresets::default(),
        realistic_voice: true,
    })
    .map_err(|errors| anyhow!("the persona: {errors:?}"))?;
    let persona = Persona::new(profile, details);
    PersonaRepository::save(db, &persona)?;
    Ok(persona.id)
}

/// A product with its pictures, made by ffmpeg in a scratch folder: a
/// photo cut out of its background, a screen and a transparent logo; and
/// an archived idea.
fn products(
    db: &Database,
    profile: ProfileId,
    channel: &Channel,
    ffmpeg: &Path,
    now: SystemTime,
) -> anyhow::Result<()> {
    let brief = ProductBrief::validate(ProductDraft {
        name: "Orbit Desk Lamp".into(),
        kind: ProductKind::Physical,
        description: "A desk lamp shaped like a small planet, with a ring that dims it.".into(),
        audience: "Students and home-office workers who like space.".into(),
        facts: "Three light colors\nUSB-C powered\nShips in 2 days".into(),
        offer: "15% off this week".into(),
        link: "example.com/orbit-lamp".into(),
        call_to_action: "Get yours at the link".into(),
        ownership: ProductOwnership::Client,
        must_say: "Paid partnership with Orbit Studio.".into(),
        never_say: "cheap".into(),
    })
    .map_err(|errors| anyhow!("the product: {errors:?}"))?;
    let product = Product::new(profile, brief);
    ProductRepository::save(db, &product)?;

    let dir = std::env::temp_dir().join(format!("bardo-seed-{}", product.id));
    std::fs::create_dir_all(&dir)?;
    let photo = dir.join("photo.png");
    make(
        ffmpeg,
        &[
            "-f",
            "lavfi",
            "-i",
            "color=c=black@0.0:s=800x800,format=rgba,\
             drawbox=x=200:y=200:w=400:h=400:color=orange@1:t=fill:replace=1",
            "-frames:v",
            "1",
        ],
        &photo,
    )?;
    let screen = dir.join("screen.png");
    make(
        ffmpeg,
        &["-f", "lavfi", "-i", "testsrc2=s=720x1280", "-frames:v", "1"],
        &screen,
    )?;
    let logo = dir.join("logo.png");
    make(
        ffmpeg,
        &[
            "-f",
            "lavfi",
            "-i",
            "color=c=black@0.0:s=400x160,format=rgba,\
             drawbox=x=20:y=40:w=360:h=80:color=gold@1:t=fill:replace=1",
            "-frames:v",
            "1",
        ],
        &logo,
    )?;
    for (file, kind) in [
        (&photo, ProductImageKind::Photo),
        (&screen, ProductImageKind::Screen),
    ] {
        let picture = ProductPicture::image(std::fs::read(file)?)
            .map_err(|error| anyhow!("a product image: {error:?}"))?;
        ProductRepository::add_image(db, &ProductImage::new(product.id, picture, kind, now))?;
    }
    let picture = ProductPicture::logo(std::fs::read(&logo)?)
        .map_err(|error| anyhow!("the product logo: {error:?}"))?;
    let _ = std::fs::remove_dir_all(&dir);
    ProductRepository::save_logo(
        db,
        &ProductLogo {
            product: product.id,
            picture,
            confirmed_at: now,
        },
    )?;
    ad(db, profile, channel, &product, now)?;

    let idea = ProductBrief::validate(ProductDraft {
        name: "Moon Calendar".into(),
        kind: ProductKind::Idea,
        description: "A wall calendar that shows the moon's phase each night.".into(),
        ..ProductDraft::default()
    })
    .map_err(|errors| anyhow!("the idea: {errors:?}"))?;
    ProductRepository::save(
        db,
        &Product {
            archived: true,
            ..Product::new(profile, idea)
        },
    )?;
    Ok(())
}

/// The product's sheet as its facts make it, two ranked ad angles for
/// `channel`, and the ad project the first one started, at its Brief
/// stage. The project is a day old, so the channel's newest project stays
/// the one ready to render.
fn ad(
    db: &Database,
    profile: ProfileId,
    channel: &Channel,
    product: &Product,
    now: SystemTime,
) -> anyhow::Result<()> {
    let earlier = now - Duration::from_secs(24 * 3600);
    let mut sheet = ProductSheet::empty(product.id, earlier);
    sheet.take_facts(product.brief.facts(), earlier);
    ProductRepository::save_sheet(db, &sheet)?;
    let claims: Vec<ClaimId> = sheet.confirmed().map(|claim| claim.id).collect();
    let reason = |score: u8, confidence: f64| Reason {
        score: Score::new(score),
        confidence: Confidence::new(confidence),
    };
    let mut angles = Vec::new();
    for (position, (title, angle, framework, segment, hook, scores)) in [
        (
            "The lamp that makes your desk a set",
            "Late work looks better and feels calmer with a small planet glowing beside the notes.",
            AdFramework::BeforeAfter,
            "Students who film their desk",
            "Your desk at 11 pm, before and after one lamp.",
            (91, 84, 88),
        ),
        (
            "No switch, just turn the ring",
            "The ring dims the light in one move: the feature explains itself on camera.",
            AdFramework::Demonstration,
            "Home-office workers on late calls",
            "Watch this lamp dim with one turn.",
            (82, 77, 93),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let idea = AdAngleIdea::new(title, angle, framework, segment, hook, &claims)
            .map_err(|errors| anyhow!("the ad angle: {errors:?}"))?;
        let mut angle = AdAngle::suggested(
            profile,
            product.id,
            channel.id.into(),
            idea,
            earlier,
            position as u32,
            None,
        );
        let (hook, audience_fit, clarity) = scores;
        angle
            .rank(AdRanking {
                audience_fit: reason(audience_fit, 0.81),
                hook: reason(hook, 0.88),
                clarity: reason(clarity, 0.9),
                model: "jev-1".into(),
                ranked_at: earlier,
            })
            .map_err(|error| anyhow!("ranking the ad angle: {error:?}"))?;
        angles.push(angle);
    }
    AdRepository::save_angles(db, &angles)?;
    let start = angles[0]
        .approve(Niche::new("desk lamps").valid()?, earlier)
        .map_err(|error| anyhow!("approving the ad angle: {error:?}"))?;
    let brief = AdBrief::start(start.project.id, product, angles[0].id, &sheet, earlier);
    AdRepository::start_ad_project(db, &angles[0], &start, &brief)?;
    Ok(())
}

pub(crate) fn project(
    db: &Database,
    profile: ProfileId,
    name: &str,
    color: ProjectColor,
    at: SystemTime,
) -> anyhow::Result<ProjectId> {
    let details = ProjectDetails::validate(ProjectDraft {
        name: name.into(),
        color,
    })
    .map_err(|error| anyhow!("a project: {error:?}"))?;
    let project = Project::new(profile, details, at);
    ProjectRepository::save_project(db, &project)?;
    Ok(project.id)
}

pub(crate) fn channel(
    db: &Database,
    profile: ProfileId,
    project: ProjectId,
    draft: ChannelDraft,
) -> anyhow::Result<Channel> {
    let details =
        ChannelDetails::validate(draft).map_err(|errors| anyhow!("a channel: {errors:?}"))?;
    let channel = Channel::new(profile, project, details);
    ChannelRepository::save(db, &channel)?;
    Ok(channel)
}

pub(crate) fn start_project(
    db: &Database,
    profile: ProfileId,
    channel: &Channel,
    niche: &str,
    idea: &str,
    at: SystemTime,
) -> anyhow::Result<VideoProject> {
    let mut theme = Theme::suggested(
        profile,
        channel.id,
        Niche::new(niche).valid()?,
        ThemeIdea::new(idea, "").valid()?,
        at,
        0,
        None,
    );
    db.save_themes(std::slice::from_ref(&theme))?;
    let mut project = theme.approve(at)?;
    project.created_at = at;
    db.start_project(&theme, &project)?;
    Ok(project)
}

/// A dossier of facts and myths for `project`, as typed by the user and
/// as a research would have left it: two entries confirmed, two waiting,
/// one rejected.
fn dossier(
    db: &Database,
    profile: ProfileId,
    project: &VideoProject,
    at: SystemTime,
) -> anyhow::Result<()> {
    let mut dossier = Dossier::new(project.id, Marks::of(&[Mark::Fact, Mark::Myth]), at)?;
    let typed = |mark, kind, name: &str, when: &str, text: &str| {
        EntryDraft {
            mark,
            kind,
            name: name.into(),
            when: when.into(),
            text: text.into(),
            address: String::new(),
        }
        .check()
        .map_err(|errors| anyhow!("a dossier entry: {errors:?}"))
    };
    dossier.add_typed(
        typed(
            Mark::Fact,
            EntryKind::Event,
            "Contact lost",
            "August 1993",
            "The probe went silent three days before it was due to enter orbit, and was never heard from again.",
        )?,
        at,
    )?;
    dossier.add_typed(
        typed(
            Mark::Fact,
            EntryKind::Person,
            "Ada Harwick",
            "",
            "The flight director who read the last telemetry aloud to the room.",
        )?,
        at,
    )?;
    let read = |address: &str, title: &str| EntrySource {
        address: address.into(),
        title: title.into(),
        read_at: Some(at),
    };
    let suggested = |mark, kind, name: Option<&str>, text: &str, source: EntrySource| {
        let mut entry = DossierEntry::typed(
            EntryDraft {
                mark,
                kind,
                name: name.unwrap_or_default().into(),
                when: String::new(),
                text: text.into(),
                address: String::new(),
            }
            .check()
            .map_err(|errors| anyhow!("a dossier entry: {errors:?}"))?,
            at,
        );
        entry.sources = vec![source];
        anyhow::Ok(entry)
    };
    dossier.add_suggested(suggested(
        Mark::Fact,
        EntryKind::Point,
        None,
        "The craft had travelled 724 million kilometres when it fell silent.",
        read("https://example.org/archive/mission", "Mission record"),
    )?)?;
    dossier.add_suggested(suggested(
        Mark::Myth,
        EntryKind::Thing,
        Some("The last picture"),
        "Some say the probe sent one last picture that was kept secret; no record of it exists.",
        read("https://example.org/legends/last-picture", "Space legends"),
    )?)?;
    dossier.add_suggested(suggested(
        Mark::Myth,
        EntryKind::Point,
        None,
        "An alien craft is said to have caught the probe.",
        read("https://example.org/legends/caught", "Space legends"),
    )?)?;
    let last = dossier.entries().last().map(|entry| entry.id);
    if let Some(id) = last {
        dossier.set_state(id, EntryState::Rejected, at)?;
    }
    // Questions a research planned, the first one looked up.
    dossier.take_planned(
        &[
            "Why did the probe go silent three days before orbit?".to_owned(),
            "Who kept the last telemetry tapes?".to_owned(),
        ],
        &[
            (
                "1990s space probe".to_owned(),
                "A probe being prepared in a clean room".to_owned(),
            ),
            (
                "deep space antenna".to_owned(),
                "A large dish antenna pointed at the night sky".to_owned(),
            ),
            ("rocket launch at night".to_owned(), String::new()),
        ],
    );
    dossier.mark_question_done("Why did the probe go silent three days before orbit?");
    db.save_dossier(&dossier)?;
    checked_entries(db, profile, &dossier, at)?;
    // How the script reads (#790): one serious note, one minor and one
    // put aside, for the card under it.
    if let Some(script) = db.script(project.id)? {
        let note = |place, kind, weight, what: &str, why: &str, mend: &str| Finding {
            place,
            kind: Some(kind),
            weight,
            what: what.into(),
            why: why.into(),
            mend: mend.into(),
            heard: None,
            dismissed: false,
        };
        ContentReviewRepository::save_review(
            db,
            &ContentReview {
                thing: ReviewedThing::script(project.id, CheckedScript::Current),
                subject: script.text().as_str().to_owned(),
                findings: vec![
                    note(
                        Some(0),
                        FindingKind::Opening,
                        FindingWeight::Serious,
                        "It opens on the date and says what the probe did, not what was lost.",
                        "A viewer decides to stay in the first seconds, and nothing here asks a question.",
                        "Open on the silence: the night the antennas heard nothing.",
                    ),
                    Finding {
                        dismissed: true,
                        ..note(
                            Some(2),
                            FindingKind::Drags,
                            FindingWeight::Minor,
                            "The signal fades in a sentence with no picture.",
                            "It is the turn of the story, and it goes by unnoticed.",
                            "Say what the engineers saw on their screens.",
                        )
                    },
                    note(
                        None,
                        FindingKind::BrokenPromise,
                        FindingWeight::Minor,
                        "The title says the probe never came back, and the ending hears it again.",
                        "Whoever came for a loss feels misled.",
                        "Say in the last sentence what did not come back.",
                    ),
                ],
                reviewed_at: at,
                model: "claude-fixture".into(),
                job: None,
            },
        )?;
    }
    // The script checked against the confirmed entries (#438): two
    // statements no entry backs and one a fact backs, so the Script stage
    // shows the dossier check with its flags.
    if let Some(script) = db.script(project.id)? {
        let entries = dossier.check_entries();
        let sentences = script.text().sentences().len();
        db.save_dossier_check(&DossierCheck {
            project: project.id,
            of: CheckedScript::Current,
            text: script.text().as_str().to_owned(),
            entries: checked_entries_text(&entries),
            statements: vec![
                DossierStatement {
                    sentence: Some(0),
                    says: "The probe was launched to study a far planet".into(),
                    framed: StatementFrame::AsTrue,
                    backed_by: None,
                },
                DossierStatement {
                    sentence: Some(sentences.saturating_sub(1)),
                    says: "The antennas heard the probe again decades later".into(),
                    framed: StatementFrame::AsTrue,
                    backed_by: None,
                },
                DossierStatement {
                    sentence: Some(2.min(sentences.saturating_sub(1))),
                    says: "The signal grew faint".into(),
                    framed: StatementFrame::AsTrue,
                    backed_by: entries
                        .iter()
                        .find(|entry| entry.mark == Mark::Fact)
                        .map(|entry| (entry.id, entry.mark)),
                },
            ],
            checked_at: at,
            model: "claude-fixture".into(),
            job: None,
        })?;
    }
    Ok(())
}

/// What the AI check of the scene plan said (#793): a note on the first
/// scene's prompt, one that holds the second against it, and nothing on the
/// others'.
fn plan_notes(
    db: &Database,
    project: &VideoProject,
    plan: &ScenePlan,
    at: SystemTime,
) -> anyhow::Result<()> {
    let note = |scene, other, kind, weight, what: &str, why: &str, mend: &str| SceneFinding {
        scene,
        other,
        finding: Finding {
            place: other,
            kind: Some(kind),
            weight,
            what: what.into(),
            why: why.into(),
            mend: mend.into(),
            heard: None,
            dismissed: false,
        },
    };
    let found = [
        note(
            0,
            None,
            FindingKind::HardToDraw,
            FindingWeight::Minor,
            "\u{201c}1977\u{201d} at the end of the prompt may be drawn as text.",
            "Drawn letters often come out wrong.",
            "Leave the year out: the narration says it.",
        ),
        note(
            1,
            Some(0),
            FindingKind::LooksAlike,
            FindingWeight::Serious,
            "A second wide view of the whole probe, right after the first.",
            "Two like pictures in a row read as a cut that did nothing.",
            "Come closer: Mars small behind its antenna.",
        ),
    ];
    let read: Vec<ReadScene> = (0..plan.scenes().len())
        .filter_map(|index| plan.read_scene(index))
        .collect();
    let reviews = plan_reviews(
        &found,
        &read,
        &[],
        plan.id,
        &ContentReview {
            thing: ReviewedThing::scene(project.id, plan.id, 0),
            subject: String::new(),
            findings: Vec::new(),
            reviewed_at: at,
            model: "claude-fixture".into(),
            job: None,
        },
    );
    ContentReviewRepository::save_reviews(db, &reviews)?;
    Ok(())
}

/// What the AI check of the pictures said (#791): notes on the fourth
/// scene's picture and on the new one the third waits with, nothing on the
/// second's, and the rest not read yet.
fn picture_notes(
    db: &Database,
    project: &VideoProject,
    plan: &ScenePlan,
    at: SystemTime,
) -> anyhow::Result<()> {
    let note = |kind, weight, what: &str, why: &str, mend: &str| Finding {
        place: None,
        kind: Some(kind),
        weight,
        what: what.into(),
        why: why.into(),
        mend: mend.into(),
        heard: None,
        dismissed: false,
    };
    let scenes = plan.scenes();
    let read = [
        (scenes[1].image(), Vec::new()),
        (
            scenes[2].pending(),
            vec![note(
                FindingKind::BrokenText,
                FindingWeight::Minor,
                "The dial of the oscilloscope has letters that spell nothing.",
                "Up close, viewers read it and notice.",
                "Leave the dial with no letters.",
            )],
        ),
        (
            scenes[3].image(),
            vec![
                note(
                    FindingKind::WrongCount,
                    FindingWeight::Serious,
                    "The engineer at the front has six fingers on the left hand.",
                    "The hand is in the light, and the clip will move it.",
                    "Give the left hand five fingers.",
                ),
                note(
                    FindingKind::OutOfPlace,
                    FindingWeight::Minor,
                    "A flat screen stands on the desk.",
                    "The scene is of 1977.",
                    "Make it a rounded glass monitor.",
                ),
            ],
        ),
    ];
    for (image, findings) in read {
        let Some(image) = image else { continue };
        ContentReviewRepository::save_review(
            db,
            &ContentReview {
                thing: ReviewedThing::picture(project.id, image.generation.id),
                subject: image.generation.id.to_string(),
                findings,
                reviewed_at: at,
                model: "claude-fixture".into(),
                job: None,
            },
        )?;
    }
    Ok(())
}

/// What the AI check of the clips said (#792): two notes on the fourth
/// scene's new clip, and nothing on the second's.
fn clip_notes(
    db: &Database,
    project: &VideoProject,
    plan: &ScenePlan,
    at: SystemTime,
) -> anyhow::Result<()> {
    let note = |kind, weight, what: &str, why: &str, mend: &str| Finding {
        place: None,
        kind: Some(kind),
        weight,
        what: what.into(),
        why: why.into(),
        mend: mend.into(),
        dismissed: false,
        heard: None,
    };
    let read = [
        (1, Vec::new()),
        (
            3,
            vec![
                note(
                    FindingKind::ChangesOnTheWay,
                    FindingWeight::Serious,
                    "The engineer at the front has another face from about second 3 on.",
                    "The face is in the light, and viewers follow it.",
                    "Keep the same face and glasses from the first frame to the last.",
                ),
                note(
                    FindingKind::ComesAndGoes,
                    FindingWeight::Minor,
                    "The mug on the desk is gone by second 4.",
                    "Nobody takes it, so it reads as a glitch.",
                    "Keep the mug on the desk through the whole shot.",
                ),
            ],
        ),
    ];
    for (index, findings) in read {
        let Some(clip) = plan.scenes()[index].pending_clip() else {
            continue;
        };
        ContentReviewRepository::save_review(
            db,
            &ContentReview {
                thing: ReviewedThing::clip(project.id, clip.generation.id),
                subject: clip.generation.id.to_string(),
                findings,
                reviewed_at: at,
                model: "claude-fixture".into(),
                job: None,
            },
        )?;
    }
    Ok(())
}

/// The research that wrote `dossier`'s entries, with the notes it kept, and
/// what the check of the waiting ones said (#794): a number that is not the
/// notes' on the first, and nothing on the second.
fn checked_entries(
    db: &Database,
    profile: ProfileId,
    dossier: &Dossier,
    at: SystemTime,
) -> anyhow::Result<()> {
    let page = |url: &str, title: &str| serde_json::json!({"url": url, "title": title});
    let mut research = Job::new(
        profile,
        JobKind::DossierResearch,
        serde_json::json!({"project": dossier.project.to_string(), "depth": "quick"}).to_string(),
    );
    let written: Vec<&DossierEntry> = dossier
        .entries()
        .iter()
        .filter(|entry| entry.came_from_notes())
        .collect();
    let ids: Vec<String> = written.iter().map(|entry| entry.id.to_string()).collect();
    let kept = serde_json::json!({
        "passes": [{
            "focus": "overview",
            "notes": "The mission record gives the distance covered as 720 million kilometres. \
                      The story of a last picture kept secret is told on forums; no archive has it.",
            "pages": [
                page("https://example.org/archive/mission", "Mission record"),
                page("https://example.org/legends/last-picture", "Space legends"),
                page("https://example.org/legends/caught", "Space legends"),
            ],
        }],
        "ended": true,
        "taken": {
            "added": ids.len(), "known": 0, "dropped": 0, "over": 0, "entries": ids,
        },
    });
    research.start(at)?;
    research.record_progress(Progress::from_permille(1000), Some(kept.to_string()))?;
    research.complete()?;
    JobRepository::save(db, &research)?;
    let read: Vec<ReadEntry> = written
        .into_iter()
        .filter(|entry| entry.state == EntryState::Suggested)
        .map(ReadEntry::from)
        .collect();
    let answer = serde_json::json!({
        "findings": [{
            "entry": 1,
            "other": 0,
            "kind": "detail_differs",
            "weight": "serious",
            "what": "The entry says 724 million kilometres; the notes say 720 million.",
            "why": "The number is the whole point of the entry, and it would be said as fact.",
            "mend": "Give the figure of the mission record, or say \u{201c}over 700 million\u{201d}.",
        }],
        "held": [2],
    });
    let reviews = read_entry_reviews(&answer.to_string(), read.len(), read.len())?.reviews(
        &read,
        dossier.project,
        &ContentReview {
            thing: ReviewedThing {
                project: dossier.project,
                kind: ReviewKind::Dossier,
                name: String::new(),
            },
            subject: String::new(),
            findings: Vec::new(),
            reviewed_at: at,
            model: "claude-fixture".into(),
            job: None,
        },
    );
    db.save_reviews(&reviews)?;
    Ok(())
}

/// The dossier's Media tab: a picture the user may use by permission and
/// a clip from a press kit, declared by hand (#439), and a clip of the
/// user's own imported the usual way.
fn declared_imports(bardo: &Bardo, project: &VideoProject, ffmpeg: &Path) -> anyhow::Result<()> {
    let dir = std::env::temp_dir().join(format!("bardo-seed-declared-{}", project.id));
    std::fs::create_dir_all(&dir)?;
    let picture = dir.join("launch-pad.png");
    make(
        ffmpeg,
        &["-f", "lavfi", "-i", "testsrc2=s=1280x720", "-frames:v", "1"],
        &picture,
    )?;
    let clip = dir.join("press-kit-antenna.mp4");
    make(
        ffmpeg,
        &[
            "-f",
            "lavfi",
            "-i",
            "smptebars=s=640x360:d=2",
            "-pix_fmt",
            "yuv420p",
        ],
        &clip,
    )?;
    let own = dir.join("my-rooftop-sky.mp4");
    make(
        ffmpeg,
        &[
            "-f",
            "lavfi",
            "-i",
            "mandelbrot=s=640x360:r=25",
            "-t",
            "2",
            "-pix_fmt",
            "yuv420p",
        ],
        &own,
    )?;
    let import = bardo
        .declared_import(project.id)
        .map_err(|error| anyhow!("the declared imports: {error:?}"))?;
    for (file, basis, detail, credit, notice) in [
        (
            &picture,
            BasisKind::Permission,
            "Deep Sky Observatory, by email",
            "Photo: Deep Sky Observatory",
            "Used with permission.",
        ),
        (
            &clip,
            BasisKind::PressKit,
            "https://example.com/press",
            "Footage: Example Space Agency press kit",
            "",
        ),
    ] {
        import
            .run(
                file,
                &DeclarationDraft {
                    basis,
                    detail: detail.into(),
                    credit_line: credit.into(),
                    notice: notice.into(),
                    confirmed: true,
                },
            )
            .map_err(|error| anyhow!("{}: {error:?}", file.display()))?;
    }
    bardo
        .media_import(project.id)
        .and_then(|import| import.run(&own))
        .map_err(|error| anyhow!("{}: {error:?}", own.display()))?;
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

/// A custom media bank (#443) under Settings › Media banks: the guide's
/// example description, added and not tested yet, so its card shows the
/// *Not tested* mark and the switch that waits for a test.
fn custom_bank(
    db: &Database,
    owner: bardo_domain::ProfileId,
    at: SystemTime,
) -> anyhow::Result<()> {
    use bardo_domain::CustomBankRepository as _;
    let description = bardo_domain::BankDescription::read(
        include_str!("../../domain/src/bank_description/example.yaml").as_bytes(),
        bardo_domain::DescriptionSyntax::Yaml,
    )
    .map_err(|error| anyhow!("the example description: {error:?}"))?;
    db.save_custom_bank(&bardo_domain::CustomBank {
        id: bardo_domain::CustomBankId::new(),
        owner,
        description,
        tested: false,
        added_at: at,
    })?;
    Ok(())
}

/// The dossier's media pool (#440): candidates a search found in four
/// banks, with their thumbnails in this computer's cache, one rejected, and
/// the last search's tally. The media review (#441) read three, ranked by
/// fit, and warned the Pixabay picture of a logo; the NASA footage waits
/// for a review.
fn media_pool(
    db: &Database,
    project: &VideoProject,
    ffmpeg: &Path,
    at: SystemTime,
) -> anyhow::Result<()> {
    let thumbnails = bardo_storage::LocalPoolThumbnails::new(bardo_storage::pool_thumbnails_dir(
        &bardo_storage::data_home().local()?,
    ));
    let dir = std::env::temp_dir().join(format!("bardo-seed-pool-{}", project.id));
    std::fs::create_dir_all(&dir)?;
    let by_cc = LicenceCode::CcBy(CcVersion::V4_0);
    // Bank, kind, title, author, licence, length, the thumbnail's source
    // and state.
    type Seeded = (
        BankCode,
        FoundKind,
        &'static str,
        &'static str,
        LicenceCode,
        Option<f64>,
        &'static str,
        CandidateState,
    );
    let kept: [Seeded; 6] = [
        (
            BankCode::Nasa,
            FoundKind::Footage,
            "Launch pad at dawn",
            "NASA",
            LicenceCode::UsGov,
            Some(42.0),
            "testsrc2=s=512x341",
            CandidateState::Waiting,
        ),
        (
            BankCode::Commons,
            FoundKind::Picture,
            "Deep space antenna, Goldstone",
            "J. Rivera",
            by_cc,
            None,
            "mandelbrot=s=512x341",
            CandidateState::Waiting,
        ),
        (
            BankCode::Openverse,
            FoundKind::Picture,
            "Clean room, 1992",
            "Archive volunteer",
            LicenceCode::Cc0,
            None,
            "smptebars=s=512x341",
            CandidateState::Waiting,
        ),
        (
            BankCode::Pexels,
            FoundKind::Picture,
            "Night sky over the dish",
            "Mara Lind",
            LicenceCode::Pexels,
            None,
            "gradients=s=512x341",
            CandidateState::Waiting,
        ),
        (
            BankCode::Pixabay,
            FoundKind::Picture,
            "Rocket at night",
            "skyfan",
            LicenceCode::Pixabay,
            None,
            "cellauto=s=512x341",
            CandidateState::Waiting,
        ),
        (
            BankCode::Commons,
            FoundKind::Picture,
            "Antenna control room",
            "Station staff",
            by_cc,
            None,
            "rgbtestsrc=s=512x341",
            CandidateState::Rejected,
        ),
    ];
    // Fit, summary, reason, look line and warnings, by position.
    let reviewed = |n: usize| -> Option<CandidateReview> {
        let (fit, summary, reason, look, warnings): (u8, &str, &str, &str, Vec<Warning>) = match n {
            1 => (
                88,
                "A large dish antenna pointing up, against a pale sky.",
                "Shows the antenna the video is about, from the ground.",
                "Recent colour photograph, daylight, low angle, sharp, centred framing.",
                Vec::new(),
            ),
            2 => (
                61,
                "Technicians in white suits around a satellite in a clean room.",
                "The right period and work, but no antenna in sight.",
                "1990s colour photograph, fluorescent light, slight grain, wide shot.",
                vec![Warning::Text, Warning::Person],
            ),
            4 => (
                40,
                "A rocket lit on the pad at night, a brand painted on its side.",
                "A launch, not the antenna; the brand cannot go on screen.",
                "Digital colour photograph, night, long exposure, vertical framing.",
                vec![Warning::Logo],
            ),
            _ => return None,
        };
        Some(CandidateReview {
            summary: summary.into(),
            look: look.into(),
            fit,
            reason: reason.into(),
            illustrates: Vec::new(),
            warnings,
            reviewed_at: at,
            model: "claude-haiku-5-5".into(),
        })
    };
    let mut candidates = Vec::new();
    for (n, (bank, kind, title, author, licence, seconds, source, state)) in
        kept.into_iter().enumerate()
    {
        let host = bank.hosts().last().copied().unwrap_or_default();
        let candidate = MediaCandidate {
            id: CandidateId::new(),
            project: project.id,
            bank,
            result_id: format!("seed-{n}"),
            kind,
            page: format!("{}seed/{n}", bank.home()),
            file: format!(
                "https://{host}/seed/{n}.{}",
                if kind == FoundKind::Footage {
                    "mp4"
                } else {
                    "jpg"
                }
            ),
            thumbnail: format!("https://{host}/seed/{n}-thumb.jpg"),
            preview: None,
            title: title.into(),
            author: author.into(),
            author_page: None,
            width: Some(1920),
            height: Some(1280),
            seconds,
            licence,
            stated: vec![licence],
            raw_licence: licence.code(),
            restrictions: if bank == BankCode::Nasa {
                vec!["No NASA insignia as branding".into()]
            } else {
                Vec::new()
            },
            term: "deep space antenna".into(),
            state,
            found_at: at,
            asset: None,
            review: reviewed(n),
        };
        let jpeg = dir.join(format!("{n}.jpg"));
        make(
            ffmpeg,
            &["-f", "lavfi", "-i", source, "-frames:v", "1", "-q:v", "4"],
            &jpeg,
        )?;
        thumbnails.keep(candidate.id, &std::fs::read(&jpeg)?)?;
        candidates.push(candidate);
    }
    db.add_candidates(&candidates)?;
    db.save_search_tally(
        project.id,
        &SearchTally {
            added: candidates.len(),
            left_out: LeftOutCount {
                licence: 7,
                networks: 1,
                hosts: 0,
                known: 0,
            },
            failed: Vec::new(),
            finished_at: Some(at),
        },
    )?;
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

/// The script Claude would have written for `project`.
pub(crate) fn script(
    db: &Database,
    templates: &Templates,
    project: &VideoProject,
    text: &str,
    now: SystemTime,
) -> anyhow::Result<()> {
    let template = &templates.script;
    let profile = template.owner;
    let generation = Generation {
        id: GenerationId::new(),
        owner: profile,
        project: project.id,
        provider: Provider::Claude,
        model: "claude-fixture".into(),
        template: TemplateUsed {
            id: template.id,
            number: 1,
        },
        instructions: String::new(),
        prompt: "recorded fixture".into(),
        output: text.into(),
        usage: TokenUsage::default(),
        generated_at: now,
        job: None,
    };
    let generated =
        GeneratedScript::new(generation).map_err(|error| anyhow!("the script: {error:?}"))?;
    db.save_script(&Script::first(generated, now))?;
    Ok(())
}

/// Four videos posted on YouTube over the last six weeks, with views
/// taken a few times since.
fn past_posts(
    db: &Database,
    profile: ProfileId,
    channel: &Channel,
    now: SystemTime,
) -> anyhow::Result<()> {
    // Title, days since posted, and views taken (days after posting, views).
    type Post<'a> = (&'a str, u32, &'a [(f64, u64)]);
    let posts: [Post; 4] = [
        (
            "Who really built the first rocket",
            40,
            &[(3.0, 2_100), (9.0, 5_400), (30.0, 8_900)],
        ),
        (
            "The cosmonaut who was erased",
            25,
            &[(7.0, 1_300), (20.0, 2_000)],
        ),
        (
            "The station that fell on Australia",
            15,
            &[(2.5, 4_700), (10.0, 13_800)],
        ),
        ("Voices from Apollo 13", 4, &[(1.0, 900), (3.5, 2_600)]),
    ];
    for (n, (title, days_ago, views)) in posts.into_iter().enumerate() {
        let project = start_project(
            db,
            profile,
            channel,
            "space history",
            title,
            now - DAY * (days_ago + 2),
        )?;
        let posted_at = now - DAY * days_ago;
        let publication = Publication {
            id: PublicationId::new(),
            owner: profile,
            project: project.id,
            account: NetworkAccountId::new(),
            network: Network::YouTube,
            render: RenderId::new(),
            link: Some(
                PostLink::parse(
                    Network::YouTube,
                    &format!("https://www.youtube.com/watch?v=e2eArchive{n}"),
                )
                .valid()?,
            ),
            kind: PublicationKind::Manual,
            insights_id: None,
            posted_at,
            linked_at: posted_at,
            checked_at: Some(now),
            missing_since: None,
        };
        db.save_publication(&publication)?;
        let snapshots: Vec<_> = views
            .iter()
            .map(|&(age, views)| MetricsSnapshot {
                publication: publication.id,
                taken_at: posted_at + Duration::from_secs_f64(age * DAY.as_secs_f64()),
                views,
                likes: None,
                comments: None,
                owner: None,
                insights: Insights::default(),
            })
            .collect();
        db.save_sync(&[], &snapshots)?;
    }
    Ok(())
}

/// Six ideas the decision engine ranked, five with the channel's own
/// numbers as evidence.
fn ranked_ideas(
    db: &Database,
    profile: ProfileId,
    channel: &Channel,
    niche: &Niche,
    now: SystemTime,
) -> anyhow::Result<()> {
    let past = PastPerformance::of_channel(
        &ThemeRepository::projects(db, channel.id)?,
        &db.channel_publications(channel.id)?,
        &db.channel_snapshots(channel.id)?,
    );
    let evidence = past.evidence(niche);
    let reason = |score: u8, confidence: f64| Reason {
        score: Score::new(score),
        confidence: Confidence::new(confidence),
    };
    // Title, angle, first line, then the reasons' scores; the first one is
    // whether the first line would hold a viewer.
    let ideas: [(&str, &str, &str, [u8; 5]); 6] = [
        (
            "The satellite that fell on Canada",
            "How a reactor scattered over the tundra in 1978, and the cleanup nobody remembers.",
            "In January 1978, a nuclear reactor fell out of the sky over Canada.",
            [88, 80, 60, 35, 85],
        ),
        (
            "The last message from Mars 3",
            "Twenty seconds of signal, then silence: what the first lander on Mars sent home.",
            "The first machine to land on Mars spoke for twenty seconds, and never again.",
            [82, 85, 55, 40, 70],
        ),
        (
            "Why Skylab came down early",
            "The sun, not the engineers, decided when the first station would fall.",
            "Seventy-seven tons of space station were coming down, and nobody could steer them.",
            [64, 70, 70, 55, 45],
        ),
        (
            "The thirteen who never flew",
            "Thirteen pilots passed the astronaut tests in 1961, and none of them flew.",
            "They passed every test the astronauts did. Then the program was cancelled.",
            [66, 75, 65, 60, 50],
        ),
        (
            "A capsule and no way back",
            "An early flight, told by the engineers who knew it would not return.",
            "The engineers knew before launch: there was no way to bring her home.",
            [71, 65, 50, 75, 25],
        ),
        // From before ideas had a format and a first line (#859).
        ("The shuttle that flew once", "", "", [0, 60, 45, 30, 0]),
    ];
    let mut themes = Vec::new();
    for (position, (title, angle, first_line, scores)) in ideas.into_iter().enumerate() {
        let mut theme = Theme::suggested(
            profile,
            channel.id,
            niche.clone(),
            ThemeIdea::opening_with(title, angle, first_line).valid()?,
            now - Duration::from_secs(600),
            position as u32,
            None,
        );
        // Two came from Suggest in the line of a style (#391), the
        // channel's default style seeded below.
        if matches!(position, 1 | 3) {
            theme = theme.in_line_of("Deep-space documentary");
        }
        if !first_line.is_empty() {
            theme = theme.for_format(channel.details.format());
        }
        // The last one was ranked before the channel had any history.
        let performance = evidence
            .filter(|_| position < 5)
            .map(|evidence| PerformanceReason {
                reason: reason(scores[4], 0.62 + position as f64 * 0.03),
                evidence,
            });
        theme.rank(ThemeRanking {
            hook: (!first_line.is_empty()).then(|| reason(scores[0], 0.74)),
            fit: reason(scores[1], 0.84),
            trend: reason(scores[2], 0.71),
            competition: reason(scores[3], 0.77),
            performance,
            model: "jev-e2e-fixture".into(),
            ranked_at: now - Duration::from_secs(540),
        })?;
        themes.push(theme);
    }
    db.save_themes(&themes)?;
    Ok(())
}

/// Market numbers for four seed niches, as the YouTube Data API returned
/// them.
fn research(
    db: &Database,
    profile: ProfileId,
    channel: &Channel,
    now: SystemTime,
) -> anyhow::Result<()> {
    let seeds = [
        "space history",
        "lost missions",
        "cold war science",
        "rocket failures",
    ];
    let parsed = NicheSeeds::parse(&seeds).valid()?;
    NicheResearchRepository::set_seeds(db, channel.id, &parsed)?;
    let samples: [(u64, u64, u64); 4] = [
        (4_200, 38_000, 12_000),
        (1_100, 61_000, 4_500),
        (2_600, 22_000, 48_000),
        (7_800, 15_000, 160_000),
    ];
    for (niche, (volume, views, subs)) in parsed.niches().iter().zip(samples) {
        let uploads = (0..12u64)
            .map(|i| UploadSample {
                channel_id: format!("UCe2e{i:03}"),
                published_at: now - DAY * (2 + i as u32 * 2),
                views: views / 2 + i * views / 12,
                channel_subscribers: Some(subs / 3 + i * subs / 8),
            })
            .collect();
        NicheResearchRepository::save(
            db,
            &NicheResearch {
                owner: profile,
                niche: niche.clone(),
                market: channel.details.market(),
                format: Some(channel.details.format()),
                fetched_at: now - Duration::from_secs(3_600),
                sample: MarketSample {
                    upload_volume: volume,
                    uploads,
                },
            },
        )?;
    }
    Ok(())
}

/// The folder a job of the QA runner keeps what [`make`] made in: every run
/// of it starts from the same pictures and recordings, and drawing them took
/// Windows half a minute each time.
const MADE: &str = "BARDO_QA_MADE";

/// Runs the bundled ffmpeg to make a fixture file, or copies the one made
/// before from the same arguments.
pub fn make(ffmpeg: &Path, args: &[&str], out: &Path) -> anyhow::Result<()> {
    match std::env::var_os(MADE) {
        Some(made) => make_once(Path::new(&made), ffmpeg, args, out),
        None => draw(ffmpeg, args, out),
    }
}

fn make_once(made: &Path, ffmpeg: &Path, args: &[&str], out: &Path) -> anyhow::Result<()> {
    // What comes from a file is not told by its arguments.
    if args.iter().any(|arg| Path::new(arg).is_file()) {
        return draw(ffmpeg, args, out);
    }
    let mut hash = Sha256::new();
    for arg in args {
        hash.update(arg.len().to_le_bytes());
        hash.update(arg);
    }
    let kind = out.extension().unwrap_or_default().to_string_lossy();
    let kept = made.join(format!("{:x}.{kind}", hash.finalize()));
    if kept.is_file() {
        std::fs::copy(&kept, out).with_context(|| format!("copying to {}", out.display()))?;
        return Ok(());
    }
    draw(ffmpeg, args, out)?;
    // A pattern (`%02d`) leaves files of other names.
    if out.is_file() {
        std::fs::create_dir_all(made)?;
        // Whole or not at all, should the program be ended meanwhile.
        let half = kept.with_extension("half");
        std::fs::copy(out, &half)?;
        std::fs::rename(&half, &kept)?;
    }
    Ok(())
}

fn draw(ffmpeg: &Path, args: &[&str], out: &Path) -> anyhow::Result<()> {
    let output = Command::new(ffmpeg)
        .args(["-y", "-hide_banner", "-loglevel", "error"])
        .args(args)
        .arg(out)
        .output()
        .with_context(|| format!("running {}", ffmpeg.display()))?;
    if !output.status.success() {
        bail!(
            "ffmpeg could not make {}: {}",
            out.display(),
            String::from_utf8_lossy(&output.stderr)
        );
    }
    Ok(())
}

/// The recording of the user the narration was captured from, as the
/// capture job would have left it: its copy in the project folder (a
/// small stand-in, picture and sound) and the takes cut from the
/// narration's words.
#[allow(clippy::too_many_arguments)]
fn capture(
    db: &Database,
    ffmpeg: &Path,
    dir: &Path,
    profile: ProfileId,
    project: &VideoProject,
    narration: &Narration,
    voice: CaptureVoice,
    now: SystemTime,
) -> anyhow::Result<()> {
    let id = CaptureId::new();
    let video_file = format!("capture-{id}.mov");
    let seconds = (NARRATION_MS / 1000).to_string();
    make(
        ffmpeg,
        &[
            "-f",
            "lavfi",
            "-i",
            &format!("color=c=0x2a3a4a:s=720x1280:d={seconds}:r=30"),
            "-f",
            "lavfi",
            "-i",
            &format!("sine=f=220:d={seconds}"),
            "-pix_fmt",
            "yuv420p",
            "-c:v",
            "mpeg4",
            "-q:v",
            "31",
            "-g",
            "300",
            "-c:a",
            "aac",
            "-shortest",
        ],
        &dir.join(&video_file),
    )?;
    let capture = Capture {
        id,
        project: project.id,
        owner: profile,
        file_name: CAPTURE_NAME.into(),
        video_file,
        video: CaptureVideo {
            width: 720,
            height: 1280,
            fps_milli: 30_000,
            duration: Duration::from_millis(NARRATION_MS),
        },
        confirmation: CaptureConfirmation {
            text: "This recording shows only me.".into(),
            at: now,
        },
        voice,
        narration: narration.id,
        coverage: 1000,
        takes: Takes::split(&bardo_app::take_source(narration)),
        imported_at: now,
        job: None,
    };
    db.save_capture(&capture)?;
    // Each take's face mesh, as the analysis on the graphics card would
    // have left it; the second take turns away for a moment.
    for (index, take) in capture.takes.as_slice().iter().enumerate() {
        let frames = ((take.end - take.start).as_secs_f64() * 30.0).round() as u32;
        db.save_analysis(&TakeAnalysis {
            project: project.id,
            capture: capture.id,
            position: index as u32,
            revision: take.revision,
            part: AnalysisPart::Face,
            device: Device::Gpu,
            model: "MediaPipe Face Landmarker float16 v1".into(),
            checks: TakeChecks {
                frames,
                turned: if index == 1 { 12 } else { 0 },
                ..TakeChecks::default()
            },
            depth_range: None,
            finished_at: now,
            job: None,
        })?;
    }
    Ok(())
}

/// The narration compared with its script (#795): a word that was not said,
/// a silence, and a name put aside.
fn narration_check(
    db: &bardo_storage::Database,
    narration: &Narration,
    at: SystemTime,
) -> anyhow::Result<()> {
    let sentences = narration.text.sentences();
    let place = |said: &str| {
        sentences
            .iter()
            .position(|sentence| sentence.contains(said))
    };
    let when = |word: &str| {
        narration
            .words()
            .find(|(said, _)| said.trim_matches(|c: char| !c.is_alphanumeric()) == word)
            .map(|(_, timed)| timed.start)
            .unwrap_or_default()
    };
    let note = |place, kind, weight, what: &str, heard| Finding {
        place,
        kind: Some(kind),
        weight,
        what: what.into(),
        why: String::new(),
        mend: String::new(),
        heard: Some(heard),
        dismissed: false,
    };
    let at_word = |word: &str, lasts: u64, words: &str| {
        let from = when(word);
        HeardAt {
            from,
            to: from + Duration::from_millis(lasts),
            words: words.into(),
        }
    };
    ContentReviewRepository::save_review(
        db,
        &ContentReview {
            thing: ReviewedThing::narration(narration.project),
            subject: narration_subject(narration),
            findings: vec![
                note(
                    place("faint"),
                    FindingKind::SaidOtherwise,
                    FindingWeight::Serious,
                    "faint",
                    at_word("faint", 500, "loud"),
                ),
                note(
                    place("Engineers"),
                    FindingKind::Silence,
                    FindingWeight::Minor,
                    "night … for",
                    at_word("night", 2_400, ""),
                ),
                Finding {
                    dismissed: true,
                    ..note(
                        place("Mars"),
                        FindingKind::SaidOtherwise,
                        FindingWeight::Minor,
                        "Mars",
                        at_word("Mars", 400, "Marse"),
                    )
                },
            ],
            reviewed_at: at,
            model: "scribe_v3".into(),
            job: None,
        },
    )?;
    Ok(())
}

/// The project ready to render: what the script, narration, scene and
/// image steps would have saved, and imported media on the cut.
fn render_ready(
    db: &Database,
    templates: &Templates,
    channel: &Channel,
    projects_dir: &Path,
    ffmpeg: &Path,
    now: SystemTime,
) -> anyhow::Result<VideoProject> {
    let profile = templates.script.owner;
    let project = start_project(db, profile, channel, "space history", PROJECT_TITLE, now)?;
    let template = &templates.image;
    let generation = |provider: Provider, model: &str, template: &TemplateVersion| Generation {
        id: GenerationId::new(),
        owner: profile,
        project: project.id,
        provider,
        model: model.into(),
        template: TemplateUsed {
            id: template.id,
            number: 1,
        },
        instructions: String::new(),
        prompt: "recorded fixture".into(),
        output: String::new(),
        usage: TokenUsage::default(),
        generated_at: now,
        job: None,
    };

    script(db, templates, &project, NARRATION, now)?;

    let dir = projects_dir.join(project.id.to_string());
    std::fs::create_dir_all(&dir)?;
    // A voice-like level: pink noise swelling five times a second.
    make(
        ffmpeg,
        &[
            "-f",
            "lavfi",
            "-i",
            &format!(
                "anoisesrc=d={}:c=pink:a=0.4,volume='0.2+0.8*abs(sin(t*5))':eval=frame",
                NARRATION_MS / 1000
            ),
            "-ac",
            "2",
            "-ar",
            "48000",
        ],
        &dir.join("narration-1.mp3"),
    )?;
    let chars: Vec<char> = NARRATION.chars().collect();
    let step = NARRATION_MS / chars.len() as u64;
    let alignment = Alignment {
        chars: chars
            .iter()
            .enumerate()
            .map(|(n, c)| CharTiming {
                text: c.to_string(),
                start: Duration::from_millis(n as u64 * step),
                end: Duration::from_millis((n as u64 + 1) * step),
            })
            .collect(),
    };
    // The user's capture, voiced by the persona's realistic voice: posts
    // need the synthetic-content disclosure.
    let voice = CaptureVoice::Persona {
        voice: VoiceRef::new(Provider::ElevenLabs, VOICE_ID, VOICE_NAME)?,
        presets: GenerationPresets::default(),
    };
    let narration = Narration {
        id: NarrationId::new(),
        project: project.id,
        owner: profile,
        text: ScriptText::new(NARRATION).valid()?,
        source: NarrationSource::Captured {
            file_name: CAPTURE_NAME.into(),
            voice: voice.clone(),
            model: "eleven_multilingual_sts_v2".into(),
            aligner: Provider::ElevenLabs,
        },
        audio_file: "narration-1.mp3".into(),
        duration: Duration::from_millis(NARRATION_MS),
        words: WordTimings::from_alignment(NARRATION, &alignment),
        generated_at: now,
        job: None,
    };
    db.save_narration(&narration)?;
    capture(db, ffmpeg, &dir, profile, &project, &narration, voice, now)?;
    narration_check(db, &narration, now)?;

    let prompts = [
        "A small probe on a launch pad, archival photo, 1977",
        "The probe crossing the orbit of Mars, red planet glowing",
        "A fading radio signal on an old oscilloscope",
        "Engineers in a dark control room at night",
        "Giant radio antennas at dawn under a pale sky",
    ];
    let drafts = (0..prompts.len())
        .map(|n| SceneDraft {
            first_sentence: n,
            prompt: prompts[n].into(),
            ..SceneDraft::default()
        })
        .collect();
    let mut plan = ScenePlan::from_drafts(
        generation(Provider::Claude, "claude-fixture", template),
        &narration,
        Vec::new(),
        drafts,
        now,
    )?;
    let colors = ["0x1d3557", "0x7a2e1f", "0x1f4d3a", "0x3a2a5c", "0x5c4a1f"];
    for (index, color) in colors.iter().enumerate().take(plan.scenes().len()) {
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
            &dir.join(&file),
        )?;
        let scene = plan.scene_mut(index, now)?;
        scene.add_image(SceneImage {
            file,
            generation: generation(Provider::Gemini, "image-fixture", template),
        });
        let _ = scene.accept_image();
    }
    // One scene waits on its review: a new picture beside the current one.
    let file = "scene-3-new.png".to_owned();
    make(
        ffmpeg,
        &[
            "-f",
            "lavfi",
            "-i",
            "gradients=s=1280x720:c0=0x2f6f58:c1=0x101418:x0=0:y0=720:x1=1280:y1=0:d=1",
            "-frames:v",
            "1",
        ],
        &dir.join(&file),
    )?;
    plan.scene_mut(2, now)?.add_image(SceneImage {
        file,
        generation: generation(Provider::Gemini, "image-fixture", template),
    });
    // Two clips wait on their review, so that the cut stays of pictures.
    for index in [1, 3] {
        let file = format!("clip-{}.mp4", index + 1);
        make(
            ffmpeg,
            &[
                "-f",
                "lavfi",
                "-i",
                &format!(
                    "gradients=s=1280x720:c0={}:c1=0x101418:speed=0.02:r=24:d=5",
                    colors[index]
                ),
                "-pix_fmt",
                "yuv420p",
            ],
            &dir.join(&file),
        )?;
        let scene = plan.scene_mut(index, now)?;
        let source_image = scene
            .image()
            .context("the scene has no picture")?
            .generation
            .id;
        scene.add_clip(SceneClip {
            file,
            seconds: 5,
            stretch: None,
            source_image,
            follows: None,
            generation: generation(Provider::Gemini, "video-fixture", template),
            draft: None,
        });
    }
    db.save_scene_plan(&plan)?;
    plan_notes(db, &project, &plan, now)?;
    picture_notes(db, &project, &plan, now)?;
    clip_notes(db, &project, &plan, now)?;

    let import = |name: &str, args: &[&str], kind, secs, picture| -> anyhow::Result<MediaAsset> {
        let id = MediaAssetId::new();
        let file = MediaAsset::file_name(id, name);
        make(ffmpeg, args, &dir.join(&file))?;
        let asset = MediaAsset {
            id,
            project: project.id,
            owner: profile,
            kind,
            source: AssetSource::Imported,
            file,
            name: name.into(),
            duration: Duration::from_secs(secs),
            picture,
            imported_at: now,
        };
        db.save_media_asset(&asset)?;
        Ok(asset)
    };
    let music = import(
        "Night Drive (bed).mp3",
        &[
            "-f",
            "lavfi",
            "-i",
            "sine=f=220:d=20,volume='3+2*sin(t*2)':eval=frame",
            "-ac",
            "2",
            "-ar",
            "48000",
        ],
        MediaKind::Audio,
        20,
        None,
    )?;
    let hit = import(
        "whoosh.wav",
        &[
            "-f",
            "lavfi",
            "-i",
            "anoisesrc=d=2:c=white:a=0.5,afade=t=out:st=0.3:d=1.7",
            "-ac",
            "2",
            "-ar",
            "48000",
        ],
        MediaKind::Audio,
        2,
        None,
    )?;
    let footage = import(
        "drone over antennas.mp4",
        &[
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=1080x1920:d=4:r=30",
            "-pix_fmt",
            "yuv420p",
            "-c:v",
            "mpeg4",
            "-q:v",
            "4",
        ],
        MediaKind::Video,
        4,
        Some(PictureSize::new(1080, 1920)),
    )?;
    // Its stills move as a new channel's do, so the render draws them.
    let mut timeline = Timeline::rough_cut(&plan, &narration, AspectRatio::Landscape)
        .with_motion(MotionDefault::default(), &plan);
    for (asset, track, at) in [
        (&music, Track::Music, Duration::from_secs(2)),
        (&hit, Track::Sfx, Duration::from_millis(9_600)),
        (&footage, Track::Video, Duration::from_secs(10)),
    ] {
        let (edit, _) = timeline
            .place(asset, track, at)
            .map_err(|error| anyhow!("placing {}: {error:?}", asset.name))?;
        timeline
            .apply(&edit)
            .map_err(|error| anyhow!("placing {}: {error:?}", asset.name))?;
    }
    db.save_timeline(&timeline.to_saved(
        project.id,
        profile,
        bardo_domain::CutBasis::Plan {
            scene_plan: plan.id,
            narration: narration.id,
        },
        now,
    ))?;

    let mut music_prompt = generation(Provider::Claude, "claude-fixture", &templates.music);
    music_prompt.output = "Slow cinematic ambient bed at 70 BPM in D minor: warm analog pads, \
        a soft sub pulse and distant glassy plucks. Instrumental, no vocals, gentle dynamics \
        that leave room for a narrator."
        .into();
    db.save_music_prompt(&MusicPrompt::generated(music_prompt, now).valid()?)?;

    // Every network's title, text and tags, with accents for the export's
    // UTF-8.
    let written = generation(Provider::Claude, "claude-fixture", &templates.metadata);
    let metadata: Vec<_> = Network::ALL
        .into_iter()
        .map(|network| {
            VideoMetadata::generated(
                network,
                VideoMetadataDraft {
                    title: PROJECT_TITLE.into(),
                    description: "In 1977 a probe left Earth and went silent. Decades later, \
                        the antennas heard it again. Narração e música: Bardo e2e."
                        .into(),
                    tags: vec!["space".into(), "history".into(), "missões".into()],
                },
                written.clone(),
                now,
            )
            // YouTube's was picked from three (#861).
            .offering(if network == Network::YouTube {
                OFFERED_TITLES.map(str::to_owned).to_vec()
            } else {
                Vec::new()
            })
        })
        .collect();
    db.save_video_metadata(&metadata)?;
    Ok(project)
}

/// The last scene of the render-ready video is composed (#473): a title
/// entering on "antennas", its clip made before the render.
fn composed_scene(bardo: &Bardo, project: &VideoProject) -> anyhow::Result<()> {
    let composition = Composition::read(
        r#"{"format": 1, "design": "title", "title": "The signal returns",
            "title_cue": {"at": 6, "word": "antennas"}, "subtitle": "Decades later"}"#,
    )
    .map_err(|error| anyhow!("the composed scene: {error:?}"))?;
    let scenes = |bardo: &Bardo| {
        bardo
            .scenes(project.id)
            .map_err(|error| anyhow!("the scenes: {error}"))
    };
    let last = scenes(bardo)?
        .plan
        .map(|plan| plan.scenes().len())
        .unwrap_or_default()
        .checked_sub(1)
        .ok_or_else(|| anyhow!("the video has no scenes"))?;
    bardo
        .save_composition(project.id, last, composition)
        .map_err(|error| anyhow!("the composed scene: {error}"))?;
    // Saving starts composing it, free and on the computer: the render
    // waits for it.
    let start = std::time::Instant::now();
    loop {
        let view = scenes(bardo)?;
        if !view.to_compose.contains(&last) && !view.is_busy() {
            return Ok(());
        }
        if start.elapsed() > Duration::from_secs(120) {
            bail!("the composed scene was not composed in two minutes");
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// How the render-ready video's post texts read (#796): notes on YouTube's,
/// one put aside, and on TikTok's; the other networks have none.
fn post_texts_review(
    bardo: &Bardo,
    db: &Database,
    project: &VideoProject,
    now: SystemTime,
) -> anyhow::Result<()> {
    let note =
        |field: Option<PostField>, kind, weight, what: &str, why: &str, mend: &str| Finding {
            place: field.map(PostField::place),
            kind: Some(kind),
            weight,
            what: what.into(),
            why: why.into(),
            mend: mend.into(),
            dismissed: false,
            heard: None,
        };
    let reviews: Vec<ContentReview> = bardo
        .post_text_subjects(project.id)
        .map_err(|error| anyhow!("the post texts: {error}"))?
        .into_iter()
        .map(|(part, subject)| ContentReview {
            thing: ReviewedThing::post_part(project.id, part),
            subject,
            findings: match part {
                PostPart::Network(Network::YouTube) => vec![
                    note(
                        Some(PostField::Title),
                        FindingKind::BrokenPromise,
                        FindingWeight::Serious,
                        "The title says the probe never came back, and the video ends with it \
                            heard again.",
                        "Whoever came for a loss feels misled at the end.",
                        "Name the silence, not the loss.",
                    ),
                    note(
                        Some(PostField::Tags),
                        FindingKind::OffTopic,
                        FindingWeight::Minor,
                        "\u{201c}history\u{201d} is too wide to say what the video is about.",
                        "It places the video beside ones on wars and kings.",
                        "Name the probe or the mission.",
                    ),
                    Finding {
                        dismissed: true,
                        ..note(
                            Some(PostField::Description),
                            FindingKind::WastedLine,
                            FindingWeight::Minor,
                            "The first line gives the year before the story.",
                            "It is all most people see before they open the rest.",
                            "Open on the antennas that heard it again.",
                        )
                    },
                ],
                PostPart::Network(Network::TikTok) => vec![note(
                    Some(PostField::Description),
                    FindingKind::NetworkTone,
                    FindingWeight::Minor,
                    "The caption reads like an encyclopedia.",
                    "People on TikTok expect somebody talking to them.",
                    "Ask the question the video answers.",
                )],
                _ => Vec::new(),
            },
            reviewed_at: now,
            model: "claude-fixture".into(),
            job: None,
        })
        .collect();
    db.save_reviews(&reviews)?;
    Ok(())
}

/// This month's spend: two budgets, one near and one reached, and a call
/// without a price.
fn spend(
    db: &Database,
    profile: ProfileId,
    space: &Channel,
    sea: &Channel,
    probe: &VideoProject,
    ship: &VideoProject,
    now: SystemTime,
) -> anyhow::Result<()> {
    use CostPurpose::*;
    use Provider::*;
    let record =
        |provider, model: &str, purpose, cents, channel: &Channel, project: &VideoProject| {
            CostRecord {
                id: CostRecordId::new(),
                owner: profile,
                provider,
                model: model.into(),
                purpose,
                usage: Metered {
                    input_tokens: 812,
                    output_tokens: 2_431,
                    ..Metered::default()
                },
                cost: if cents == 0 {
                    Cost::Unpriced
                } else {
                    Cost::Estimated(Money::from_cents(cents))
                },
                channel: Some(channel.id),
                project: Some(project.id),
                job: None,
                origin: WorkOrigin::default(),
                paid_by: bardo_app::bardo_domain::KeyPayer::App,
                at: now - Duration::from_secs(3600),
            }
        };
    for cost in [
        record(Claude, "claude-fixture", Script, 312, space, probe),
        record(Claude, "claude-fixture", ScenePlan, 188, space, probe),
        record(Gemini, "image-fixture", SceneImage, 1_240, space, probe),
        record(Gemini, "video-fixture", SceneClip, 1_620, space, probe),
        record(ElevenLabs, "voice-fixture", Narration, 420, sea, ship),
        record(Claude, "claude-fixture", Script, 290, sea, ship),
        record(Higgsfield, "clip-fixture", SceneClip, 0, space, probe),
    ] {
        db.record_cost(&cost)?;
    }
    // Archives pays Claude with its own key, against its own budget
    // (#343). Only the note is seeded: the key itself would be a secret.
    db.save_project_key(&ProjectKey {
        project: space.project,
        provider: Claude,
        saved_at: now,
    })?;
    db.save_project_budget(&ProjectBudget {
        project: space.project,
        budget: Budget {
            provider: Claude,
            monthly: Money::from_cents(800),
        },
    })?;
    let mut own = record(Claude, "claude-fixture", Script, 655, space, probe);
    own.paid_by = KeyPayer::Project(space.project);
    db.record_cost(&own)?;
    for (provider, cents) in [(Gemini, 3_200), (Claude, 1_000)] {
        db.save_budget(
            profile,
            &Budget {
                provider,
                monthly: Money::from_cents(cents),
            },
        )?;
    }
    Ok(())
}

/// A finished job and one that failed for good, for the Jobs panel.
fn jobs(db: &Database, profile: ProfileId, now: SystemTime) -> anyhow::Result<()> {
    let mut done = Job::new(profile, JobKind::MetricsSync, "");
    done.start(now)?;
    done.complete()?;
    JobRepository::save(db, &done)?;
    let mut failed = Job::new(profile, JobKind::NicheResearch, "");
    failed.start(now)?;
    failed.fail_attempt(
        JobFailure::new(JobFailureKind::MissingKey, "no YouTube Data API key saved"),
        now,
        &RetryPolicy::default(),
    )?;
    JobRepository::save(db, &failed)?;
    Ok(())
}

/// Two learned styles written by hand: the space channel's project's own
/// and a global one, so the project's Styles and the global library's
/// Styles tab each list something of their own. The project's own is the
/// space channel's default style, every section on but Visual, so its
/// videos follow it (#383).
fn styles(
    db: &Database,
    profile: ProfileId,
    channel: &Channel,
    ffmpeg: &Path,
    now: SystemTime,
) -> anyhow::Result<()> {
    let style = |owner,
                 name: &str,
                 render_line: &str,
                 sections: [&str; 6]|
     -> anyhow::Result<LearnedStyle> {
        let text = LearnedStyleText::validate(LearnedStyleDraft {
            name: name.into(),
            render_line: render_line.into(),
            sections: sections.map(str::to_owned),
        })
        .map_err(|errors| anyhow!("the learned style {name}: {errors:?}"))?;
        let style = LearnedStyle::new(profile, owner, text, now);
        LearnedStyleRepository::save_style(db, &style)?;
        Ok(style)
    };
    let documentary = style(
        Some(channel.project),
        "Deep-space documentary",
        "Painterly digital illustration with soft volumetric light, fine film grain, deep \
         navy and amber palette, crisp silhouettes against wide star fields",
        [
            "Wide establishing shots first, then slow push-ins on one detail. The horizon \
             sits low; the subject stays off-centre.",
            "Scenes of five to eight seconds. The opening cuts three times in the first ten \
             seconds, then settles.",
            "Opens on a question with a number in it. Three parts, each closing on what is \
             still unknown. Short sentences.",
            "Slow ambient pads and a sparse piano, around 70 beats a minute, dropping under \
             the voice.",
            "Calm and unhurried, with a pause before each figure.",
            "Missions that went quiet, instruments that outlived their plans, measurements \
             nobody expected.",
        ],
    )?;
    reference_videos(db, &documentary, ffmpeg, now)?;
    written(db, &documentary, now)?;
    LearnedStyleRepository::set_channel_style(
        db,
        channel.id,
        Some(StyleInUse {
            style: documentary.id,
            // Visual stays off, so the pictures seeded below stay in the
            // channel's look (#387): the panel shows switching it on.
            switches: StyleSwitches::every_section_of(&documentary.text)
                .with(StyleSection::Visual, false),
        }),
    )?;
    style(
        None,
        "Fast explainer",
        "Bold-outlined shapes in flat colour, bright saturated palette, simple \
         geometric forms, clean white background",
        [
            "Centred subjects, one idea per frame, labels drawn into the picture.",
            "Scenes of two to three seconds, a cut on every sentence.",
            "",
            "",
            "Quick and bright, no pauses.",
            "",
        ],
    )?;
    Ok(())
}

/// What the documentary style's learning wrote (#385): its names, pending
/// text for the render line and two sections (one marked for a listed
/// name), and its suggested settings, so the review shows every state.
fn written(db: &Database, style: &LearnedStyle, now: SystemTime) -> anyhow::Result<()> {
    let mut names = StyleNames::default();
    names.add(["Voyager", "Deep Field Weekly"]);
    names.allow(StyleSection::Themes, "Voyager").valid()?;
    LearnedStyleRepository::save_style_names(db, style.id, &names)?;
    for (field, text) in [
        (
            StyleField::RenderLine,
            "Painterly digital illustration, soft volumetric light, deep navy and amber, \
             fine grain, small bright subjects against wide dark fields",
        ),
        (
            StyleField::Section(StyleSection::Music),
            "Ambient pads with a sparse piano, about 70 beats a minute, falling away under \
             the voice and rising for the last line.",
        ),
        (
            StyleField::Section(StyleSection::Script),
            "Opens like Deep Field Weekly: a question with a number in it, then three short \
             parts, each ending on what is still unknown.",
        ),
    ] {
        LearnedStyleRepository::set_pending_text(
            db,
            style.id,
            &PendingText {
                field,
                text: text.into(),
                written_at: now,
            },
        )?;
    }
    LearnedStyleRepository::save_suggested(
        db,
        style.id,
        &SuggestedSettings {
            format: Some(VideoFormat::Long),
            caption_style: Some(CaptionStyle::Boxed),
            caption_highlight: Some(CaptionHighlight::Off),
            transition: Some(TransitionKind::Crossfade),
            motion: Some(MotionPattern::Varied),
            motion_strength: Some(MotionStrength::Subtle),
            ground: Some(Rgb(0x10, 0x26, 0x1c)),
            ink: Some(Rgb(0xf3, 0xea, 0xd3)),
            accent: None,
            type_kind: Some(TypeKind::Serif),
            // The line of the analyses each comes from (#390); the
            // strength has none, as a writing may leave one out.
            reasons: [
                "Landscape videos of eight to twelve minutes.".into(),
                "Short white lines low on a dark band, a few words at a time.".into(),
                "No word is marked as it is spoken.".into(),
                "Slow dissolves between every shot.".into(),
                "Each still moves: a push-in, then a slow pan.".into(),
                String::new(),
                "Titles stand on a deep green card.".into(),
                "Their letters are cream.".into(),
                String::new(),
                "Titles in a heavy serif.".into(),
            ],
        },
    )?;
    Ok(())
}

/// The documentary style's reference videos (#384, #386): a file analysed,
/// with its measures and moments, and one whose analysis failed; a
/// YouTube link analysed, with the model's estimates, and one Gemini could
/// not read, so the list shows every state without a paid call. The
/// analysed ones have boards (#389): the file's stills drawn by ffmpeg in
/// the project's Boards folder, the link's moments; the failed file waits
/// for its board.
fn reference_videos(
    db: &Database,
    style: &LearnedStyle,
    ffmpeg: &Path,
    now: SystemTime,
) -> anyhow::Result<()> {
    let video = |file: &str, label: &str, start: u64, length: u64| {
        ReferenceVideo::from_file(
            style.id,
            &ReferenceVideoDraft {
                input: ReferenceInput::File(Path::new("videos").join(file)),
                label: label.into(),
                start: Duration::from_secs(start),
                confirmed: true,
                board: true,
            },
            Duration::from_secs(length),
            AnalysisLimit::DEFAULT,
            now,
        )
        .map_err(|error| anyhow!("the reference video {file}: {error}"))
    };
    let mut analysed = video("voyager-cut.mp4", "The Voyager episode", 30, 754)?;
    let analysis = VideoAnalysis::read(
        &json!({
            "visual": "Wide star fields with one small subject low in the frame. Slow \
                       push-ins on instrument details; diagrams drawn in thin amber lines.",
            "pacing": "Three cuts in the first ten seconds, then shots of six to eight \
                       seconds. A black frame before each new part.",
            "script": "Opens on a question with a number in it. Three parts, each closing \
                       on what is still unknown.",
            "music": "Ambient pads and a sparse piano under the voice, rising only between \
                      parts.",
            "narration": "One calm voice, unhurried, with a pause before each figure.",
            "themes": "",
            "subject": "A probe that kept answering long after its mission ended",
            "names": ["Voyager"],
            "moments": [
                {"second": 4, "shows": "The opening question over a slow star field"},
                {"second": 83, "shows": "Hard cut to a close-up as the first figure is read"},
                {"second": 312, "shows": "A black frame, then the second part's title"},
            ],
            "music_share_percent": 85,
        })
        .to_string(),
        analysed.excerpt,
    )
    .map_err(|error| anyhow!("the reference video's analysis: {error}"))?;
    analysed.measures = Some(VideoMeasures::of(
        analysed.excerpt.length,
        &(1..92)
            .map(|shot| Duration::from_millis(shot * 6_500))
            .collect::<Vec<_>>(),
        Some(-16.4),
    ));
    analysed.take_analysis(Analysed {
        at: now,
        model: "gemini-3.8-flash".into(),
        analysis,
    });
    ReferenceVideoRepository::save_reference_video(db, &analysed)?;
    board_stills(db, style, &analysed, ffmpeg, now)?;
    let mut failed = video("lost-signal.mov", "", 0, 420)?;
    failed.failure = Some(JobFailureKind::UnexpectedAnswer.code().into());
    ReferenceVideoRepository::save_reference_video(db, &failed)?;

    let link = |id: &str, label: &str, start: u64| {
        let video = YouTubeVideo::from_id(id).ok_or_else(|| anyhow!("a video id: {id}"))?;
        ReferenceVideo::from_link(
            style.id,
            &ReferenceVideoDraft {
                input: ReferenceInput::Link(video),
                label: label.into(),
                start: Duration::from_secs(start),
                confirmed: false,
                board: true,
            },
            AnalysisLimit::DEFAULT,
            now,
        )
        .map_err(|error| anyhow!("the reference video {id}: {error}"))
    };
    let mut watched = link("Q7xb2Lm4pZk", "Deep field explainer", 15)?;
    let analysis = VideoAnalysis::read(
        &json!({
            "visual": "Telescope images held still, with thin white labels that fade in \
                       one at a time. Close crops on a single galaxy.",
            "pacing": "Long holds of ten to twelve seconds; a quicker run of cuts at the \
                       reveal near the end.",
            "script": "Starts from what the eye sees, then zooms out step by step to the \
                       scale of the whole field.",
            "music": "A low drone that swells at each step out.",
            "narration": "Measured and warm, with short sentences and long pauses.",
            "themes": "How big the universe is, told through one picture.",
            "subject": "What one small patch of sky holds",
            "names": [],
            "moments": [
                {"second": 20, "shows": "The first label fades in over a single galaxy"},
                {"second": 410, "shows": "A run of quick cuts as the full field is shown"},
            ],
            "music_share_percent": 90,
            "shots_per_minute": 5.5,
            "average_shot_seconds": 11,
        })
        .to_string(),
        watched.excerpt,
    )
    .map_err(|error| anyhow!("the linked video's analysis: {error}"))?;
    watched.take_analysis(Analysed {
        at: now,
        model: "gemini-3.8-flash".into(),
        analysis,
    });
    ReferenceVideoRepository::save_reference_video(db, &watched)?;
    ReferenceVideoRepository::save_board(
        db,
        watched.id,
        &Board {
            made_at: now,
            stills: Vec::new(),
        },
    )?;
    let mut private = link("kR3vN8wT1yE", "", 0)?;
    private.board = false;
    private.failure = Some(JobFailureKind::UnexpectedAnswer.code().into());
    private.failure_reason =
        Some("Request contains an invalid argument: the YouTube video is private.".into());
    ReferenceVideoRepository::save_reference_video(db, &private)?;
    Ok(())
}

/// The frame board of `video` (#389): a still per moment, drawn by ffmpeg
/// as a star field with a small amber subject, in the Boards folder of
/// the style's project.
fn board_stills(
    db: &Database,
    style: &LearnedStyle,
    video: &ReferenceVideo,
    ffmpeg: &Path,
    now: SystemTime,
) -> anyhow::Result<()> {
    let Some(project) = style.owner_project else {
        return Ok(());
    };
    let Some(folder) = ProjectRepository::project(db, project)?.and_then(|found| found.folder)
    else {
        return Ok(());
    };
    let boards = folder.join(bardo_domain::BOARDS_DIR);
    std::fs::create_dir_all(&boards)?;
    let mut stills = Vec::new();
    for (ix, at) in video.board_moments().into_iter().enumerate() {
        let still = BoardStill::new(at);
        let x = 120 + 140 * ix;
        let subject = format!(
            "color=c=0x0d1530:s=640x360,drawbox=x={x}:y=250:w=60:h=40:color=0xd9a441@1:t=fill,\
             drawbox=x=0:y=300:w=640:h=60:color=0x1c2747@1:t=fill"
        );
        make(
            ffmpeg,
            &["-f", "lavfi", "-i", &subject, "-frames:v", "1"],
            &boards.join(&still.file),
        )?;
        stills.push(still);
    }
    ReferenceVideoRepository::save_board(
        db,
        video.id,
        &Board {
            made_at: now,
            stills,
        },
    )?;
    Ok(())
}

/// The open project's source videos, added as the form does: a long talk
/// credited to its channel and already read, a recording nobody is
/// credited for, and one whose file was moved since. The talk is footage of
/// `video` too, so the editor has a footage map to show (#477).
fn source_videos(
    bardo: &mut Bardo,
    db: &Database,
    video: &VideoProject,
    projects_dir: &Path,
    ffmpeg: &Path,
) -> anyhow::Result<()> {
    let dir = projects_dir
        .parent()
        .ok_or_else(|| anyhow!("the projects folder's parent"))?
        .join("Source videos");
    std::fs::create_dir_all(&dir)?;
    // Two people at a table, a quarter in from each side.
    let people = TALKERS
        .map(|x| {
            let middle = (x * 320.) as i32;
            format!(
                "drawbox=x={}:y=108:w=84:h=72:color=0x0d1520@1:t=fill,\
                 drawbox=x={}:y=52:w=36:h=48:color=0xc98f68@1:t=fill",
                middle - 42,
                middle - 18
            )
        })
        .join(",");
    // 45 minutes at a frame a second: long to Bardo, quick to make.
    let talk = dir.join("night-sky-live-ep-12.mp4");
    make(
        ffmpeg,
        &[
            "-f",
            "lavfi",
            "-i",
            &format!("gradients=s=320x180:r=1:c0=0x1b2a41:c1=0xd98e4a:d=2712,{people}"),
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=180:sample_rate=16000:duration=2712",
            "-pix_fmt",
            "yuv420p",
            "-c:v",
            "mpeg4",
            "-c:a",
            "aac",
            "-b:a",
            "24k",
        ],
        &talk,
    )?;
    let worker = bardo.source_worker();
    let mut add = |file: &Path, link: &str, found: CreditFound| -> anyhow::Result<SourceVideoId> {
        let mut form = bardo.new_source_video();
        form.channel = video.channel;
        form.set_file(
            worker
                .inspect(file)
                .map_err(|error| anyhow!("the source video: {error}"))?,
        );
        if let Some(link) = form.set_link(link) {
            form.answered(&link, &found);
        }
        bardo
            .save_source_video(&form)
            .map_err(|error| anyhow!("the source video: {error}"))
    };
    // Shorter than the talk: a file is known by what it holds, and each
    // is read on its own.
    let shorter = |seconds: &str, to: &Path| {
        let talk = talk.display().to_string();
        make(ffmpeg, &["-i", &talk, "-t", seconds, "-c", "copy"], to)
    };
    let moved = dir.join("rooftop-interview.mp4");
    shorter("2400", &moved)?;
    add(
        &moved,
        "https://vimeo.com/76979871",
        CreditFound {
            author: Some("Rooftop Observatory".into()),
            title: Some("An hour with a telescope maker".into()),
            address: None,
        },
    )?;
    std::fs::remove_file(&moved)?;
    let recording = dir.join("club-meeting-2026-11.mp4");
    shorter("1500", &recording)?;
    add(&recording, "", CreditFound::default())?;
    let source = add(
        &talk,
        "https://www.youtube.com/watch?v=Q7xb2Lm4pZk",
        CreditFound {
            author: Some("Night Sky Live".into()),
            title: Some("What we still hear from Voyager, with the people who listen".into()),
            address: None,
        },
    )?;
    let read = bardo.source_worker().inspect(&talk)?;
    let said = read_talk(db, bardo.profile().id, &read)?;
    bardo
        .media_import(video.id)
        .and_then(|import| import.run(&talk))
        .map_err(|error| anyhow!("the talk as footage: {error:?}"))?;
    talk_highlights(db, source, &said)?;
    // The one marked by hand is a video already, cut and ready to edit.
    let marked = db
        .highlights(source)?
        .into_iter()
        .find(|highlight| highlight.origin == HighlightOrigin::Marked)
        .ok_or_else(|| anyhow!("the highlight marked by hand"))?;
    let video = bardo
        .make_highlight(marked.id, false, BudgetConsent::Ask)
        .map_err(|error| anyhow!("the highlight's video: {error}"))?;
    let making = bardo
        .making_job(video)
        .ok_or_else(|| anyhow!("the job that cuts the highlight"))?;
    let cut = crate::wait_for(bardo, making.id())?;
    if cut["state"] != "done" {
        bail!("the highlight was not cut: {cut}");
    }
    let piece = db
        .highlight_piece(video)?
        .ok_or_else(|| anyhow!("the highlight's piece"))?;
    db.save_piece_faces(&talkers(&piece))?;
    Ok(())
}

/// Where the two people of the talk are across its picture.
const TALKERS: [f32; 2] = [0.25, 0.75];

/// The faces of the talk's highlight as the models would find them, were
/// its drawn people real: the host on the left, the guests on the right.
fn talkers(piece: &HighlightPiece) -> PieceFaces {
    let changes: Vec<Duration> = (1..)
        .map(|nth| Duration::from_millis(17_300 * nth))
        .skip_while(|at| *at <= piece.from)
        .map(|at| at - piece.from)
        .take_while(|at| *at < piece.length)
        .collect();
    let mut seen = FacesSeen::new(piece.length, &changes);
    let mut at = Duration::ZERO;
    for tick in 0u32.. {
        if at >= piece.length {
            break;
        }
        seen.starts_shot(at);
        let speaker = piece
            .words
            .iter()
            .find(|word| word.start <= at && at < word.end)
            .and_then(|word| word.speaker);
        let faces = [(1, TALKERS[0]), (2, TALKERS[1])].map(|(track, x)| SeenFace {
            track,
            region: Region {
                x,
                y: 0.42,
                width: 0.12,
                height: 0.27,
            },
            mouth: match speaker {
                Some(number) if (number == 1) == (track == 1) && tick % 4 < 2 => 0.12,
                _ => 0.01,
            },
        });
        seen.saw(at, &faces);
        at += Duration::from_secs(1) / FOLLOWING_FPS;
    }
    seen.finish(piece.id, PictureSize::new(320, 180), &piece.words)
}

/// What is said in the talk, by three people, as a provider that tells
/// speakers and sounds would have heard it. Gives back when each line is
/// said.
fn read_talk(
    db: &Database,
    owner: ProfileId,
    file: &SourceFile,
) -> anyhow::Result<Vec<SourceRange>> {
    const LINES: [(u32, &str); 12] = [
        (
            1,
            "Welcome back to Night Sky Live. Tonight we talk about a machine that left home in 1977 and still calls every day.",
        ),
        (
            2,
            "Thank you. It does call, but the call is very faint by the time it gets here. We listen with a dish seventy meters wide.",
        ),
        (1, "How faint is faint?"),
        (
            2,
            "The transmitter on Voyager uses about as much power as the bulb in your fridge. What reaches the dish is billions of times weaker than what runs a watch.",
        ),
        (
            3,
            "And people always ask me why we do not just turn it up. You cannot turn up what you cannot find first.",
        ),
        (1, "So how do you find it?"),
        (
            3,
            "You know where to look, to a small fraction of a degree, and you know what it should sound like. Then you wait almost a day for the answer.",
        ),
        (
            2,
            "The longest conversation of my career had four sentences in it. It took a week.",
        ),
        (1, "Was there a day you thought it was over?"),
        (
            2,
            "In November of 2023 it started to send the same pattern again and again. It was talking, but it made no sense.",
        ),
        (
            3,
            "One chip had failed, with a small piece of code on it. We moved the code somewhere else, a few words at a time, from twenty-four billion kilometers away.",
        ),
        (
            1,
            "And then the data came back, and everybody in the room stood up.",
        ),
    ];
    let range = SourceRange {
        start: Duration::ZERO,
        end: file.facts.length,
    };
    let mut at = Duration::from_secs(4);
    let mut words = Vec::new();
    let mut sounds = Vec::new();
    let mut said = Vec::new();
    for (ix, (speaker, line)) in LINES.iter().cycle().enumerate() {
        if at + Duration::from_secs(20) > range.end {
            break;
        }
        let start = at;
        for word in line.split_whitespace() {
            let lasts = Duration::from_millis(180 + 30 * word.len() as u64);
            words.push(ReadWord {
                text: word.into(),
                start: at,
                end: at + lasts,
                speaker: Some(*speaker),
            });
            at += lasts + Duration::from_millis(60);
        }
        said.push(SourceRange { start, end: at });
        let sound = match ix % LINES.len() {
            4 => Some("laughter"),
            11 => Some("applause"),
            _ => None,
        };
        if let Some(sound) = sound {
            sounds.push(HeardSound {
                text: sound.into(),
                start: at,
                end: at + Duration::from_secs(2),
            });
            at += Duration::from_secs(2);
        }
        at += Duration::from_millis(900);
    }
    let part = ReadingPart {
        range,
        provider: Provider::ElevenLabs,
        model: "scribe_v2".into(),
        told: TranscriptionExtras {
            speakers: true,
            sounds: true,
        },
        words,
        sounds,
    };
    let shots = ReadingShots {
        range,
        changes: (1..)
            .map(|nth| Duration::from_millis(17_300 * nth))
            .take_while(|at| *at < range.end)
            .collect(),
    };
    let speaker = |number, name: Option<&str>| Speaker {
        number,
        name: name.map(Into::into),
        same_as: None,
    };
    db.save_reading_part(owner, &file.fingerprint, &part)?;
    db.save_reading_shots(owner, &file.fingerprint, &shots)?;
    db.save_speakers(
        owner,
        &file.fingerprint,
        &[
            speaker(1, Some("Mara Teles")),
            speaker(2, None),
            speaker(3, None),
        ],
    )?;
    Ok(said)
}

/// Highlights of the talk, as a search left them and a user decided on
/// some; one was marked by hand.
fn talk_highlights(
    db: &Database,
    source: SourceVideoId,
    said: &[SourceRange],
) -> anyhow::Result<()> {
    let now = SystemTime::now();
    let lines = |first: usize, last: usize| -> anyhow::Result<SourceRange> {
        match (said.get(first), said.get(last)) {
            (Some(first), Some(last)) => Ok(SourceRange {
                start: first.start,
                end: last.end,
            }),
            _ => bail!("the talk has no lines {first} to {last}"),
        }
    };
    let reason = |score| Reason {
        score: Score::new(score),
        confidence: Confidence::new(0.8),
    };
    // First and last line, the strongest one, title, opening line, why,
    // kind, the four answers and what the user decided.
    let found = [
        (
            (25, 28, 27),
            "Quieter than the bulb in your fridge",
            "This machine whispers from 24 billion km away",
            "A plain comparison makes a huge number easy to feel, and it ends on the best line.",
            HighlightKind::Explanation,
            [92, 88, 90, 95],
            HighlightState::Suggested,
        ),
        (
            (69, 71, 70),
            "The day Voyager stopped making sense",
            "Then it started talking nonsense",
            "It sets up a rescue nobody expects to work and gives the ending.",
            HighlightKind::Story,
            [84, 79, 91, 90],
            HighlightState::Suggested,
        ),
        (
            (100, 103, 103),
            "Four sentences in a week",
            "His longest conversation had four sentences",
            "A small personal detail says more about distance than any figure.",
            HighlightKind::Emotional,
            [71, 64, 78, 82],
            HighlightState::Suggested,
        ),
        (
            (148, 151, 150),
            "You cannot turn up what you cannot find",
            "Why not just turn it up?",
            "It answers a question everyone has in one short turn.",
            HighlightKind::Tip,
            [88, 81, 70, 86],
            HighlightState::Kept,
        ),
        (
            (192, 195, 194),
            "Welcome back to the show",
            "",
            "It introduces the subject and the guests.",
            HighlightKind::Opinion,
            [40, 22, 31, 74],
            HighlightState::Discarded,
        ),
    ];
    for ((first, last, best), title, opening, why, kind, [alone, hook, payoff, fit], state) in found
    {
        let mut highlight = Highlight::suggested(
            source,
            ProposedHighlight {
                stretch: lines(first, last)?,
                title: title.into(),
                opening: opening.into(),
                strongest: Some(lines(best, best)?),
                strong: vec![lines(first, first)?],
                reason: why.into(),
                kind,
            },
            (JobId::new(), FoundIn::Speech),
            now,
        );
        highlight.state = state;
        db.save_highlight(&highlight)?;
        db.save_highlight_rankings(&[(
            highlight.id,
            HighlightRanking {
                stands_alone: reason(alone),
                hook: reason(hook),
                payoff: reason(payoff),
                fit: Some(reason(fit)),
                model: "jev".into(),
                ranked_at: now,
            },
        )])?;
    }
    db.save_highlight(&Highlight::marked(
        source,
        lines(45, 47)?,
        "And everybody in the room stood up",
        now,
    ))?;
    Ok(())
}

/// The space channel's project world: a captain the probe video picked,
/// with her portrait in the channel's notes, her ship's bridge (picked
/// too) and her compass (a belonging), and a global narrator cat.
fn world(
    db: &Database,
    profile: ProfileId,
    channel: &Channel,
    probe: &VideoProject,
    ffmpeg: &Path,
    now: SystemTime,
) -> anyhow::Result<()> {
    let item =
        |kind, owner, name: &str, appearance: &str, always: &str| -> anyhow::Result<WorldItem> {
            let details = WorldItemDetails::validate(WorldItemDraft {
                name: name.into(),
                appearance: appearance.into(),
                always: always.into(),
                never: String::new(),
            })
            .map_err(|error| anyhow!("a character: {error:?}"))?;
            let character = WorldItem::new(profile, owner, kind, details, now);
            WorldRepository::save_character(db, &character)?;
            Ok(character)
        };
    let captain = item(
        WorldKind::Character,
        Some(channel.project),
        "Captain Vega",
        "A woman in her forties, short silver hair, navy flight jacket with a mission patch",
        "Wears the mission patch on her left shoulder",
    )?;
    item(
        WorldKind::Character,
        None,
        "Orbit the cat",
        "A small grey cat with a white chest and a tiny orange space helmet",
        "",
    )?;
    let bridge = item(
        WorldKind::Place,
        Some(channel.project),
        "The bridge",
        "A narrow starship bridge with curved blue consoles and a wide window onto the stars",
        "Always lit by the consoles only",
    )?;
    let mut compass = item(
        WorldKind::Object,
        Some(channel.project),
        "Brass compass",
        "An old brass pocket compass with a cracked glass and an engraved lid",
        "",
    )?;
    compass.belongs_to = Some(captain.id);
    WorldRepository::save_character(db, &compass)?;
    WorldRepository::set_picks(
        db,
        probe.id,
        &[
            WorldPick {
                item: captain.id,
                instruction: "Only in the opening and the last scene".into(),
            },
            WorldPick {
                item: bridge.id,
                instruction: String::new(),
            },
        ],
        false,
    )?;
    let project = ProjectRepository::project(db, channel.project)?
        .ok_or_else(|| anyhow!("the space project"))?;
    let Some(folder) = project.folder else {
        return Ok(());
    };
    let id = ReferencePictureId::new();
    let file = format!("character-{id}.png");
    let world = folder.join("World");
    std::fs::create_dir_all(&world)?;
    make(
        ffmpeg,
        &[
            "-f",
            "lavfi",
            "-i",
            "color=c=0x24324a:s=600x900,drawbox=x=200:y=180:w=200:h=240:color=0xc8c8d0@1:t=fill,\
             drawbox=x=150:y=460:w=300:h=440:color=0x1f2a5a@1:t=fill",
            "-frames:v",
            "1",
        ],
        &world.join(&file),
    )?;
    WorldRepository::save_picture(
        db,
        &ReferencePicture {
            id,
            item: captain.id,
            look: Look::of(
                bardo_domain::VideoLook::from_notes(),
                Some(channel.id),
                channel.details.aesthetic_notes(),
            ),
            file,
            provenance: PictureProvenance {
                provider: Some(Provider::Gemini),
                model: "gemini-2.5-flash-image".into(),
                prompt: captain.details.appearance().to_owned(),
                generated_at: now,
                job: None,
                origin: PictureOrigin::Video,
                confirmed_at: None,
            },
            kept: true,
        },
    )?;
    pose_sheet(db, &captain, &world, ffmpeg, now)
}

/// The captain's pose sheet in one look of the catalog: the first pose in
/// use with two mouths, one more pose in use and one to review.
fn pose_sheet(
    db: &Database,
    captain: &WorldItem,
    world: &Path,
    ffmpeg: &Path,
    now: SystemTime,
) -> anyhow::Result<()> {
    let look = Look::Style(VisualStyle::InkDrawing);
    let mut sheet = PoseSheet::new(captain.id, 1, look, now);
    let pictures = [
        (PoseSlot::FIRST, true),
        (PoseSlot::mouth(PoseKey::Rest, Mouth::Small), true),
        (PoseSlot::mouth(PoseKey::Rest, Mouth::Wide), true),
        (PoseSlot::pose(PoseKey::Explain), true),
        (PoseSlot::pose(PoseKey::Point), false),
    ];
    for (number, (slot, kept)) in (1..).zip(pictures) {
        let picture = pose_picture(captain, world, ffmpeg, number, slot, kept, now)?;
        sheet.pictures.push(picture);
    }
    Ok(PoseSheetRepository::add_pose_sheet(db, &sheet)?)
}

/// One picture of the captain's sheet: a figure of boxes on a see-through
/// ground, with the arm of its pose and the mouth of its slot.
fn pose_picture(
    captain: &WorldItem,
    world: &Path,
    ffmpeg: &Path,
    number: u32,
    slot: PoseSlot,
    kept: bool,
    now: SystemTime,
) -> anyhow::Result<PosePicture> {
    let arm = match slot.pose {
        PoseKey::Explain => "x=572:y=360:w=200:h=60:color=0x1f2a5a",
        PoseKey::Point => "x=572:y=200:w=60:h=220:color=0x1f2a5a",
        _ => "x=572:y=360:w=60:h=340:color=0x1f2a5a",
    };
    let mouth = match slot.mouth {
        None => "x=402:y=290:w=60:h=8:color=0x8a3b3b",
        Some(Mouth::Small) => "x=406:y=284:w=52:h=20:color=0x5a1f1f",
        Some(Mouth::Wide) => "x=402:y=276:w=60:h=44:color=0x5a1f1f",
        Some(Mouth::Round) => "x=416:y=276:w=32:h=40:color=0x5a1f1f",
    };
    // Hair, head, body, legs, what the arm does and the mouth.
    let boxes = [
        "x=332:y=90:w=200:h=60:color=0xc8c8d0",
        "x=342:y=140:w=180:h=200:color=0xe0ac8a",
        "x=292:y=350:w=280:h=420:color=0x1f2a5a",
        "x=322:y=770:w=220:h=382:color=0x2b2f3a",
        arm,
        mouth,
    ]
    .map(|part| format!("drawbox={part}@1:t=fill:replace=1"))
    .join(",");
    let figure = format!("color=c=black@0:s=864x1152,format=rgba,{boxes}");
    let id = PosePictureId::new();
    let file = format!("pose-{id}.png");
    let path = world.join(&file);
    make(
        ffmpeg,
        &["-f", "lavfi", "-i", &figure, "-frames:v", "1"],
        &path,
    )?;
    let drawing = PoseDrawing {
        file,
        provider: Provider::Gemini,
        model: "gemini-nano-banana-3".into(),
        prompt: format!("\n{}\n", captain.details.appearance()),
        from: (slot != PoseSlot::FIRST).then_some(1),
        measure: bardo_media::pose::measure(&std::fs::read(&path)?)?,
        mouth: slot.mouth.map(|_| MouthFound {
            patch: Some(MouthPatch {
                x: 382,
                y: 260,
                width: 100,
                height: 76,
            }),
            doubtful: false,
        }),
    };
    Ok(PosePicture {
        id,
        number,
        slot,
        state: if kept {
            PoseState::Kept(drawing)
        } else {
            PoseState::Waiting(drawing)
        },
        job: None,
        at: now,
    })
}
