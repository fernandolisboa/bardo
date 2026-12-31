//! The steps Bardo itself makes: the golden videos and the texts a person
//! judges. Each has a Bardo of its own, in a folder of the run's, whose keys
//! stay in memory.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context as _, bail, ensure};
use bardo_app::{
    Bardo, BudgetConsent, ClipsAsked, PicturesConsent, Providers, Repositories, RunOrder,
};
use bardo_domain::{
    ApiKey, ChannelDraft, ClipModelRef, ContentLanguage, CostRepository, Country, EntryDraft, EntryKind, JobId,
    JobState, LearnedStyleDraft, Mark, Marks, Network, NetworkAccountDraft, PersonaDraft, PersonaId, ProductionMode, ProjectFiles, Provider,
    ProviderFailureKind, StyleInUse, TextProvider, VideoLength, VideoStyle, RISK_STATEMENT, RunAheadChoices, RunState, Stage, VideoFormat, VideoProjectId,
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
            Box::new(bardo_storage::LocalVoiceSamples::new(folder.join("samples"))),
            paths,
        );
        repositories.places.documents = Some(folder.join("documents"));
        repositories.places.home.clone_from(&folder);
        repositories.places.synced.clear();
        repositories.agent_task = Arc::new(bardo_storage::MemoryAgentTask::default());
        let costs = Arc::clone(&repositories.costs);
        let files = Arc::clone(&repositories.files);
        let mut app = Bardo::start(repositories, Providers::live(), Some("en-US")).why()?;
        app.accept_privacy_policy().why()?;
        for provider in ACCOUNTS {
            app.save_provider_key(provider, ApiKey::expose(run.key(provider)?)).why()?;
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
        let channel = app
            .create_channel(channel_draft(&brief))
            .why()?
            .id;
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
            .write_theme(self.channel, &self.brief.niche, Some(format), title, angle, first_line)
            .why()?;
        let video = self.app.approve_theme(theme.id).why()?.id;
        self.app.set_project_persona(video, Some(self.narrator)).why()?;
        self.app
            .start_dossier(video, Marks::of(&[Mark::Fact, Mark::Myth]))
            .why()?;
        let marked = [(Mark::Fact, &self.brief.facts), (Mark::Myth, &self.brief.myths)];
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
        let most = self.run.step.borrow().as_ref().map_or(0.0, |step| step.most_usd);
        let spent = self.spent()?;
        if spent > most {
            self.run
                .capture
                .stop(&format!("Bardo's own books say US$ {spent:.2} of US$ {most:.2}"));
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
            bail!("{}", stopped.unwrap_or_else(|| "the step's time is up".into()));
        }
        std::thread::sleep(Duration::from_millis(if self.run.rehearsal { 5 } else { 500 }));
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
            Kind::LimitReached | Kind::ApiCreditsUsedUp | Kind::OpenAiCreditsUsedUp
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
        if app.script(video).why()?.dossier_check.is_none_or(|check| check.current.is_none()) {
            self.job(app.check_script_dossier(video, BudgetConsent::Confirmed).why()?)?;
        }
        let check = app.script(video).why()?.dossier_check.map(|check| check.current);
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
    let video = studio.video(&brief.title, &brief.angle, &brief.first_line, VideoFormat::Short)?;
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
    app.set_style_for_video(video, VideoStyle::Own(StyleInUse {
        style: style.id,
        switches: Default::default(),
    }))
        .why()?;
    app.set_project_production(video, Some(ProductionMode::AnimatedHook)).why()?;
    let most = studio.run.step.borrow().as_ref().map_or(0.0, |step| step.most_usd);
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
        let view = app.run_ahead(video).why()?.context("the run ahead went missing")?;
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
        app.set_scene_clip_model(video, n, Some(model.clone())).why()?;
        studio.job(
            app.animate_anew(video, ClipsAsked::Scene(n), BudgetConsent::Confirmed)
                .why()?,
        )?;
        let plan = studio.plan(video)?;
        let scene = &plan.scenes()[n];
        for (name, clip) in [("kling-3.0", scene.clip()), ("kling-2.6", scene.pending_clip())] {
            if let Some(clip) = clip {
                let bytes = studio.file(video, &clip.file)?;
                studio.run.keep(&format!("hook/scene-{}-{name}.mp4", n + 1), &bytes)?;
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
    studio.job(app.make_version(video, brazil.id, BudgetConsent::Confirmed).why()?)?;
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
        studio.job(app.generate_music_prompt(video, BudgetConsent::Confirmed).why()?)?;
        let prompt = app.music_prompt(video).why()?.prompt;
        run.keep_text("long-music-prompt.txt", &format!("{prompt:#?}"))?;
        studio.job(app.write_thumbnail(video, BudgetConsent::Confirmed).why()?)?;
        studio.job(
            app.draw_thumbnail_background(video, BudgetConsent::Confirmed)
                .why()?,
        )?;
        let thumbnail = app.thumbnail(video).why()?;
        run.keep_text("long-thumbnail.txt", &format!("{:#?}", thumbnail.thumbnail))?;
        app.add_network_account(
            studio.channel,
            Network::YouTube,
            NetworkAccountDraft {
                handle: "changeworthkeeping".into(),
                ..Default::default()
            },
        )
        .why()?;
        studio.job(app.generate_metadata(video, BudgetConsent::Confirmed).why()?)?;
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
            told.push((TextProvider::Claude, format!("claude-{}", n + 1), story.clone()));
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
    let video = studio.video(&story.title, &story.angle, &story.first_line, VideoFormat::Short)?;
    studio
        .app
        .set_project_length(video, Some(VideoLength::Minute1))
        .why()?;
    studio.write_and_check(video, name)?;
    studio.narrate(video)?;
    studio.plan_scenes(video, &format!("{name}-plan"))
}
