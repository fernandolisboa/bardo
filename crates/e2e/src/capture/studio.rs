//! The steps Bardo itself makes: the golden videos and the texts a person
//! judges. Each has a Bardo of its own, in a folder of the run's, whose keys
//! stay in memory.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context as _, bail, ensure};
use bardo_app::{
    Bardo, BudgetConsent, ClipsAsked, FindRequest, MadeState, PartDraft, PicturesConsent,
    Providers, Repositories, RunOrder,
};
use bardo_domain::{
    AngleTarget, ApiKey, CaptionLanguage, CaptionTranslationRepository, ChannelDraft, ClaimKind,
    ClipModelRef, ContentLanguage, CostRepository, Country, CreditField, EntryDraft, EntryKind,
    FoundIn, GuideRendererId, Highlight, HighlightId, HighlightLength, HighlightState, JobId,
    JobState, LearnedStyleDraft, Look, LooseAudienceDraft, MakingGoal, Mark, Marks, Mouth, Network,
    NetworkAccountDraft, PartKind, PartPlace, PersonaDraft, PersonaId, PoseKey, PoseSlot,
    PoseState, ProductDraft, ProductKind, ProductOwnership, ProductionMode, ProjectFiles, Provider,
    ProviderFailureKind, RISK_STATEMENT, RunAheadChoices, RunState, SourceVideoId, Stage,
    StyleInUse, TextProvider, TranscriptionProvider, TranslationShown, VideoFormat, VideoLength,
    VideoLook, VideoProjectId, VideoStyle, VoiceChoice, VoiceTreatment, WorldItemDraft,
    WorldItemId, WorldKind, WorldPick,
};
use bardo_storage::{DataPaths, Database, MemorySecretStore};

use super::golden;
use super::run::{Refused, Run, Why as _};

/// A Bardo at work for one step.
struct Studio<'a> {
    run: &'a Run,
    app: Bardo,
    costs: Arc<dyn CostRepository>,
    files: Arc<dyn ProjectFiles>,
    translations: Arc<dyn CaptionTranslationRepository>,
    folder: PathBuf,
    began: SystemTime,
    brief: golden::Video,
    channel: bardo_domain::ChannelId,
    narrator: PersonaId,
}

/// The accounts a Bardo of the run may use. Kling's own is not one of
/// them unless the step says so: its packages are small.
const ACCOUNTS: [Provider; 6] = [
    Provider::Claude,
    Provider::OpenAi,
    Provider::Gemini,
    Provider::ElevenLabs,
    Provider::TypeSafe,
    Provider::Kling,
];

impl<'a> Studio<'a> {
    fn open(run: &'a Run, name: &str) -> anyhow::Result<Self> {
        let folder = run.work(name)?;
        ensure!(!folder.exists(), "{name} was made already");
        std::fs::create_dir_all(&folder)?;
        let folder = folder.canonicalize()?;
        let paths = DataPaths {
            database: folder.join("bardo.db"),
            projects: folder.join("projects"),
            local: folder.join("local"),
        };
        let secrets = || Box::new(MemorySecretStore::default());
        let mut repositories = Repositories::local(
            Database::open(&paths.database)?,
            secrets(),
            secrets(),
            secrets(),
            Box::new(bardo_storage::LocalExportFiles::new(folder.join("exports"))),
            Box::new(bardo_storage::LocalVoiceSamples::new(
                folder.join("samples"),
            )),
            paths,
        );
        repositories.places.documents = Some(folder.join("documents"));
        repositories.places.home.clone_from(&folder);
        repositories.places.synced.clear();
        repositories.agent_task = Arc::new(bardo_storage::MemoryAgentTask::default());
        let costs = Arc::clone(&repositories.costs);
        let files = Arc::clone(&repositories.files);
        let translations = Arc::clone(&repositories.caption_translations);
        let mut app = Bardo::start(repositories, Providers::live(), Some("en-US")).why()?;
        app.accept_privacy_policy().why()?;
        for provider in ACCOUNTS {
            app.save_provider_key(provider, ApiKey::expose(run.key(provider)?))
                .why()?;
        }
        let brief = golden::Video::read(&run.root)?;
        let voice = bardo_domain::VoiceLibrary::voices(
            &bardo_ai::ElevenLabsVoices::new(),
            run.key(Provider::ElevenLabs)?,
        )
        .why()?
        .into_iter()
        .next()
        .context("the account has no voice")?;
        let channel = app.create_channel(channel_draft(&brief)).why()?.id;
        let narrator = app
            .create_persona(PersonaDraft {
                name: "The collector".into(),
                voice: Some(voice.reference),
                tone: "Warm and curious, like a friend at a kitchen table.".into(),
                script_style: "Short sentences. One surprise at a time.".into(),
                presets: Default::default(),
                realistic_voice: false,
            })
            .why()?
            .id;
        Ok(Self {
            run,
            app,
            costs,
            files,
            translations,
            folder,
            began: SystemTime::now(),
            brief,
            channel,
            narrator,
        })
    }

    fn channel_draft(&self) -> ChannelDraft {
        channel_draft(&self.brief)
    }

    /// A video from the golden brief, its facts and myths in the dossier.
    fn video(
        &self,
        title: &str,
        angle: &str,
        first_line: &str,
        format: VideoFormat,
    ) -> anyhow::Result<VideoProjectId> {
        let theme = self
            .app
            .write_theme(
                self.channel,
                &self.brief.niche,
                Some(format),
                title,
                angle,
                first_line,
            )
            .why()?;
        let video = self.app.approve_theme(theme.id).why()?.id;
        self.app
            .set_project_persona(video, Some(self.narrator))
            .why()?;
        self.app
            .start_dossier(video, Marks::of(&[Mark::Fact, Mark::Myth]))
            .why()?;
        let marked = [
            (Mark::Fact, &self.brief.facts),
            (Mark::Myth, &self.brief.myths),
        ];
        for (mark, entry) in marked
            .into_iter()
            .flat_map(|(mark, all)| all.iter().map(move |one| (mark, one)))
        {
            self.app
                .add_dossier_entry(
                    video,
                    &EntryDraft {
                        mark,
                        kind: EntryKind::Point,
                        name: String::new(),
                        when: String::new(),
                        text: entry.says.clone(),
                        address: entry.source.clone(),
                    },
                )
                .why()?;
        }
        Ok(video)
    }

    /// What this Bardo has spent, by its own books.
    fn spent(&self) -> anyhow::Result<f64> {
        Ok(self.records()?.iter().filter_map(price).sum())
    }

    fn records(&self) -> anyhow::Result<Vec<bardo_domain::CostRecord>> {
        self.costs
            .costs_between(
                self.app.profile().id,
                self.began - Duration::from_secs(60),
                SystemTime::now() + Duration::from_secs(60),
            )
            .why()
    }

    /// Looks after the work under way: past the step's most, or out of
    /// time, everything stops.
    fn mind(&self) -> anyhow::Result<()> {
        let most = self
            .run
            .step
            .borrow()
            .as_ref()
            .map_or(0.0, |step| step.most_usd);
        let spent = self.spent()?;
        if spent > most {
            self.run.capture.stop(&format!(
                "Bardo's own books say US$ {spent:.2} of US$ {most:.2}"
            ));
        }
        let late = self
            .run
            .deadline
            .borrow()
            .is_some_and(|deadline| Instant::now() > deadline);
        let stopped = self.run.capture.stopped();
        if late || stopped.is_some() {
            for job in self.app.jobs() {
                if job.state().is_active() {
                    let _ = self.app.cancel_job(job.id());
                }
            }
            bail!(
                "{}",
                stopped.unwrap_or_else(|| "the step's time is up".into())
            );
        }
        std::thread::sleep(Duration::from_millis(if self.run.rehearsal {
            5
        } else {
            500
        }));
        Ok(())
    }

    /// Waits for a job, which must end well.
    fn job(&self, id: JobId) -> anyhow::Result<()> {
        loop {
            let job = self
                .app
                .jobs()
                .into_iter()
                .find(|job| job.id() == id)
                .context("the job went missing")?;
            match job.state() {
                JobState::Done => return Ok(()),
                state if state.is_active() => self.mind()?,
                _ => bail!(self.failure(&job)),
            }
        }
    }

    /// Posts are written for the networks a channel has an account of.
    fn join_youtube(&self) -> anyhow::Result<()> {
        let account = NetworkAccountDraft {
            handle: "changeworthkeeping".into(),
            ..Default::default()
        };
        self.app
            .add_network_account(self.channel, Network::YouTube, account)
            .why()?;
        Ok(())
    }

    /// Waits until nothing is at work: for steps that start jobs without
    /// saying which. One that failed since is the step's failure.
    fn settle(&self) -> anyhow::Result<()> {
        while self.app.jobs().iter().any(|job| job.state().is_active()) {
            self.mind()?;
        }
        match self.app.jobs().iter().find(|job| job.failure().is_some()) {
            Some(job) => Err(self.failure(job)),
            None => Ok(()),
        }
    }

    fn highlights(&self, source: SourceVideoId) -> anyhow::Result<Vec<Highlight>> {
        Ok(self.app.source_highlights(source).why()?.highlights)
    }

    fn failure(&self, job: &bardo_domain::Job) -> anyhow::Error {
        use bardo_domain::JobFailureKind as Kind;
        let Some(failure) = job.failure() else {
            return anyhow::anyhow!("{:?} was cancelled", job.kind());
        };
        if self.run.rehearsal {
            return anyhow::anyhow!("{:?}: {failure:?}", job.kind());
        }
        match failure.kind {
            Kind::KeyRejected => Refused(ProviderFailureKind::Rejected).into(),
            Kind::LimitReached
            | Kind::ApiCreditsUsedUp
            | Kind::OpenAiCreditsUsedUp
            | Kind::GeminiCreditsUsedUp => Refused(ProviderFailureKind::LimitReached).into(),
            kind => anyhow::anyhow!("{:?}: {kind:?}", job.kind()),
        }
    }

    fn plan(&self, video: VideoProjectId) -> anyhow::Result<bardo_domain::ScenePlan> {
        self.app.scenes(video).why()?.plan.context("no scene plan")
    }

    /// One of the video's files.
    fn file(&self, video: VideoProjectId, name: &str) -> anyhow::Result<Vec<u8>> {
        self.files.read(video, name).why()
    }

    fn write_and_check(&self, video: VideoProjectId, name: &str) -> anyhow::Result<()> {
        let app = &self.app;
        self.job(app.generate_script(video, BudgetConsent::Confirmed).why()?)?;
        let script = app.script(video).why()?.script.context("no script")?;
        self.run
            .keep_text(&format!("{name}-script.txt"), script.text().as_str())?;
        // Writing it may have checked it already.
        if app
            .script(video)
            .why()?
            .dossier_check
            .is_none_or(|check| check.current.is_none())
        {
            self.job(
                app.check_script_dossier(video, BudgetConsent::Confirmed)
                    .why()?,
            )?;
        }
        let check = app
            .script(video)
            .why()?
            .dossier_check
            .map(|check| check.current);
        self.run
            .keep_text(&format!("{name}-script-check.txt"), &format!("{check:#?}"))
    }

    fn narrate(&self, video: VideoProjectId) -> anyhow::Result<()> {
        self.job(
            self.app
                .generate_narration(video, PicturesConsent::Ask, BudgetConsent::Confirmed)
                .why()?,
        )
    }

    fn keep_narration(&self, video: VideoProjectId, name: &str) -> anyhow::Result<()> {
        let narration = self
            .app
            .narration(video)
            .why()?
            .narration
            .context("no narration")?;
        let sound = self.file(video, &narration.audio_file)?;
        self.run.listen(&format!("{name}.mp3"), &sound)?;
        self.run
            .keep_text(&format!("{name}.txt"), &format!("{narration:#?}"))
    }

    fn plan_scenes(&self, video: VideoProjectId, name: &str) -> anyhow::Result<()> {
        self.job(
            self.app
                .plan_scenes(video, true, BudgetConsent::Confirmed)
                .why()?,
        )?;
        self.keep_plan(video, name)
    }

    fn keep_plan(&self, video: VideoProjectId, name: &str) -> anyhow::Result<()> {
        let plan = self.plan(video)?;
        let mut text = String::new();
        for (n, scene) in plan.scenes().iter().enumerate() {
            text.push_str(&format!(
                "{}. {:.1} to {:.1} s: {}\n   {}\n",
                n + 1,
                scene.start.as_secs_f64(),
                scene.end.as_secs_f64(),
                scene.text,
                scene.prompt().as_str()
            ));
            if let Some(composition) = scene.composition() {
                text.push_str(&format!("   composed: {composition:?}\n"));
            }
        }
        self.run.keep_text(&format!("{name}.txt"), &text)?;
        self.run
            .keep_text(&format!("{name}-whole.txt"), &format!("{plan:#?}"))
    }

    fn keep_guide(&self, video: VideoProjectId, n: usize, name: &str) -> anyhow::Result<()> {
        let view = self.app.scene_guide(video, n).why()?;
        for (file, end) in [(&view.file, "mp4"), (&view.sheet, "png")] {
            if let Some(file) = file {
                self.run
                    .keep(&format!("{name}.{end}"), &std::fs::read(file)?)?;
            }
        }
        self.run
            .keep_text(&format!("{name}.txt"), &format!("{:#?}", view.guide))
    }

    fn keep_posts(&self, video: VideoProjectId, name: &str) -> anyhow::Result<()> {
        let view = self.app.export_view(video).why()?;
        let posts: Vec<_> = view
            .targets
            .iter()
            .map(|target| (target.network, &target.metadata))
            .collect();
        self.run
            .keep_text(&format!("{name}.txt"), &format!("{posts:#?}"))
    }

    /// Every file a video has, for a reviewer.
    fn keep_files(&self, video: VideoProjectId, name: &str) -> anyhow::Result<()> {
        for file in self.files.list(video).why()? {
            let bytes = self.file(video, &file)?;
            self.run.keep(&format!("{name}/{file}"), &bytes)?;
        }
        Ok(())
    }

    /// A video Bardo rendered, with its texts, what it cost and what it was
    /// made from: kept longer than the evidence.
    fn keep_video(&self, video: VideoProjectId, name: &str) -> anyhow::Result<()> {
        let exports = self.folder.join("exports");
        if exports.is_dir() {
            self.run.keep_folder(&exports, &format!("videos/{name}"))?;
        }
        let mut costs = String::new();
        for record in self.costs.project_costs(video).why()? {
            costs.push_str(&format!(
                "{:?}\t{}\t{:?}\t{:?}\n",
                record.provider, record.model, record.purpose, record.cost
            ));
        }
        self.run
            .keep_result(&format!("videos/{name}/costs.txt"), costs.as_bytes())?;
        if let Some(script) = self.app.script(video).why()?.script {
            self.run
                .keep_text(&format!("{name}-script.txt"), script.text().as_str())?;
        }
        if self.app.scenes(video).why()?.plan.is_some() {
            self.keep_plan(video, &format!("{name}-plan"))?;
        }
        self.keep_posts(video, &format!("{name}-posts"))?;
        let prompt = self.app.music_prompt(video).why()?.prompt;
        self.run
            .keep_text(&format!("{name}-music-prompt.txt"), &format!("{prompt:#?}"))
    }

    /// Puts Bardo's books of this step in the run's.
    fn close(self) -> anyhow::Result<()> {
        for record in self.records()? {
            self.run.bill_priced(
                record.provider,
                &record.model,
                record.usage,
                &format!("{:?}", record.purpose),
                price(&record),
            );
        }
        Ok(())
    }
}

fn channel_draft(brief: &golden::Video) -> ChannelDraft {
    ChannelDraft {
        name: brief.channel.clone(),
        niche: brief.niche.clone(),
        themes: vec![brief.niche.clone()],
        aesthetic_notes: "Warm macro photographs of coins, wood and paper.".into(),
        language: ContentLanguage::English,
        country: Country::UnitedStates,
        format: VideoFormat::Short,
        default_persona: None,
        clip_model: None,
        take_model: None,
        picture_model: None,
        text_model: None,
        checker: None,
        reviews: Default::default(),
        caption_style: Default::default(),
        caption_highlight: Default::default(),
        thumbnail_look: Default::default(),
        transition: Default::default(),
        motion: Default::default(),
        production: Default::default(),
        style: Default::default(),
        clip_fit: Default::default(),
        stretch_limit: Default::default(),
        clip_drafts: false,
        research_depth: None,
        finish: bardo_domain::Finish::None,
        graphics: None,
        propose_composed: None,
        propose_custom: None,
    }
}

fn price(record: &bardo_domain::CostRecord) -> Option<f64> {
    match record.cost {
        bardo_domain::Cost::Unpriced => None,
        cost => cost.amount().to_string().parse().ok(),
    }
}

/// The golden video, from its brief to its export, by a run ahead; then its
/// hook once more on Kling 2.6, and its narration in Portuguese.
pub fn golden_video(run: &Run) -> anyhow::Result<()> {
    at_work(run, "golden-video", |studio| {
        let video = make_golden(studio)?;
        // The video is whole before anything else is paid for.
        hook_again(studio, video)?;
        in_portuguese(studio, video)
    })
}

/// Opens a Bardo, does `work` in it, and keeps its books whatever came of
/// the work.
fn at_work(
    run: &Run,
    name: &str,
    work: impl FnOnce(&mut Studio<'_>) -> anyhow::Result<()>,
) -> anyhow::Result<()> {
    let mut studio = Studio::open(run, name)?;
    let made = work(&mut studio);
    studio.close()?;
    made
}

fn make_golden(studio: &Studio<'_>) -> anyhow::Result<VideoProjectId> {
    let app = &studio.app;
    let brief = &studio.brief;
    let video = studio.video(
        &brief.title,
        &brief.angle,
        &brief.first_line,
        VideoFormat::Short,
    )?;
    let style = app
        .create_learned_style(
            None,
            LearnedStyleDraft {
                name: brief.style.name.clone(),
                render_line: brief.style.render_line.clone(),
                sections: brief.style.sections.clone(),
            },
        )
        .why()?;
    app.set_style_for_video(
        video,
        VideoStyle::Own(StyleInUse {
            style: style.id,
            switches: Default::default(),
        }),
    )
    .why()?;
    app.set_project_production(video, Some(ProductionMode::AnimatedHook))
        .why()?;
    let most = studio
        .run
        .step
        .borrow()
        .as_ref()
        .map_or(0.0, |step| step.most_usd);
    app.start_run_ahead(
        video,
        &RunOrder {
            choices: RunAheadChoices {
                last: Stage::Publish,
                halt_on_flags: false,
                ..RunAheadChoices::default()
            },
            // What comes after it is about a dollar.
            cap: Some(format!("{:.2}", most - 1.2)),
            accepted: Some(RISK_STATEMENT),
            post_to: Vec::new(),
            posting_accepted: None,
        },
    )
    .why()?;
    let ended = loop {
        app.advance_runs_ahead();
        if let Some(check) = app.take_run_check() {
            app.run_checked(check.video, check.checks.run());
        }
        let view = app
            .run_ahead(video)
            .why()?
            .context("the run ahead went missing")?;
        match view.run.state {
            RunState::Going => studio.mind()?,
            RunState::Reached => break Ok(()),
            RunState::Halted(halt) => {
                let failed = app
                    .jobs()
                    .into_iter()
                    .filter(|job| job.run_ahead().is_some())
                    .find(|job| job.failure().is_some());
                break Err(match failed {
                    Some(job) => studio.failure(&job).context(format!("{:?}", halt.at)),
                    None => anyhow::anyhow!("the run ahead stopped: {halt:?}"),
                });
            }
        }
    };
    // What it made up to there is paid for.
    studio.keep_video(video, "golden-video")?;
    ended?;
    Ok(video)
}

/// The hook's pictures and motion once more on Kling 2.6 (#862): the
/// current clips stay, the new ones wait for a review nobody gives.
fn hook_again(studio: &Studio<'_>, video: VideoProjectId) -> anyhow::Result<()> {
    let app = &studio.app;
    let model = ClipModelRef::new(Provider::Kling, "kling-2.6/720p").why()?;
    let hook: Vec<usize> = studio
        .plan(video)?
        .scenes()
        .iter()
        .enumerate()
        .filter(|(_, scene)| scene.clip().is_some())
        .map(|(n, _)| n)
        .take(4)
        .collect();
    ensure!(!hook.is_empty(), "the golden video has no hook");
    for n in hook {
        app.set_scene_clip_model(video, n, Some(model.clone()))
            .why()?;
        studio.job(
            app.animate_anew(video, ClipsAsked::Scene(n), BudgetConsent::Confirmed)
                .why()?,
        )?;
        let plan = studio.plan(video)?;
        let scene = &plan.scenes()[n];
        for (name, clip) in [
            ("kling-3.0", scene.clip()),
            ("kling-2.6", scene.pending_clip()),
        ] {
            if let Some(clip) = clip {
                let bytes = studio.file(video, &clip.file)?;
                studio
                    .run
                    .keep(&format!("hook/scene-{}-{name}.mp4", n + 1), &bytes)?;
            }
        }
    }
    Ok(())
}

/// The same video for a Brazilian channel, up to its narration.
fn in_portuguese(studio: &Studio<'_>, video: VideoProjectId) -> anyhow::Result<()> {
    let app = &studio.app;
    let brazil = app
        .create_channel(ChannelDraft {
            name: "Troco Raro".into(),
            language: ContentLanguage::Portuguese,
            country: Country::Brazil,
            default_persona: Some(studio.narrator),
            ..studio.channel_draft()
        })
        .why()?;
    studio.job(
        app.make_version(video, brazil.id, BudgetConsent::Confirmed)
            .why()?,
    )?;
    let made = app
        .versions(video)
        .why()?
        .made
        .pop()
        .context("the version went missing")?
        .project
        .id;
    app.set_project_persona(made, Some(studio.narrator)).why()?;
    studio.narrate(made)?;
    studio.keep_narration(made, "golden-video-pt-BR")
}

/// Ideas and their ranking, then a video of ten minutes with all that only a
/// long one asks for.
pub fn long_video(run: &Run) -> anyhow::Result<()> {
    at_work(run, "long-video", |studio| {
        let app = &studio.app;
        let brief = &studio.brief;
        studio.job(
            app.suggest_themes(
                studio.channel,
                &brief.niche,
                Some(VideoFormat::Short),
                BudgetConsent::Confirmed,
            )
            .why()?,
        )?;
        let ideas = app
            .themes(studio.channel, Some(&brief.niche), Some(VideoFormat::Short))
            .why()?;
        run.keep_text("ideas.txt", &format!("{:#?}", ideas.themes))?;

        let video = studio.video(
            &brief.long_title,
            &brief.long_angle,
            &brief.first_line,
            VideoFormat::Long,
        )?;
        studio.write_and_check(video, "long")?;
        studio.narrate(video)?;
        studio.keep_narration(video, "long-narration")?;
        studio.plan_scenes(video, "long-plan")?;
        studio.job(
            app.generate_music_prompt(video, BudgetConsent::Confirmed)
                .why()?,
        )?;
        let prompt = app.music_prompt(video).why()?.prompt;
        run.keep_text("long-music-prompt.txt", &format!("{prompt:#?}"))?;
        studio.job(app.write_thumbnail(video, BudgetConsent::Confirmed).why()?)?;
        studio.job(
            app.draw_thumbnail_background(video, BudgetConsent::Confirmed)
                .why()?,
        )?;
        let thumbnail = app.thumbnail(video).why()?;
        run.keep_text("long-thumbnail.txt", &format!("{:#?}", thumbnail.thumbnail))?;
        studio.join_youtube()?;
        studio.job(
            app.generate_metadata(video, BudgetConsent::Confirmed)
                .why()?,
        )?;
        studio.keep_posts(video, "long-posts")?;
        // Last: it is the dearest, and nothing waits for it.
        studio.job(
            app.generate_music(video, Provider::ElevenLabs, BudgetConsent::Confirmed)
                .why()?,
        )?;
        studio.keep_files(video, "long-files")
    })
}

/// One-minute stories by each text provider: a script held to the dossier,
/// and its scene plan, which may propose composed scenes (#474).
pub fn plans(run: &Run) -> anyhow::Result<()> {
    at_work(run, "plans", |studio| {
        let brief = &studio.brief;
        let golden = golden::Story {
            title: brief.title.clone(),
            angle: brief.angle.clone(),
            first_line: brief.first_line.clone(),
        };
        let mut told = vec![
            (TextProvider::OpenAi, "openai".to_owned(), golden.clone()),
            (TextProvider::Google, "google".to_owned(), golden),
        ];
        for (n, story) in brief.stories.iter().enumerate() {
            told.push((
                TextProvider::Claude,
                format!("claude-{}", n + 1),
                story.clone(),
            ));
        }
        let mut failed = None;
        for (provider, name, story) in told {
            // One provider's refusal says nothing of the next.
            if let Err(error) = plan_by(studio, provider, &name, &story) {
                if run.capture.stopped().is_some() {
                    return Err(error);
                }
                run.note(&format!("{name}: {error:#}"));
                failed = failed.or(Some(error.context(name)));
            }
        }
        failed.map_or(Ok(()), Err)
    })
}

fn plan_by(
    studio: &mut Studio<'_>,
    provider: TextProvider,
    name: &str,
    story: &golden::Story,
) -> anyhow::Result<()> {
    studio.app.set_text_provider(provider).why()?;
    let video = studio.video(
        &story.title,
        &story.angle,
        &story.first_line,
        VideoFormat::Short,
    )?;
    studio
        .app
        .set_project_length(video, Some(VideoLength::Minute1))
        .why()?;
    studio.write_and_check(video, name)?;
    studio.narrate(video)?;
    studio.plan_scenes(video, &format!("{name}-plan"))
}

/// A character of the run's own: made up, and drawn before anything else.
fn character(
    studio: &Studio<'_>,
    name: &str,
    appearance: &str,
    look: &Look,
    portrait: bool,
) -> anyhow::Result<WorldItemId> {
    let app = &studio.app;
    let id = app
        .create_world_item(
            None,
            WorldKind::Character,
            WorldItemDraft {
                name: name.into(),
                appearance: appearance.into(),
                always: String::new(),
                never: "Text, logos.".into(),
            },
        )
        .why()?
        .id;
    if portrait {
        studio.job(
            app.draw_world_picture(id, look.clone(), BudgetConsent::Confirmed)
                .why()?,
        )?;
        let cards = app.world(None, false).why()?;
        let drawn = cards
            .iter()
            .find(|card| card.character.id == id)
            .and_then(|card| card.pictures.first())
            .context("no portrait came")?;
        studio.run.keep(
            &format!("{name}-portrait.png"),
            &std::fs::read(&drawn.path)?,
        )?;
        if !drawn.picture.kept {
            app.keep_world_picture(id, drawn.picture.id).why()?;
        }
    }
    Ok(id)
}

/// Draws `slots` of the character's sheet and keeps each.
fn pose(
    studio: &Studio<'_>,
    character: WorldItemId,
    name: &str,
    look: &Look,
    slots: &[PoseSlot],
) -> anyhow::Result<()> {
    let app = &studio.app;
    let step = app.pose_step(character, look, slots, false).why()?;
    studio.run.note(&format!(
        "{name}: {} poses, estimated {:?}",
        slots.len(),
        step.estimate
    ));
    studio.job(
        app.draw_poses(character, look, slots, false, BudgetConsent::Confirmed)
            .why()?,
    )?;
    let item = app
        .world(None, false)
        .why()?
        .into_iter()
        .find(|card| card.character.id == character)
        .context("the character went missing")?
        .character;
    for sheet in app.pose_sheets(character).why()? {
        for picture in &sheet.pictures {
            if !slots.contains(&picture.slot) {
                continue;
            }
            match app.pose_picture_path(&item, picture) {
                Some(path) => studio.run.keep(
                    &format!("poses/{name}-{}.png", picture.number),
                    &std::fs::read(path)?,
                )?,
                None => studio.run.note(&format!("{name}: {:?}", picture.state)),
            }
            if matches!(picture.state, PoseState::Waiting(_)) {
                app.keep_pose(character, sheet.id, picture.id).why()?;
            }
        }
    }
    Ok(())
}

/// The names of the two, which a plan must use.
pub const PEOPLE: [&str; 2] = ["The keeper", "The nephew"];
const KEEPER: &str = "A woman of about sixty with short grey curls, round glasses and a mustard \
     cardigan over a white shirt.";
const NEPHEW: &str = "A man of about twenty-five with a shaved head, a short beard and a green \
     canvas jacket.";

/// Pose sheets, the plans that may stand a character, three-view sheets and
/// motion guides: all from two made-up people.
pub fn characters(run: &Run) -> anyhow::Result<()> {
    at_work(run, "characters", |studio| {
        let look = Look::of(
            VideoLook::from_notes(),
            Some(studio.channel),
            &studio.channel_draft().aesthetic_notes,
        );
        let keeper = character(studio, PEOPLE[0], KEEPER, &look, true)?;
        pose(studio, keeper, "keeper", &look, &[PoseSlot::FIRST])?;
        let poses: Vec<PoseSlot> = [PoseKey::Explain, PoseKey::Point, PoseKey::Think]
            .into_iter()
            .map(PoseSlot::pose)
            .collect();
        pose(studio, keeper, "keeper", &look, &poses)?;
        // Each from its pose; thinking stays silent.
        let mouths: Vec<PoseSlot> = PoseKey::SPEAKING
            .into_iter()
            .flat_map(|key| [Mouth::Small, Mouth::Wide].map(|mouth| PoseSlot::mouth(key, mouth)))
            .collect();
        pose(studio, keeper, "keeper", &look, &mouths)?;
        let undrawn = character(studio, "The undrawn", KEEPER, &look, false)?;
        pose(
            studio,
            undrawn,
            "keeper-without-portrait",
            &look,
            &[PoseSlot::FIRST],
        )?;
        let nephew = character(studio, PEOPLE[1], NEPHEW, &look, true)?;

        let story = studio.brief.stories[0].clone();
        let video = character_video(studio, &story, &[keeper, nephew])?;
        studio.plan_scenes(video, "claude-en-plan")?;
        // Its pictures bring the portraits the three views are drawn from.
        guides(studio, video)?;
        three_views(studio, video)?;

        for (provider, name) in [
            (TextProvider::OpenAi, "openai-en-plan"),
            (TextProvider::Google, "google-en-plan"),
        ] {
            studio.app.set_text_provider(provider).why()?;
            studio.plan_scenes(video, name)?;
        }
        studio.app.set_text_provider(TextProvider::Claude).why()?;

        let brazil = studio
            .app
            .create_channel(ChannelDraft {
                name: "Troco Raro".into(),
                language: ContentLanguage::Portuguese,
                country: Country::Brazil,
                ..studio.channel_draft()
            })
            .why()?;
        studio.channel = brazil.id;
        let video = character_video(studio, &story, &[keeper])?;
        studio.plan_scenes(video, "claude-pt-BR-plan")
    })
}

/// A one-minute video, narrated, in which `people` appear.
fn character_video(
    studio: &Studio<'_>,
    story: &golden::Story,
    people: &[WorldItemId],
) -> anyhow::Result<VideoProjectId> {
    let app = &studio.app;
    let video = studio.video(
        &story.title,
        &story.angle,
        &story.first_line,
        VideoFormat::Short,
    )?;
    app.set_project_length(video, Some(VideoLength::Minute1))
        .why()?;
    let picks = people
        .iter()
        .map(|item| WorldPick {
            item: *item,
            instruction: String::new(),
        })
        .collect();
    app.set_who_appears(video, picks).why()?;
    studio.job(app.generate_script(video, BudgetConsent::Confirmed).why()?)?;
    studio.narrate(video)?;
    Ok(video)
}

/// The front, the back and the face of the cast, from their portraits.
fn three_views(studio: &Studio<'_>, video: VideoProjectId) -> anyhow::Result<()> {
    let mut drawn = 0;
    for n in 0..studio.plan(video)?.cast().len() {
        if drawn == 2 || !studio.plan(video)?.cast()[n].takes_sheet() {
            continue;
        }
        studio.job(
            studio
                .app
                .draw_cast_sheet(video, n, BudgetConsent::Confirmed)
                .why()?,
        )?;
        let plan = studio.plan(video)?;
        let sheet = plan.cast()[n].sheet().context("no sheet came")?;
        studio.run.keep(
            &format!("three-views-{}.png", n + 1),
            &studio.file(video, &sheet.file)?,
        )?;
        drawn += 1;
    }
    ensure!(
        drawn > 0,
        "nobody of the plan's cast has a portrait to turn around"
    );
    Ok(())
}

/// A motion guide written, checked by eye and changed by Claude, and one by
/// Google.
fn guides(studio: &mut Studio<'_>, video: VideoProjectId) -> anyhow::Result<()> {
    let model = ClipModelRef::new(Provider::HiggsfieldPlan, "seedance_2_5/1080p").why()?;
    let scenes = studio.plan(video)?.scenes().len();
    ensure!(scenes > 1, "the plan has one scene alone");
    // Only a model of a Higgsfield plan takes a guide: nobody is signed in
    // to one, and no clip is asked for.
    for n in 0..2 {
        studio.job(
            studio
                .app
                .regenerate_scene_image(video, n, BudgetConsent::Confirmed)
                .why()?,
        )?;
        studio
            .app
            .set_scene_clip_model(video, n, Some(model.clone()))
            .why()?;
    }
    let make = |app: &Bardo, n| {
        app.make_scene_guide(video, n, GuideRendererId::Rust, BudgetConsent::Confirmed)
            .why()
    };
    studio.job(make(&studio.app, 0)?)?;
    studio.keep_guide(video, 0, "guide-claude")?;
    studio.job(
        studio
            .app
            .change_scene_guide(
                video,
                0,
                "Slower, and end closer to the coin.",
                BudgetConsent::Confirmed,
            )
            .why()?,
    )?;
    studio.keep_guide(video, 0, "guide-claude-changed")?;
    studio.app.set_text_provider(TextProvider::Google).why()?;
    studio.job(make(&studio.app, 1)?)?;
    studio.keep_guide(video, 1, "guide-google")?;
    studio.app.set_text_provider(TextProvider::Claude).why()
}

/// An ad of a made-up product, from its angles to its scenes, with a
/// backdrop drawn; and the picture of a product that is still an idea.
pub fn ad(run: &Run) -> anyhow::Result<()> {
    at_work(run, "ad", |studio| {
        let app = &studio.app;
        let product = |name: &str, kind, description: &str| ProductDraft {
            name: name.into(),
            kind,
            description: description.into(),
            audience: "People who find old coins at home and wonder what they are worth.".into(),
            facts: "Lists 120 coins people still find in change.\nWorks without the internet."
                .into(),
            offer: "US$ 4, paid once.".into(),
            link: "https://example.com/coin-checklist".into(),
            call_to_action: "Get the checklist.".into(),
            ownership: ProductOwnership::Mine,
            must_say: String::new(),
            never_say: "That a coin is worth a sum for certain.".into(),
        };
        let checklist = app
            .create_product_in(
                None,
                product(
                    "Pocket Coin Checklist",
                    ProductKind::Digital,
                    "A checklist for the phone that tells you which coins to look at twice.",
                ),
            )
            .why()?
            .id;
        app.start_product_sheet(checklist).why()?;
        // Its facts are claims already.
        app.add_claim(checklist, "Costs US$ 4, paid once.", ClaimKind::Offer)
            .why()?;
        let audience = app
            .create_audience(
                checklist,
                &LooseAudienceDraft {
                    name: "Attic finders".into(),
                    who: "Adults who are clearing out a relative's house.".into(),
                    language: ContentLanguage::English,
                    country: Country::UnitedStates,
                    narrator: Some(studio.narrator),
                },
            )
            .why()?;
        let target = AngleTarget::Audience(audience.id);
        studio.job(
            app.suggest_ad_angles(checklist, target, BudgetConsent::Confirmed)
                .why()?,
        )?;
        let angles = app.ad_angles(checklist, Some(target)).why()?.angles;
        run.keep_text("angles.txt", &format!("{angles:#?}"))?;
        let angle = angles.first().context("no angle came")?.angle.id;
        let video = app.approve_loose_ad_angle(angle, None).why()?.id;
        app.confirm_brief(video).why()?;
        studio.job(app.generate_script(video, BudgetConsent::Confirmed).why()?)?;
        let view = app.script(video).why()?;
        let script = view.script.context("no script")?;
        run.keep_text("ad-script.txt", script.text().as_str())?;
        run.keep_text("ad-claims.txt", &format!("{:#?}", view.claims))?;
        studio.narrate(video)?;
        studio.keep_narration(video, "ad-narration")?;
        studio.plan_scenes(video, "ad-plan")?;
        studio.job(
            app.draw_shot_backdrop(video, BudgetConsent::Confirmed)
                .why()?,
        )?;
        studio.keep_files(video, "ad-files")?;

        let idea = app
            .create_product_in(
                None,
                product(
                    "Coin tray with a hidden magnet",
                    ProductKind::Idea,
                    "A small wooden tray whose magnet holds a steel cent and lets a copper one go.",
                ),
            )
            .why()?
            .id;
        studio.job(
            app.draw_product_concept(idea, BudgetConsent::Confirmed)
                .why()?,
        )?;
        let concept = app.product_concept(idea).why()?;
        run.keep_text("concept.txt", &format!("{concept:#?}"))
    })
}

/// The interview of `e2e/qa/golden-highlights.toml`, with its credit.
fn interview_source(studio: &mut Studio<'_>) -> anyhow::Result<SourceVideoId> {
    let brief = golden::Highlights::read(&studio.run.root)?;
    let mut form = studio.app.new_source_video();
    let file = studio
        .app
        .source_worker()
        .inspect(&studio.run.interview()?)
        .why()?;
    form.set_file(file);
    form.type_credit(CreditField::Author, &brief.author);
    form.type_credit(CreditField::Title, &brief.title);
    form.type_credit(CreditField::Address, &brief.page);
    form.channel = Some(studio.channel);
    studio.app.save_source_video(&form).why()
}

/// Finds highlights in the source; the new ones, best first.
fn find(
    studio: &Studio<'_>,
    source: SourceVideoId,
    found_in: FoundIn,
    name: &str,
) -> anyhow::Result<Vec<Highlight>> {
    let before: Vec<HighlightId> = studio
        .highlights(source)?
        .iter()
        .map(|one| one.id)
        .collect();
    let request = FindRequest {
        found_in,
        count: Some(5),
        length: HighlightLength::between(Duration::from_secs(20), Duration::from_secs(60)).why()?,
        looking_for: String::new(),
    };
    studio.job(
        studio
            .app
            .find_highlights(source, &request, BudgetConsent::Confirmed)
            .why()?,
    )?;
    let mut found = studio.highlights(source)?;
    found.retain(|one| !before.contains(&one.id));
    studio
        .run
        .keep_text(&format!("{name}.txt"), &format!("{found:#?}"))?;
    ensure!(!found.is_empty(), "{name}: nothing was found");
    Ok(found)
}

/// Goes on with the batches until none has a step due.
fn batches(studio: &Studio<'_>, source: SourceVideoId) -> anyhow::Result<()> {
    let app = &studio.app;
    loop {
        if let Some(review) = app.advance_batches(false) {
            let found = review.checks().run();
            app.batch_reviewed(review, found);
        }
        let made = app.made_videos(source).why()?;
        if let Some(halted) = made
            .iter()
            .find(|one| matches!(one.state, MadeState::Halted(_)))
        {
            if let Some(job) = app.jobs().into_iter().find(|job| job.failure().is_some()) {
                return Err(studio.failure(&job));
            }
            bail!("a highlight stopped: {:?}", halted.state);
        }
        if !app.batches_go_on() {
            return Ok(());
        }
        studio.mind()?;
    }
}

/// The golden highlights: the interview read, its moments found and ranked,
/// three made videos with their posts; then one of them cleaned, in
/// another voice, dubbed, and opened by a narrator, over a soundtrack.
pub fn golden_highlights(run: &Run) -> anyhow::Result<()> {
    at_work(run, "golden-highlights", |studio| {
        let make = golden::Highlights::read(&run.root)?.make;
        let source = interview_source(studio)?;
        studio.job(
            studio
                .app
                .read_source(source, BudgetConsent::Confirmed)
                .why()?,
        )?;
        let app = &studio.app;
        let read = app.source_transcript(source).why()?;
        run.keep_text("transcript-elevenlabs.txt", &format!("{read:#?}"))?;
        let found = find(studio, source, FoundIn::Speech, "found-by-claude")?;
        for (n, one) in found.iter().enumerate() {
            let state = if n < make {
                HighlightState::Kept
            } else {
                HighlightState::Discarded
            };
            app.decide_highlight(one.id, state).why()?;
        }
        let mut batch = app.batch_options(source).why()?;
        batch.goal = MakingGoal::Posts;
        app.start_batch(source, &batch, true, BudgetConsent::Confirmed)
            .why()?;
        let made = batches(studio, source);
        let videos: Vec<VideoProjectId> = app
            .made_videos(source)
            .why()?
            .iter()
            .map(|one| one.project)
            .collect();
        for (n, video) in videos.iter().enumerate() {
            studio.keep_files(*video, &format!("highlight-{}", n + 1))?;
            studio.keep_posts(*video, &format!("highlight-{}-posts", n + 1))?;
        }
        made?;
        let video = *videos.first().context("no highlight was made")?;

        let (job, _) = app
            .compose_soundtrack(
                None,
                "Quiet, curious synth pads with a slow pulse, room for speech, no melody up front.",
                Provider::ElevenLabs,
                app.highlight_soundtrack_length(video).why()?,
                BudgetConsent::Confirmed,
            )
            .why()?;
        studio.job(job)?;
        for (treatment, name) in [
            (VoiceTreatment::Clean, "cleaned"),
            (VoiceTreatment::Change, "changed"),
            (VoiceTreatment::Dub, "dubbed"),
        ] {
            let choice = VoiceChoice {
                treatment,
                narrator: (treatment == VoiceTreatment::Change).then_some(studio.narrator),
                speaker: None,
                language: ContentLanguage::Portuguese,
            };
            app.treat_voice(video, &choice, BudgetConsent::Confirmed)
                .why()?;
            studio.settle()?;
            run.note(&format!("the first highlight was {name}"));
        }
        let part = PartDraft {
            kind: PartKind::Context,
            narrator: Some(studio.narrator),
        };
        app.write_part(video, PartPlace::Opening, part, BudgetConsent::Confirmed)
            .why()?;
        studio.settle()?;
        app.read_part(video, PartPlace::Opening, BudgetConsent::Confirmed)
            .why()?;
        studio.settle()?;
        run.keep_text(
            "opening.txt",
            &format!("{:#?}", app.highlight_parts(video).why()?),
        )?;
        translate(studio, video, "captions-claude")?;
        studio.keep_files(video, "highlight-1-after")
    })
}

fn translate(studio: &Studio<'_>, video: VideoProjectId, name: &str) -> anyhow::Result<()> {
    let app = &studio.app;
    app.set_caption_language(
        video,
        CaptionLanguage {
            shown: TranslationShown::Under,
            language: ContentLanguage::Spanish,
        },
    )
    .why()?;
    app.translate_captions(video, BudgetConsent::Confirmed)
        .why()?;
    studio.settle()?;
    let made = studio
        .translations
        .caption_translations(video, ContentLanguage::Spanish)
        .why()?;
    studio
        .run
        .keep_text(&format!("{name}.txt"), &format!("{made:#?}"))
}

/// The same requests by OpenAI and by Google: the interview heard by
/// Gemini, moments of what is said by both and of what is seen by Gemini, and of
/// each provider's first the posts, an opening and translated captions.
pub fn highlights_elsewhere(run: &Run) -> anyhow::Result<()> {
    at_work(run, "highlights-elsewhere", |studio| {
        studio
            .app
            .set_transcription_provider(TranscriptionProvider::Google)
            .why()?;
        studio.join_youtube()?;
        let source = interview_source(studio)?;
        studio.job(
            studio
                .app
                .read_source(source, BudgetConsent::Confirmed)
                .why()?,
        )?;
        let read = studio.app.source_transcript(source).why()?;
        run.keep_text("transcript-google.txt", &format!("{read:#?}"))?;
        let mut failed = None;
        for (text, name) in [
            (TextProvider::Google, "google"),
            (TextProvider::OpenAi, "openai"),
        ] {
            studio.app.set_text_provider(text).why()?;
            // One provider's refusal says nothing of the other.
            if let Err(error) = elsewhere(studio, source, name) {
                if run.capture.stopped().is_some() {
                    return Err(error);
                }
                run.note(&format!("{name}: {error:#}"));
                failed = failed.or(Some(error.context(name)));
            }
        }
        failed.map_or(Ok(()), Err)
    })
}

fn elsewhere(studio: &Studio<'_>, source: SourceVideoId, name: &str) -> anyhow::Result<()> {
    let app = &studio.app;
    let found = find(studio, source, FoundIn::Speech, &format!("found-by-{name}"))?;
    let first = found[0].id;
    app.decide_highlight(first, HighlightState::Kept).why()?;
    let video = app
        .make_highlight(first, true, BudgetConsent::Confirmed)
        .why()?;
    studio.settle()?;
    studio.job(
        app.generate_metadata(video, BudgetConsent::Confirmed)
            .why()?,
    )?;
    studio.keep_posts(video, &format!("posts-{name}"))?;
    let part = PartDraft {
        kind: PartKind::Question,
        narrator: Some(studio.narrator),
    };
    app.write_part(video, PartPlace::Closing, part, BudgetConsent::Confirmed)
        .why()?;
    studio.settle()?;
    studio.run.keep_text(
        &format!("closing-{name}.txt"),
        &format!("{:#?}", app.highlight_parts(video).why()?),
    )?;
    translate(studio, video, &format!("captions-{name}"))?;
    // Bardo watches a source's file with Gemini, whoever writes.
    if name == "google" {
        find(studio, source, FoundIn::Picture, "seen-by-google")?;
    }
    Ok(())
}
