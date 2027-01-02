//! What the journeys of the editor and the render (#536) need beside the
//! showcase, one command each: `bardo-e2e stage <name>`. Everything is made
//! here with the bundled ffmpeg, and nothing is asked of a provider.
//!
//! The pictures tell what they are without a word on them: a still has as
//! many white squares as its scene's number, and a film to keep in sync
//! flashes and claps together at every full second.

use super::*;
use bardo_app::LooseVideoDraft;
use bardo_domain::{
    AdRepository, AdTexts, ConnectedIdentity, ConnectionStatus, NetworkConnection,
    NetworkConnectionRepository, PostRetention, RetentionCurve, RetentionPoint, Share,
};

/// What the stages work with.
struct Stage<'a> {
    bardo: &'a mut Bardo,
    db: Database,
    ffmpeg: std::path::PathBuf,
    templates: Templates,
    /// The showcase's channel in English, with a YouTube, a TikTok, a Reels
    /// and an X account.
    space: Channel,
    now: SystemTime,
    /// The styles the next pictures are drawn in, one a scene; with fewer
    /// than the scenes, the last ones in none.
    styles: Vec<VisualStyle>,
}

/// What a scene shows.
enum Shows {
    Still,
    /// A clip of so many seconds, made from its still.
    Clip(u32),
    /// Neither a picture nor a clip.
    Nothing,
}

/// Makes what `name` says, in a Bardo with the showcase.
pub fn stage(bardo: &mut Bardo, paths: &DataPaths, name: &str) -> anyhow::Result<Value> {
    let db = Database::open(&paths.database)?;
    let profile = bardo.profile().id;
    let kept = |kind| -> anyhow::Result<TemplateVersion> {
        db.template_versions(profile, None, kind)?
            .into_iter()
            .next()
            .ok_or_else(|| anyhow!("no {kind:?} template: run seed-showcase first"))
    };
    let templates = Templates {
        script: kept(TemplateKind::Script)?,
        image: kept(TemplateKind::ImagePrompt)?,
        music: kept(TemplateKind::MusicPrompt)?,
        metadata: kept(TemplateKind::Metadata)?,
    };
    let space = bardo
        .channels()?
        .into_iter()
        .find(|channel| channel.details.name() == "Space Archives")
        .ok_or_else(|| anyhow!("no Space Archives: run seed-showcase first"))?;
    let ffmpeg = bardo_media::ffmpeg::Ffmpeg::locate()
        .map_err(|error| anyhow!("the bundled ffmpeg: {error:?}"))?
        .ffmpeg_path()
        .to_path_buf();
    let mut stage = Stage {
        bardo,
        db,
        ffmpeg,
        templates,
        space,
        now: SystemTime::now(),
        styles: Vec::new(),
    };
    match name {
        "clips" => stage.clips(),
        "pacing" => stage.pacing(),
        "hours" => stage.hours(),
        "scored" => stage.scored(),
        "depth" => stage.depth(),
        "excerpts" => stage.excerpts(),
        "map" => stage.map(),
        "films" => stage.films(),
        "sync" => stage.sync(),
        "walker" => stage.walker(),
        "camera" => stage.camera(),
        "ad" => stage.ad(),
        "speaker" => stage.speaker(),
        "ahead" => stage.ahead(),
        "opening" => stage.opening(),
        _ => bail!("no stage {name}"),
    }
}

/// A spare picture: a dark ground in the colour of scene `n`, with `n`
/// white squares in a row and a large frame to see a move by.
fn still(n: usize, size: &str) -> String {
    const COLORS: [&str; 8] = [
        "0x1d3557", "0x7a2e1f", "0x1f4d3a", "0x3a2a5c", "0x5c4a1f", "0x274c5e", "0x5e2748",
        "0x33482a",
    ];
    let squares = (0..n.min(12))
        .map(|k| {
            format!(
                ",drawbox=x=iw*{}/16+iw/8:y=ih/5:w=iw/40:h=iw/40:color=white@1:t=fill",
                k % 12
            )
        })
        .collect::<String>();
    format!(
        "gradients=s={size}:c0={}:c1=0x101418:x0=0:y0=0:x1=1280:y1=720:d=1,\
         drawbox=x=iw/4:y=ih/3:w=iw/2:h=ih/3:color=0xd8c8a0@1:t=6{squares}",
        COLORS[(n.max(1) - 1) % COLORS.len()]
    )
}

/// A drawn room of depth: a floor that runs to the horizon under the sky,
/// and a pillar near, one farther and one far, in the `n`th's light.
fn columns(n: usize) -> String {
    let sky = [
        [90, 120, 165],
        [150, 95, 80],
        [70, 120, 105],
        [110, 90, 150],
    ][(n.max(1) - 1) % 4];
    let plane = |light: u32| {
        format!(
            "if(lt(Y,0.42*H),{light}+60*Y/(0.42*H),\
             if(mod(floor((X/W-0.5)*6/((Y/H-0.42)+0.02)+100)+floor(1.6/((Y/H-0.42)+0.02)),2),70,135)\
             *min(1,0.35+2*(Y/H-0.42)))"
        )
    };
    let pillars: String = [
        (0.60, 0.34, 0.02, 0.13, "0x8a8072"),
        (0.44, 0.27, 0.045, 0.30, "0xa08f76"),
        (0.12, 0.02, 0.14, 0.94, "0xc2a67c"),
        (0.23, 0.02, 0.03, 0.94, "0x7d6748"),
    ]
    .iter()
    .map(|(x, y, w, h, color)| {
        format!(",drawbox=x=iw*{x}:y=ih*{y}:w=iw*{w}:h=ih*{h}:color={color}@1:t=fill")
    })
    .collect();
    format!(
        "color=c=black:s=1280x720:d=1,format=rgb24,geq=r='{}':g='{}':b='{}'{pillars}",
        plane(sky[0]),
        plane(sky[1]),
        plane(sky[2])
    )
}

/// A film that flashes white and claps together at every full second, for
/// `seconds`: what shows a cut out of sync by a frame.
fn flash_and_clap(seconds: u32, size: &str, rate: u32) -> [String; 2] {
    [
        format!(
            "testsrc2=s={size}:r={rate}:d={seconds},\
             drawbox=x=0:y=0:w=iw:h=ih/3:color=black@1:t=fill,\
             drawbox=x=0:y=0:w=iw:h=ih/3:color=white@1:t=fill:enable='lt(mod(t,1),{})'",
            1.5 / f64::from(rate)
        ),
        format!(
            "aevalsrc='0.7*sin(2*PI*1000*t)*lt(mod(t,1),0.05)+0.02*sin(2*PI*150*t)':s=48000:d={seconds}"
        ),
    ]
}

impl Stage<'_> {
    fn make(&self, sources: &[&str], rest: &[&str], out: &Path) -> anyhow::Result<()> {
        let mut args = Vec::new();
        for source in sources {
            args.extend(["-f", "lavfi", "-i", source]);
        }
        args.extend(rest);
        make(&self.ffmpeg, &args, out)
    }

    fn generation(
        &self,
        video: VideoProjectId,
        provider: Provider,
        model: &str,
        template: &TemplateVersion,
    ) -> Generation {
        Generation {
            id: GenerationId::new(),
            owner: self.bardo.profile().id,
            project: video,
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
            generated_at: self.now,
            job: None,
        }
    }

    /// The showcase's video at its render.
    fn probe(&self) -> anyhow::Result<VideoProject> {
        self.video(PROJECT_TITLE)
    }

    fn video(&self, title: &str) -> anyhow::Result<VideoProject> {
        for channel in self.bardo.channels()? {
            let videos = self
                .bardo
                .video_projects(channel.id)
                .map_err(|error| anyhow!("the videos: {error:?}"))?;
            if let Some(video) = videos.into_iter().find(|video| video.title == title) {
                return Ok(video);
            }
        }
        bail!("no video \"{title}\"")
    }

    /// A video of `channel` from an idea of its own, in `format`.
    fn start(
        &self,
        channel: &Channel,
        title: &str,
        format: VideoFormat,
    ) -> anyhow::Result<VideoProject> {
        let theme = Theme::suggested(
            self.bardo.profile().id,
            channel.id,
            Niche::new("space history").valid()?,
            ThemeIdea::new(title, "").valid()?,
            self.now,
            0,
            None,
        );
        self.db.save_themes(std::slice::from_ref(&theme))?;
        let video = self
            .bardo
            .approve_theme(theme.id)
            .map_err(|error| anyhow!("the video {title}: {error:?}"))?;
        self.bardo
            .set_project_format(video.id, Some(format))
            .map_err(|error| anyhow!("the format of {title}: {error:?}"))
    }

    /// `said` read by nobody: each sentence as long as it is told to be,
    /// its words spread over it, and a voice-like noise with a silence of
    /// 300 ms after each.
    fn narrate(&self, video: &VideoProject, said: &[(String, u64)]) -> anyhow::Result<Narration> {
        let text = said
            .iter()
            .map(|(line, _)| line.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        script(&self.db, &self.templates, video, &text, self.now)?;
        let mut chars = Vec::new();
        let mut at = 0;
        for (n, (line, lasts)) in said.iter().enumerate() {
            let letters = line.chars().count() as u64;
            let spoken = lasts - 300;
            for (k, letter) in line.chars().enumerate() {
                chars.push(CharTiming {
                    text: letter.to_string(),
                    start: Duration::from_millis(at + spoken * k as u64 / letters),
                    end: Duration::from_millis(at + spoken * (k as u64 + 1) / letters),
                });
            }
            at += lasts;
            if n + 1 < said.len() {
                chars.push(CharTiming {
                    text: " ".into(),
                    start: Duration::from_millis(at - 300),
                    end: Duration::from_millis(at),
                });
            }
        }
        let dir = self.bardo.video_folder(video.id);
        std::fs::create_dir_all(&dir)?;
        // One sentence after the other, in parts a command line can hold.
        let every = said.first().map_or(1_000, |(_, lasts)| *lasts) as f64 / 1_000.;
        let same = said.iter().all(|(_, lasts)| *lasts == said[0].1);
        let silent = if same {
            format!("gt(mod(t,{every}),{})", every - 0.3)
        } else {
            let mut ends = 0;
            said.iter()
                .map(|(_, lasts)| {
                    ends += lasts;
                    format!(
                        "between(t,{},{})",
                        (ends - 300) as f64 / 1_000.,
                        ends as f64 / 1_000.
                    )
                })
                .collect::<Vec<_>>()
                .join("+")
        };
        self.make(
            &[&format!(
                "anoisesrc=d={}:c=pink:a=0.4,volume='(0.3+0.7*abs(sin(t*5)))*(1-min(1,{silent}))':eval=frame",
                at as f64 / 1_000.
            )],
            &["-ac", "2", "-ar", "48000", "-b:a", "96k"],
            &dir.join("narration-1.mp3"),
        )?;
        let narration = Narration {
            id: NarrationId::new(),
            project: video.id,
            owner: video.owner,
            text: ScriptText::new(&text).valid()?,
            source: NarrationSource::Imported {
                file_name: "read at home.mp3".into(),
                aligner: Provider::ElevenLabs,
                model: "eleven-aligner".into(),
            },
            audio_file: "narration-1.mp3".into(),
            duration: Duration::from_millis(at),
            words: WordTimings::from_alignment(&text, &Alignment { chars }),
            generated_at: self.now,
            job: None,
        };
        self.db.save_narration(&narration)?;
        Ok(narration)
    }

    /// A plan of `drafts` over `narration`, each scene with what it shows
    /// made and accepted.
    fn plan(
        &self,
        video: &VideoProject,
        narration: &Narration,
        drafts: PlanDraft,
        shows: impl Fn(usize) -> Shows,
    ) -> anyhow::Result<ScenePlan> {
        let image = &self.templates.image;
        let planned = self.generation(video.id, Provider::Claude, "claude-fixture", image);
        let mut plan = ScenePlan::from_draft(planned, narration, drafts, self.now)?;
        let dir = self.bardo.video_folder(video.id);
        let drawn: Vec<usize> = (plan.scenes().iter().enumerate())
            .filter(|(_, scene)| matches!(scene.kind(), SceneKind::Drawn | SceneKind::ProductInUse))
            .map(|(index, _)| index)
            .collect();
        for index in drawn {
            if let Shows::Nothing = shows(index) {
                continue;
            }
            let file = format!("scene-{}.png", index + 1);
            let picture = match self.styles.get(index) {
                Some(VisualStyle::Photorealistic) => columns(index + 1),
                _ => still(index + 1, "1280x720"),
            };
            self.make(&[&picture], &["-frames:v", "1"], &dir.join(&file))?;
            let scene = plan.scene_mut(index, self.now)?;
            let mut generation =
                self.generation(video.id, Provider::Gemini, "image-fixture", image);
            if let Some(style) = self.styles.get(index) {
                generation.prompt = format!("{}\n{}", generation.prompt, style.line());
            }
            let source_image = generation.id;
            scene.add_image(SceneImage { file, generation });
            let _ = scene.accept_image();
            if let Shows::Clip(seconds) = shows(index) {
                let file = format!("clip-{}.mp4", index + 1);
                self.make(
                    &[&format!(
                        "{},loop=-1:1,fps=24,trim=duration={seconds},\
                         drawbox=x='mod(t*240,iw)':y=ih*3/4:w=iw/16:h=iw/16:color=0xf2a33a@1:t=fill",
                        picture
                    )],
                    &["-pix_fmt", "yuv420p", "-c:v", "libopenh264", "-b:v", "1500k"],
                    &dir.join(&file),
                )?;
                scene.add_clip(SceneClip {
                    file,
                    seconds,
                    stretch: None,
                    source_image,
                    follows: None,
                    generation: self.generation(video.id, Provider::Gemini, "video-fixture", image),
                    draft: None,
                });
                let _ = scene.accept_clip();
            }
        }
        self.db.save_scene_plan(&plan)?;
        Ok(plan)
    }

    /// The plan's first cut, with no motion on its stills unless told.
    fn cut(
        &self,
        video: &VideoProject,
        plan: &ScenePlan,
        narration: &Narration,
        aspect: AspectRatio,
        motion: bool,
    ) -> anyhow::Result<()> {
        let mut timeline = Timeline::rough_cut(plan, narration, aspect);
        if motion {
            timeline = timeline.with_motion(MotionDefault::default(), plan);
        }
        self.save_cut(video, plan, narration, &timeline)
    }

    fn save_cut(
        &self,
        video: &VideoProject,
        plan: &ScenePlan,
        narration: &Narration,
        timeline: &Timeline,
    ) -> anyhow::Result<()> {
        self.db.save_timeline(&timeline.to_saved(
            video.id,
            video.owner,
            CutBasis::Plan {
                scene_plan: plan.id,
                narration: narration.id,
            },
            self.now,
        ))?;
        Ok(())
    }

    /// A narrated video of stills, one a sentence, and its first cut.
    fn stills(
        &self,
        title: &str,
        format: VideoFormat,
        said: &[(String, u64)],
        motion: bool,
    ) -> anyhow::Result<(VideoProject, Narration, ScenePlan)> {
        let video = self.start(&self.space, title, format)?;
        let narration = self.narrate(&video, said)?;
        let plan = self.plan(&video, &narration, each_sentence(said.len()), |_| {
            Shows::Still
        })?;
        let aspect = match format {
            VideoFormat::Short => AspectRatio::Vertical,
            VideoFormat::Long => AspectRatio::Landscape,
        };
        self.cut(&video, &plan, &narration, aspect, motion)?;
        Ok((video, narration, plan))
    }

    /// Accepts the two clips that wait in the showcase's video, which the
    /// editor then plays in place of their stills.
    fn clips(&mut self) -> anyhow::Result<Value> {
        let probe = self.probe()?;
        for index in [1, 3] {
            self.bardo
                .accept_scene_clip(probe.id, index)
                .map_err(|error| anyhow!("accepting clip {}: {error}", index + 1))?;
        }
        Ok(json!({ "clips": [2, 4] }))
    }

    /// Three videos whose pictures stand still: two stills over ten
    /// seconds; twelve; and a composed scene of twenty seconds whose last
    /// element enters at eight. The channel's style gets its second
    /// measured reference.
    fn pacing(&mut self) -> anyhow::Result<Value> {
        let lines = |lasts: &[u64]| -> Vec<(String, u64)> {
            (0..lasts.len())
                .map(|n| (SENTENCES[n % SENTENCES.len()].to_owned(), lasts[n]))
                .collect()
        };
        let (two, ..) = self.stills(
            "Two stills that stand too long",
            VideoFormat::Long,
            &lines(&[6_000, 14_000, 7_000, 12_000, 6_000]),
            false,
        )?;
        self.posted_with_a_curve(&two)?;
        self.stills(
            "Twelve stills that stand too long",
            VideoFormat::Long,
            &lines(&[
                11_000, 12_000, 13_000, 11_500, 12_500, 14_000, 11_000, 12_000, 13_000, 11_500,
                12_500, 14_000,
            ]),
            false,
        )?;
        let said = lines(&[6_000, 20_000, 6_000]);
        let (settles, ..) =
            self.stills("A title that settles late", VideoFormat::Long, &said, false)?;
        // The scene's sixth word is said at about eight of its seconds.
        let word = said[1].0.split_whitespace().count() * 8 / 20;
        let heard = said[1]
            .0
            .split_whitespace()
            .nth(word)
            .unwrap_or_default()
            .trim_matches(|c: char| !c.is_alphanumeric())
            .to_owned();
        self.composed(
            &settles,
            1,
            json!({
                "format": 1, "design": "title", "title": "A year of silence",
                "subtitle": "and then a voice", "subtitle_cue": { "at": word, "word": heard },
            }),
        )?;
        let styles = LearnedStyleRepository::styles(&self.db, self.bardo.profile().id)?;
        let documentary = styles
            .iter()
            .find(|style| style.text.name() == "Deep-space documentary")
            .ok_or_else(|| anyhow!("the documentary style"))?;
        let mut second = ReferenceVideo::from_file(
            documentary.id,
            &ReferenceVideoDraft {
                input: ReferenceInput::File(Path::new("videos").join("quiet-orbit.mp4")),
                label: "The quiet orbit".into(),
                start: Duration::ZERO,
                confirmed: true,
                board: false,
            },
            Duration::from_secs(600),
            AnalysisLimit::DEFAULT,
            self.now,
        )
        .map_err(|error| anyhow!("the second reference: {error}"))?;
        second.measures = Some(VideoMeasures::of(
            second.excerpt.length,
            &(1..110)
                .map(|shot| Duration::from_millis(shot * 5_500))
                .collect::<Vec<_>>(),
            Some(-17.),
        ));
        ReferenceVideoRepository::save_reference_video(&self.db, &second)?;
        // A style with a link alone: the model's guess at its pace is no
        // measure, so it sets no limit.
        let explainer = styles
            .iter()
            .find(|style| style.text.name() == "Fast explainer")
            .ok_or_else(|| anyhow!("the explainer style"))?;
        let mut linked = ReferenceVideo::from_link(
            explainer.id,
            &ReferenceVideoDraft {
                input: ReferenceInput::Link(
                    YouTubeVideo::from_id("Q7xb2Lm4pZk").ok_or_else(|| anyhow!("a video id"))?,
                ),
                label: "Deep field explainer".into(),
                start: Duration::ZERO,
                confirmed: false,
                board: false,
            },
            AnalysisLimit::DEFAULT,
            self.now,
        )
        .map_err(|error| anyhow!("the linked reference: {error}"))?;
        let analysis = VideoAnalysis::read(
            &json!({
                "visual": "Flat shapes on white.", "pacing": "A cut on every sentence.",
                "script": "", "music": "", "narration": "", "themes": "",
                "subject": "How a telescope works", "names": [], "moments": [],
                "shots_per_minute": 20, "average_shot_seconds": 3,
            })
            .to_string(),
            linked.excerpt,
        )
        .map_err(|error| anyhow!("the linked reference's analysis: {error}"))?;
        linked.take_analysis(Analysed {
            at: self.now,
            model: "gemini-3.8-flash".into(),
            analysis,
        });
        ReferenceVideoRepository::save_reference_video(&self.db, &linked)?;
        Ok(json!({ "composed": settles.id.to_string(), "cue": heard }))
    }

    /// Posts `video` on YouTube by its link, with the curve of who stayed:
    /// one steep drop at a third of it. The account reads as connected, as
    /// the curve is forgotten without one.
    fn posted_with_a_curve(&self, video: &VideoProject) -> anyhow::Result<()> {
        let account = (self.bardo.network_accounts(self.space.id)?.into_iter())
            .find(|account| account.network == Network::YouTube)
            .ok_or_else(|| anyhow!("the showcase's YouTube account"))?;
        NetworkConnectionRepository::save(
            &self.db,
            &NetworkConnection {
                account: account.id,
                owner: self.bardo.profile().id,
                status: ConnectionStatus::Connected,
                identity: ConnectedIdentity {
                    id: "UCe2eSpaceArchives000000".into(),
                    name: "Space Archives".into(),
                },
                scopes: vec!["https://www.googleapis.com/auth/yt-analytics.readonly".into()],
                expires_at: self.now + DAY,
                connected_at: self.now - DAY * 6,
                refreshed_at: None,
            },
        )?;
        let publication = Publication {
            id: PublicationId::new(),
            owner: self.bardo.profile().id,
            project: video.id,
            account: account.id,
            network: Network::YouTube,
            render: RenderId::new(),
            link: Some(
                PostLink::parse(
                    Network::YouTube,
                    "https://www.youtube.com/watch?v=e2eStills01",
                )
                .valid()?,
            ),
            kind: PublicationKind::Manual,
            insights_id: None,
            posted_at: self.now - DAY * 5,
            linked_at: self.now - DAY * 5,
            checked_at: Some(self.now),
            missing_since: None,
        };
        self.db.save_publication(&publication)?;
        let points = (1..=100_u32)
            .map(|n| RetentionPoint {
                elapsed: Share::from_ten_thousandths(n * 100),
                watch: Share::from_ten_thousandths(9_000 - 40 * n - if n > 33 { 900 } else { 0 }),
                relative: None,
            })
            .collect();
        self.db.save_retention(&[PostRetention {
            publication: publication.id,
            read_at: self.now,
            curve: RetentionCurve::of(points),
        }])?;
        Ok(())
    }

    /// Composes scene `index` of `video` as `composition`, and waits for it.
    fn composed(
        &self,
        video: &VideoProject,
        index: usize,
        composition: Value,
    ) -> anyhow::Result<()> {
        let composition = Composition::read(&composition.to_string())
            .map_err(|error| anyhow!("the composed scene: {error:?}"))?;
        self.bardo
            .save_composition(video.id, index, composition)
            .map_err(|error| anyhow!("the composed scene: {error}"))?;
        let start = std::time::Instant::now();
        loop {
            let view = self
                .bardo
                .scenes(video.id)
                .map_err(|error| anyhow!("the scenes: {error}"))?;
            if view.to_compose.is_empty() && !view.is_busy() {
                return Ok(());
            }
            if start.elapsed() > Duration::from_secs(180) {
                bail!("the scene was not composed in three minutes");
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    /// What the decision engine spent this month, near its budget.
    fn scored(&mut self) -> anyhow::Result<Value> {
        let owner = self.bardo.profile().id;
        self.db.record_cost(&CostRecord {
            id: CostRecordId::new(),
            owner,
            provider: Provider::TypeSafe,
            model: "jev-1.16.0".into(),
            purpose: CostPurpose::CutSuggestions,
            usage: Metered {
                input_tokens: 812_000,
                output_tokens: 96_000,
                ..Metered::default()
            },
            cost: Cost::Estimated(Money::from_cents(43)),
            channel: Some(self.space.id),
            project: None,
            job: None,
            origin: WorkOrigin::default(),
            paid_by: KeyPayer::App,
            at: self.now,
        })?;
        self.db.save_budget(
            owner,
            &Budget {
                provider: Provider::TypeSafe,
                monthly: Money::from_cents(50),
            },
        )?;
        Ok(json!({ "stage": "scored" }))
    }

    /// Forty minutes in 180 scenes, a sixth of them clips (G06.02).
    fn hours(&mut self) -> anyhow::Result<Value> {
        let said: Vec<(String, u64)> = (0..180)
            .map(|n| {
                let line = SENTENCES[n % SENTENCES.len()];
                (format!("Part {}: {line}", n + 1), 13_334)
            })
            .collect();
        let video = self.start(
            &self.space,
            "Forty minutes with the antennas",
            VideoFormat::Long,
        )?;
        let narration = self.narrate(&video, &said)?;
        let plan = self.plan(&video, &narration, each_sentence(180), |index| {
            if index % 6 == 0 {
                Shows::Clip(5)
            } else {
                Shows::Still
            }
        })?;
        self.cut(&video, &plan, &narration, AspectRatio::Landscape, true)?;
        Ok(json!({ "scenes": plan.scenes().len(), "seconds": narration.duration.as_secs() }))
    }

    /// Videos with no cut yet: three photorealistic stills, three manga
    /// ones, and two of each: what depth of stills is read for, and what it
    /// is not.
    fn depth(&mut self) -> anyhow::Result<Value> {
        let mut made = Vec::new();
        let (photo, ink) = (VisualStyle::Photorealistic, VisualStyle::Manga);
        for (title, drawn) in [
            ("Three photographs with depth", &[photo; 3][..]),
            ("Three pages of ink", &[ink; 3]),
            (
                "Photographs between pages of ink",
                &[photo, ink, ink, photo],
            ),
        ] {
            let video = self.start(&self.space, title, VideoFormat::Long)?;
            self.bardo
                .set_project_style(video.id, Some(StyleChoice::Catalog(drawn[0])))
                .map_err(|error| anyhow!("the style of {title}: {error:?}"))?;
            let said: Vec<(String, u64)> = SENTENCES[..drawn.len()]
                .iter()
                .map(|line| ((*line).to_owned(), 4_000))
                .collect();
            let narration = self.narrate(&video, &said)?;
            self.styles = drawn.to_vec();
            let plan = self.plan(&video, &narration, each_sentence(drawn.len()), |_| {
                Shows::Still
            });
            self.styles.clear();
            plan?;
            made.push(video.id.to_string());
        }
        Ok(json!(made))
    }

    /// A film with sound and one with none, declared in the showcase's
    /// video as material the user comments on.
    fn excerpts(&mut self) -> anyhow::Result<Value> {
        let probe = self.probe()?;
        let dir = self.scratch("excerpts")?;
        let [picture, sound] = flash_and_clap(60, "1280x720", 30);
        let coded = [
            "-pix_fmt",
            "yuv420p",
            "-c:v",
            "libopenh264",
            "-b:v",
            "2500k",
        ];
        let heard = dir.join("The long watch (1968).mp4");
        self.make(
            &[&picture, &sound],
            &[&coded[..], &["-c:a", "aac", "-shortest"]].concat(),
            &heard,
        )?;
        let silent = dir.join("Silent reel (1921).mp4");
        self.make(&[&picture], &[&coded[..], &["-t", "20"]].concat(), &silent)?;
        let import = self
            .bardo
            .declared_import(probe.id)
            .map_err(|error| anyhow!("the declared imports: {error:?}"))?;
        for (file, work) in [
            (&heard, "The Long Watch (1968)"),
            (&silent, "Silent Reel (1921)"),
        ] {
            import
                .run(
                    file,
                    &DeclarationDraft {
                        basis: BasisKind::Commentary,
                        detail: work.into(),
                        credit_line: format!("Footage: {work}"),
                        notice: String::new(),
                        confirmed: true,
                    },
                )
                .map_err(|error| anyhow!("{}: {error:?}", file.display()))?;
        }
        std::fs::remove_dir_all(&dir)?;
        Ok(json!({ "films": 2 }))
    }

    /// Footage to map: twenty minutes, five with cuts, and a film with no
    /// sound, in the showcase's video.
    fn map(&mut self) -> anyhow::Result<Value> {
        let probe = self.probe()?;
        let dir = self.scratch("map")?;
        let coded = ["-pix_fmt", "yuv420p", "-c:v", "libopenh264", "-b:v", "400k"];
        let voice = |seconds: u32| {
            format!(
                "anoisesrc=d={seconds}:c=pink:a=0.4,volume='(0.2+0.8*abs(sin(t*5)))*lt(mod(t,7),6)':eval=frame"
            )
        };
        // A new colour every 20 seconds: a cut a detector finds.
        let cuts = |seconds: u32| {
            format!(
                "testsrc2=s=640x360:r=10:d={seconds},hue=h='90*floor(t/20)':s='1+mod(floor(t/20),2)',\
                 drawbox=x=0:y=0:w=iw:h='ih*(0.2+0.6*mod(floor(t/20),2))':color=0x203040@1:t=fill"
            )
        };
        for (name, seconds, sound) in [
            ("A night at the dish.mp4", 1_200, true),
            ("Five minutes with the crew.mp4", 300, true),
            ("Rooftop with no sound.mp4", 60, false),
        ] {
            let file = dir.join(name);
            if sound {
                self.make(
                    &[&cuts(seconds), &voice(seconds)],
                    &[&coded[..], &["-c:a", "aac", "-b:a", "64k"]].concat(),
                    &file,
                )?;
            } else {
                self.make(&[&cuts(seconds)], &coded, &file)?;
            }
            self.bardo
                .media_import(probe.id)
                .and_then(|import| import.run(&file))
                .map_err(|error| anyhow!("{name}: {error:?}"))?;
        }
        self.leave(&dir)?;
        std::fs::remove_dir_all(&dir)?;
        Ok(json!({ "files": 3 }))
    }

    /// Files to import: two large films, a picture whose name has quotes,
    /// brackets and a percent sign, an interlaced film, one whose pixels are
    /// not square, music of a minute, and a photo.
    fn films(&mut self) -> anyhow::Result<Value> {
        let dir = self.scratch("films")?;
        let [picture, sound] = flash_and_clap(20, "1280x720", 30);
        for name in ["Big reel A.mp4", "Big reel B.mp4"] {
            let file = dir.join(name);
            self.make(
                &[&picture, &sound],
                &[
                    "-pix_fmt",
                    "yuv420p",
                    "-c:v",
                    "libopenh264",
                    "-b:v",
                    "2500k",
                    "-c:a",
                    "aac",
                    "-shortest",
                ],
                &file,
            )?;
            // A box no player reads, for the weight of an hour of film.
            let padding: u32 = 300 << 20;
            let mut film = std::fs::OpenOptions::new().append(true).open(&file)?;
            std::io::Write::write_all(&mut film, &padding.to_be_bytes())?;
            std::io::Write::write_all(&mut film, b"free")?;
            let length = film.metadata()?.len();
            film.set_len(length + u64::from(padding) - 8)?;
        }
        for (n, name) in [(5, "it's [test], 100%.png"), (6, "The dish at Arecibo.jpg")] {
            let still = still(n, "1280x720");
            self.make(&[&still], &["-frames:v", "1"], &dir.join(name))?;
        }
        let [picture, sound] = flash_and_clap(5, "1280x720", 30);
        self.make(
            &[&picture, &sound],
            &[
                "-pix_fmt",
                "yuv420p",
                "-c:v",
                "libopenh264",
                "-b:v",
                "2500k",
                "-c:a",
                "aac",
                "-shortest",
            ],
            &dir.join("it's [test], 100%.mp4"),
        )?;
        // Music longer than any cut of the showcase's.
        self.make(
            &["aevalsrc='0.3*sin(2*PI*220*t)*(0.6+0.4*sin(2*PI*t))':s=48000:d=60"],
            &[],
            &dir.join("Long bed.wav"),
        )?;
        // Fifty fields a second, two in each frame: what moves is combed.
        self.make(
            &["testsrc2=s=1920x1080:r=50:d=6,\
               drawbox=x='mod(t*600,1700)':y=400:w=300:h=300:color=white@1:t=fill,\
               separatefields,select='not(mod(n,4))+not(mod(n-3,4))',setpts=N/50/TB,\
               weave=first_field=top,setfield=tff"],
            &[
                "-pix_fmt",
                "yuv420p",
                "-c:v",
                "mpeg2video",
                "-flags",
                "+ildct+ilme",
                "-b:v",
                "12M",
                "-r",
                "25",
            ],
            &dir.join("Old tape 1080i.mpg"),
        )?;
        // The white square is a square only when the pixels are widened.
        self.make(
            &["testsrc2=s=1440x1080:r=25:d=6,\
               drawbox=x=608:y=390:w=225:h=300:color=white@1:t=fill,setsar=4/3"],
            &["-pix_fmt", "yuv420p", "-c:v", "mpeg2video", "-b:v", "12M"],
            &dir.join("Camcorder 1440.mpg"),
        )?;
        self.leave(&dir)?;
        std::fs::remove_dir_all(&dir)?;
        Ok(json!({ "files": 6 }))
    }

    /// Leaves the films as the person keeps them, in `{projects}/Films`, for
    /// a journey that picks one in Windows' own window.
    fn leave(&self, films: &Path) -> anyhow::Result<()> {
        let projects = self.bardo.video_folder(self.probe()?.id);
        let kept = projects
            .ancestors()
            .nth(3)
            .ok_or_else(|| anyhow!("no folder of projects"))?
            .join("Films");
        std::fs::create_dir_all(&kept)?;
        for film in std::fs::read_dir(films)? {
            let film = film?;
            std::fs::copy(film.path(), kept.join(film.file_name()))?;
        }
        Ok(())
    }

    /// An empty folder of this run's, for what is imported from it.
    fn scratch(&self, name: &str) -> anyhow::Result<std::path::PathBuf> {
        let dir = std::env::temp_dir().join(format!("bardo-stage-{name}-{}", JobId::new()));
        std::fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    /// A video file of someone else's, read as `words` and added to the
    /// channel's sources, in the folder the showcase keeps its own in.
    fn source(
        &mut self,
        file: &Path,
        link: &str,
        title: &str,
        words: Vec<ReadWord>,
        changes: Vec<Duration>,
    ) -> anyhow::Result<(SourceVideoId, SourceFile)> {
        let worker = self.bardo.source_worker();
        let inspected = worker
            .inspect(file)
            .map_err(|error| anyhow!("{title}: {error}"))?;
        let mut form = self.bardo.new_source_video();
        form.channel = Some(self.space.id);
        form.set_file(inspected.clone());
        if let Some(link) = form.set_link(link) {
            form.answered(
                &link,
                &CreditFound {
                    author: Some("Night Sky Live".into()),
                    title: Some(title.into()),
                    address: None,
                },
            );
        }
        let source = self
            .bardo
            .save_source_video(&form)
            .map_err(|error| anyhow!("{title}: {error}"))?;
        let range = SourceRange {
            start: Duration::ZERO,
            end: inspected.facts.length,
        };
        let owner = self.bardo.profile().id;
        self.db.save_reading_part(
            owner,
            &inspected.fingerprint,
            &ReadingPart {
                range,
                provider: Provider::ElevenLabs,
                model: "scribe_v2".into(),
                told: TranscriptionExtras {
                    speakers: true,
                    sounds: true,
                },
                words,
                sounds: Vec::new(),
            },
        )?;
        self.db.save_reading_shots(
            owner,
            &inspected.fingerprint,
            &ReadingShots { range, changes },
        )?;
        Ok((source, inspected))
    }

    /// The video of `seconds` of a source, marked by hand and cut.
    fn highlight(
        &self,
        source: SourceVideoId,
        title: &str,
        seconds: std::ops::Range<u64>,
    ) -> anyhow::Result<(VideoProjectId, HighlightPiece)> {
        let highlight = Highlight::marked(
            source,
            SourceRange {
                start: Duration::from_secs(seconds.start),
                end: Duration::from_secs(seconds.end),
            },
            title,
            self.now,
        );
        self.db.save_highlight(&highlight)?;
        let video = self
            .bardo
            .make_highlight(highlight.id, false, BudgetConsent::Ask)
            .map_err(|error| anyhow!("{title}: {error}"))?;
        let job = self
            .bardo
            .making_job(video)
            .ok_or_else(|| anyhow!("the job that cuts {title}"))?;
        let cut = crate::wait_for(self.bardo, job.id())?;
        if cut["state"] != "done" {
            bail!("{title} was not cut: {cut}");
        }
        let piece = self
            .db
            .highlight_piece(video)?
            .ok_or_else(|| anyhow!("the piece of {title}"))?;
        Ok((video, piece))
    }

    fn sources_dir(&self) -> anyhow::Result<std::path::PathBuf> {
        let dir = bardo_storage::DataPaths::local_default()?
            .projects
            .parent()
            .ok_or_else(|| anyhow!("the projects folder's parent"))?
            .join("Source videos");
        std::fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    /// One highlight from each kind of file a source comes in, each with a
    /// flash and a clap at every second: H.264, HEVC, VP9 with frames that
    /// last unevenly, and H.264 whose sound starts late (Q708).
    fn sync(&mut self) -> anyhow::Result<Value> {
        let dir = self.sources_dir()?;
        let [picture, sound] = flash_and_clap(60, "1280x720", 30);
        let words: Vec<ReadWord> = (0..59)
            .map(|second| ReadWord {
                text: match COUNTED[second % COUNTED.len()] {
                    word if second % COUNTED.len() == COUNTED.len() - 1 => format!("{word}."),
                    word => word.to_owned(),
                },
                start: Duration::from_millis(second as u64 * 1_000),
                end: Duration::from_millis(second as u64 * 1_000 + 700),
                speaker: Some(1),
            })
            .collect();
        let aac: &[&str] = &["-c:a", "aac", "-b:a", "128k"];
        let mut made = serde_json::Map::new();
        for (name, title, codec) in [
            (
                "count-h264.mp4",
                "Counted in H.264",
                &["-c:v", "libopenh264", "-b:v", "2500k"][..],
            ),
            (
                "count-hevc.mp4",
                "Counted in HEVC",
                &["-c:v", "libkvazaar", "-tag:v", "hvc1", "-b:v", "1500k"],
            ),
            (
                "count-vp9.mkv",
                "Counted in VP9, uneven frames",
                &[
                    "-c:v",
                    "libvpx-vp9",
                    "-deadline",
                    "realtime",
                    "-cpu-used",
                    "8",
                    "-b:v",
                    "1500k",
                    "-fps_mode",
                    "vfr",
                ],
            ),
            (
                "count-late-sound.mp4",
                "Counted, sound starting late",
                &["-c:v", "libopenh264", "-b:v", "2500k"],
            ),
        ] {
            let file = dir.join(name);
            // One frame in five goes, never one of a flash.
            let uneven = format!("{picture},select='lt(mod(t,1),0.1)+gt(mod(n,5),0)'");
            let late = format!("{sound},atrim=start=0.48,asetpts=PTS");
            let sources = match title {
                "Counted in VP9, uneven frames" => [uneven.as_str(), sound.as_str()],
                "Counted, sound starting late" => [picture.as_str(), late.as_str()],
                _ => [picture.as_str(), sound.as_str()],
            };
            self.make(
                &sources,
                &[&["-pix_fmt", "yuv420p"][..], codec, aac].concat(),
                &file,
            )?;
            let (source, _) = self.source(&file, "", title, words.clone(), Vec::new())?;
            let (video, _) = self.highlight(source, title, 20..40)?;
            made.insert(title.into(), json!(video.to_string()));
        }
        Ok(Value::Object(made))
    }

    /// A highlight of one person who walks across a wide picture, with the
    /// face where it is drawn.
    fn walker(&mut self) -> anyhow::Result<Value> {
        let file = self.sources_dir()?.join("walk-to-the-dish.mp4");
        // From a fifth of the picture to four fifths in twenty seconds.
        let x = "(0.2+0.6*min(max(t-10,0),20)/20)";
        self.make(
            &[
                &format!(
                    "gradients=s=1280x720:r=25:c0=0x1b2a41:c1=0xd98e4a:speed=0.001:d=70,\
                     drawbox=x='iw*{x}-60':y=300:w=120:h=420:color=0x0d1520@1:t=fill,\
                     drawbox=x='iw*{x}-45':y=180:w=90:h=120:color=0xc98f68@1:t=fill"
                ),
                "anoisesrc=d=70:c=pink:a=0.4,volume='0.2+0.8*abs(sin(t*5))':eval=frame",
            ],
            &[
                "-pix_fmt",
                "yuv420p",
                "-c:v",
                "libopenh264",
                "-b:v",
                "2000k",
                "-c:a",
                "aac",
            ],
            &file,
        )?;
        let words = spoken(0..68, 1);
        let (source, _) = self.source(&file, "", "The walk to the dish", words, Vec::new())?;
        let (video, piece) = self.highlight(source, "The walk to the dish", 10..30)?;
        let mut seen = FacesSeen::new(piece.length, &[]);
        seen.starts_shot(Duration::ZERO);
        let mut at = Duration::ZERO;
        let mut tick = 0u32;
        while at < piece.length {
            let walked = (piece.from + at).as_secs_f32() - 10.;
            seen.saw(
                at,
                &[SeenFace {
                    track: 1,
                    region: Region {
                        x: 0.2 + 0.6 * walked.clamp(0., 20.) / 20.,
                        y: 1. / 3.,
                        width: 0.07,
                        height: 0.167,
                    },
                    mouth: if tick % 4 < 2 { 0.12 } else { 0.01 },
                }],
            );
            at += Duration::from_secs(1) / FOLLOWING_FPS;
            tick += 1;
        }
        self.db.save_piece_faces(&seen.finish(
            piece.id,
            PictureSize::new(1280, 720),
            &piece.words,
        ))?;
        Ok(json!({ "video": video.to_string() }))
    }

    /// Lessons with a small camera over the screen: in the lower right
    /// corner, in the upper left one with a border, and one where no
    /// camera was found.
    fn camera(&mut self) -> anyhow::Result<Value> {
        let dir = self.sources_dir()?;
        let mut made = serde_json::Map::new();
        for (name, title, camera, border) in [
            (
                "lesson-right.mp4",
                "A lesson with its camera",
                Some((0.84, 0.81)),
                false,
            ),
            (
                "lesson-left.mp4",
                "A lesson framed in white",
                Some((0.15, 0.18)),
                true,
            ),
            (
                "lesson-hidden.mp4",
                "A lesson whose camera hides",
                None,
                false,
            ),
        ] {
            let (x, y) = camera.unwrap_or((0.84, 0.81));
            let (left, top) = ((x * 1280.) as i32 - 128, (y * 720.) as i32 - 96);
            let frame = if border {
                format!(
                    ",drawbox=x={}:y={}:w=264:h=200:color=white@1:t=4",
                    left - 4,
                    top - 4
                )
            } else {
                String::new()
            };
            let file = dir.join(name);
            self.make(
                &[
                    &format!(
                        "color=c=0xf4f1e8:s=1280x720:r=25:d=70,\
                         drawgrid=w=80:h=60:t=2:c=0xc8c0b0@1,\
                         drawbox=x=160:y=120:w='40+20*t':h=40:color=0x2f6f58@1:t=fill,\
                         drawbox=x={left}:y={top}:w=256:h=192:color=0x24324a@1:t=fill,\
                         drawbox=x={}:y={}:w=120:h=80:color=0x0d1520@1:t=fill,\
                         drawbox=x={}:y={}:w=64:h=80:color=0xc98f68@1:t=fill{frame}",
                        left + 68,
                        top + 112,
                        left + 96,
                        top + 36
                    ),
                    "anoisesrc=d=70:c=pink:a=0.4,volume='0.2+0.8*abs(sin(t*5))':eval=frame",
                ],
                &[
                    "-pix_fmt",
                    "yuv420p",
                    "-c:v",
                    "libopenh264",
                    "-b:v",
                    "2000k",
                    "-c:a",
                    "aac",
                ],
                &file,
            )?;
            let (source, _) = self.source(&file, "", title, spoken(0..68, 1), Vec::new())?;
            let (video, piece) = self.highlight(source, title, 10..25)?;
            let mut seen = FacesSeen::new(piece.length, &[]);
            seen.starts_shot(Duration::ZERO);
            let mut at = Duration::ZERO;
            while at < piece.length {
                seen.saw(
                    at,
                    &[SeenFace {
                        track: 1,
                        region: Region {
                            x,
                            y: y - 0.028,
                            width: 0.05,
                            height: 0.11,
                        },
                        mouth: 0.05,
                    }],
                );
                at += Duration::from_secs(1) / FOLLOWING_FPS;
            }
            let mut faces = seen.finish(piece.id, PictureSize::new(1280, 720), &piece.words);
            for shot in &mut faces.shots {
                shot.camera = camera.map(|(x, y)| Region {
                    x,
                    y,
                    width: 0.2,
                    height: 0.267,
                });
            }
            self.db.save_piece_faces(&faces)?;
            made.insert(title.into(), json!(video.to_string()));
        }
        Ok(Value::Object(made))
    }

    /// The showcase's ad with its brief confirmed, read, and cut: a drawn
    /// hook, a product shot, the product in use and the end card, composed.
    fn ad(&mut self) -> anyhow::Result<Value> {
        let video = self.video("The lamp that makes your desk a set")?;
        self.bardo
            .confirm_brief(video.id)
            .map_err(|error| anyhow!("the ad's brief: {error:?}"))?;
        let said: Vec<(String, u64)> = [
            ("Your desk at eleven at night looks like a cave.", 4_000),
            ("This lamp turns it into a set.", 3_000),
            ("One turn of the ring, and the light is yours.", 4_000),
            ("Get yours on the site today.", 3_000),
        ]
        .map(|(line, lasts)| (line.to_owned(), lasts))
        .to_vec();
        let narration = self.narrate(&video, &said)?;
        let images = self.ad_images(&video)?;
        let photo = images
            .iter()
            .position(|(_, kind)| *kind == ProductImageKind::Photo)
            .ok_or_else(|| anyhow!("the lamp has no photo"))?;
        let scene = |first_sentence, kind: SceneKind, product_image| SceneDraft {
            first_sentence,
            prompt: "A desk at night".into(),
            kind: kind.code().into(),
            product_image,
            ..SceneDraft::default()
        };
        let drafts = PlanDraft {
            scenes: vec![
                scene(0, SceneKind::Drawn, None),
                scene(1, SceneKind::ProductShot, Some(photo)),
                scene(2, SceneKind::ProductInUse, None),
                scene(3, SceneKind::EndCard, Some(photo)),
            ],
            product: Some(ProductPictures::new(images)),
            ..each_sentence(0)
        };
        let plan = self.plan(&video, &narration, drafts, |_| Shows::Still)?;
        let job = self
            .bardo
            .compose_missing_shots(video.id)
            .map_err(|error| anyhow!("composing the ad's pictures: {error}"))?;
        let composed = crate::wait_for(self.bardo, job)?;
        // What an export for an ad manager asks for.
        let texts = AdTexts::new("Your desk, at night, as a film set.", "Get yours today");
        AdRepository::save_ad_texts(&self.db, video.id, &texts)?;
        Ok(
            json!({ "video": video.id.to_string(), "scenes": plan.scenes().len(), "composed": composed }),
        )
    }

    fn ad_images(
        &self,
        video: &VideoProject,
    ) -> anyhow::Result<Vec<(ProductImageId, ProductImageKind)>> {
        let product = video.product.ok_or_else(|| anyhow!("the ad's product"))?;
        Ok(ProductRepository::images(&self.db, product)?
            .iter()
            .map(|image| (image.id, image.kind))
            .collect())
    }

    /// A scene where the captain speaks, in three of her poses with their
    /// mouths, and a still after it.
    fn speaker(&mut self) -> anyhow::Result<Value> {
        let said: Vec<(String, u64)> = [
            ("The ship stopped answering on a quiet night.", 5_000),
            (
                "Here is what I think happened, and why nobody heard it.",
                8_000,
            ),
            ("Nobody ever found the bridge.", 4_000),
        ]
        .map(|(line, lasts)| (line.to_owned(), lasts))
        .to_vec();
        let (video, ..) = self.stills("The captain explains", VideoFormat::Short, &said, true)?;
        let owner = self.bardo.profile().id;
        let captain = WorldRepository::characters(&self.db, owner, Some(self.space.project))?
            .into_iter()
            .find(|one| one.details.name() == "Captain Vega")
            .ok_or_else(|| anyhow!("Captain Vega"))?;
        let sheet = PoseSheetRepository::pose_sheets(&self.db, captain.id)?
            .into_iter()
            .next()
            .ok_or_else(|| anyhow!("the captain's pose sheet"))?;
        let waiting = sheet
            .pictures
            .iter()
            .find(|one| one.slot.pose == PoseKey::Point)
            .ok_or_else(|| anyhow!("the captain pointing"))?;
        self.bardo
            .keep_pose(captain.id, sheet.id, waiting.id)
            .map_err(|error| anyhow!("keeping the pose: {error}"))?;
        let world = self
            .bardo
            .pose_picture_path(&captain, waiting)
            .and_then(|path| path.parent().map(Path::to_path_buf))
            .ok_or_else(|| anyhow!("the folder of the captain's poses"))?;
        let slots = [PoseKey::Explain, PoseKey::Point]
            .map(|pose| [Mouth::Small, Mouth::Wide].map(|mouth| PoseSlot::mouth(pose, mouth)))
            .concat();
        let first = sheet
            .pictures
            .iter()
            .map(|one| one.number)
            .max()
            .unwrap_or(0)
            + 1;
        for (number, slot) in (first..).zip(slots) {
            let now = SystemTime::now();
            let picture = pose_picture(&captain, &world, &self.ffmpeg, number, slot, true, now)?;
            PoseSheetRepository::save_pose_picture(&self.db, &sheet, &picture)?;
        }
        self.composed(
            &video,
            1,
            json!({
                "format": 2, "design": "character", "sheet": sheet.id.to_string(),
                "poses": [
                    { "pose": "rest" },
                    { "pose": "explain", "cue": { "at": 5, "word": "happened" } },
                    { "pose": "point", "cue": { "at": 9, "word": "heard" } },
                ],
                "title": "Why nobody heard",
            }),
        )?;
        Ok(json!({ "video": video.id.to_string() }))
    }

    /// Videos drawn and ready to be run ahead to their files: one with a
    /// YouTube and a Kick account, one of a channel with none, one whose
    /// YouTube account takes less than it lasts, one with no account that
    /// takes it, one of a channel that makes drafts of its clips, with two
    /// accounts that take less, and a long one.
    fn ahead(&mut self) -> anyhow::Result<Value> {
        let owner = self.bardo.profile().id;
        let said: Vec<(String, u64)> = SENTENCES[..3]
            .iter()
            .map(|line| ((*line).to_owned(), 4_000))
            .collect();
        let mut made = serde_json::Map::new();
        for (name, title, networks) in [
            (
                "Two Networks",
                "Ahead to YouTube and Kick",
                &[(Network::YouTube, None), (Network::Kick, None)][..],
            ),
            ("No Account", "Ahead with no account", &[]),
            (
                "Short Limit",
                "Ahead with one too short",
                &[(Network::YouTube, Some(10)), (Network::Kick, None)],
            ),
            (
                "Only Short",
                "Ahead with none that fits",
                &[(Network::YouTube, Some(10))],
            ),
            (
                "Two Left Out",
                "Ahead with two left out",
                &[
                    (Network::YouTube, Some(10)),
                    (Network::TikTok, Some(10)),
                    (Network::Kick, None),
                ],
            ),
            ("Long Ahead", "Ahead with a long one", &[]),
        ] {
            let channel = channel(
                &self.db,
                owner,
                self.space.project,
                ChannelDraft {
                    name: name.into(),
                    niche: "space history".into(),
                    language: ContentLanguage::English,
                    country: Country::UnitedStates,
                    default_persona: self.space.details.default_persona(),
                    clip_drafts: networks.len() == 3,
                    ..ChannelDraft::default()
                },
            )?;
            for (network, limit) in networks {
                let details = NetworkAccountDetails::validate(
                    *network,
                    NetworkAccountDraft {
                        handle: format!("@{}", name.to_lowercase().replace(' ', "")),
                        max_duration: limit
                            .map(|seconds: u32| seconds.to_string())
                            .unwrap_or_default(),
                        ..NetworkAccountDraft::default()
                    },
                )
                .map_err(|errors| anyhow!("the {network:?} account: {errors:?}"))?;
                NetworkAccountRepository::save(
                    &self.db,
                    &NetworkAccount::new(owner, channel.id, *network, details),
                )?;
            }
            let format = match name {
                "Long Ahead" => VideoFormat::Long,
                _ => VideoFormat::Short,
            };
            let video = self.start(&channel, title, format)?;
            self.bardo
                .set_project_production(video.id, Some(ProductionMode::Economy))
                .map_err(|error| anyhow!("the mode of {title}: {error:?}"))?;
            let narration = self.narrate(&video, &said)?;
            self.plan(&video, &narration, each_sentence(3), |_| Shows::Still)?;
            made.insert(title.into(), json!(video.id.to_string()));
        }
        Ok(Value::Object(made))
    }

    /// Videos never opened in the editor: a Short whose idea has a first
    /// line, a long video with none, a Short whose first scene is a title,
    /// one with a long line in capitals and a film with a long credit, one
    /// with scenes still to come, and a loose video.
    fn opening(&mut self) -> anyhow::Result<Value> {
        let mut made = serde_json::Map::new();
        for (title, hook, format) in [
            (
                "The signal from a dead probe",
                "It had been dead for thirty years",
                VideoFormat::Short,
            ),
            ("How long a signal lasts", "", VideoFormat::Long),
            (
                "A year of silence",
                "Nobody heard it for a year",
                VideoFormat::Short,
            ),
            (
                "The reel in the archive",
                "THE SPACE AGENCY KEPT THIS REEL IN A BOX FOR FORTY YEARS AND NOBODY EVER ASKED TO WATCH IT",
                VideoFormat::Short,
            ),
        ] {
            let idea = ThemeIdea::opening_with(title, "", hook).valid()?;
            let theme = Theme::suggested(
                self.bardo.profile().id,
                self.space.id,
                Niche::new("space history").valid()?,
                idea,
                self.now,
                0,
                None,
            );
            self.db.save_themes(std::slice::from_ref(&theme))?;
            let video = self
                .bardo
                .approve_theme(theme.id)
                .map_err(|error| anyhow!("{title}: {error:?}"))?;
            let video = self
                .bardo
                .set_project_format(video.id, Some(format))
                .map_err(|error| anyhow!("{title}: {error:?}"))?;
            self.three_stills(&video)?;
            made.insert(title.into(), json!(video.id.to_string()));
        }
        let loose = self
            .bardo
            .start_loose_video(LooseVideoDraft {
                title: "A signal of nobody's".into(),
                angle: String::new(),
                copy_from: Some(self.space.id),
            })
            .map_err(|error| anyhow!("the loose video: {error}"))?;
        self.three_stills(&loose)?;
        // One whose second scene waits to be composed and its third for a
        // picture.
        let waits = self.start(&self.space, "Scenes still to come", VideoFormat::Short)?;
        let said: Vec<(String, u64)> = SENTENCES[..3]
            .iter()
            .map(|line| ((*line).to_owned(), 4_000))
            .collect();
        let narration = self.narrate(&waits, &said)?;
        let mut plan = self.plan(&waits, &narration, each_sentence(3), |index| match index {
            0 => Shows::Still,
            _ => Shows::Nothing,
        })?;
        let title = json!({
            "format": 1, "design": "title", "title": "The dish turns",
            "subtitle": "slowly",
        });
        let title = Composition::read(&title.to_string())
            .map_err(|error| anyhow!("the scene that waits: {error:?}"))?;
        plan.set_scene_composed(1, Some(title), self.now)
            .map_err(|error| anyhow!("the scene that waits: {error:?}"))?;
        self.db.save_scene_plan(&plan)?;
        // Its first scene has words of its own.
        let silence = self.video("A year of silence")?;
        self.composed(
            &silence,
            0,
            json!({
                "format": 1, "design": "title", "title": "A year of silence",
                "subtitle": "and then a voice",
            }),
        )?;
        // A film whose credit takes two rows on the screen.
        let reel = self.video("The reel in the archive")?;
        let dir = self.scratch("opening")?;
        let film = dir.join("Forty years in a box.mp4");
        let [picture, _] = flash_and_clap(6, "1280x720", 30);
        self.make(
            &[&picture],
            &[
                "-pix_fmt",
                "yuv420p",
                "-c:v",
                "libopenh264",
                "-b:v",
                "2500k",
            ],
            &film,
        )?;
        self.bardo
            .declared_import(reel.id)
            .map_err(|error| anyhow!("the declared imports: {error:?}"))?
            .run(
                &film,
                &DeclarationDraft {
                    basis: BasisKind::Permission,
                    detail: "The archive".into(),
                    credit_line: "Footage: The National Archive of Early Space Flight, \
                                  Collection of the Far Antennas, Reel 1968-114, restored frame by \
                                  frame in 2021 from the only print that is left"
                        .into(),
                    notice: String::new(),
                    confirmed: true,
                },
            )
            .map_err(|error| anyhow!("{}: {error:?}", film.display()))?;
        std::fs::remove_dir_all(&dir)?;
        Ok(Value::Object(made))
    }

    /// `video` narrated in three sentences of four seconds, with a still
    /// for each and no cut yet.
    fn three_stills(&self, video: &VideoProject) -> anyhow::Result<()> {
        let said: Vec<(String, u64)> = SENTENCES[..3]
            .iter()
            .map(|line| ((*line).to_owned(), 4_000))
            .collect();
        let narration = self.narrate(video, &said)?;
        self.plan(video, &narration, each_sentence(3), |_| Shows::Still)?;
        Ok(())
    }
}

/// A plan's draft of one drawn scene a sentence.
fn each_sentence(scenes: usize) -> PlanDraft {
    PlanDraft {
        cast: Vec::new(),
        places: Vec::new(),
        scenes: (0..scenes)
            .map(|first_sentence| SceneDraft {
                first_sentence,
                prompt: format!("What sentence {} tells", first_sentence + 1),
                ..SceneDraft::default()
            })
            .collect(),
        product: None,
        found: Vec::new(),
        composed: None,
        maps: false,
        custom: false,
    }
}

/// Words said by `speaker` over `seconds`, a sentence every six seconds.
fn spoken(seconds: std::ops::Range<u64>, speaker: u32) -> Vec<ReadWord> {
    let words = SENTENCES.iter().flat_map(|line| line.split_whitespace());
    (seconds.start * 2..seconds.end * 2)
        .zip(words.cycle())
        .map(|(half, word)| ReadWord {
            text: word.into(),
            start: Duration::from_millis(half * 500),
            end: Duration::from_millis(half * 500 + 420),
            speaker: Some(speaker),
        })
        .collect()
}

const COUNTED: [&str; 10] = [
    "One", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
];

const SENTENCES: [&str; 6] = [
    "The antenna turns slowly and waits for an answer.",
    "For a year nobody heard anything from the other side of the sky.",
    "Then one engineer noticed a pattern in the noise.",
    "It was weaker than a watch and older than the building.",
    "They moved one dish by a hair and listened again.",
    "The voice was there, and it was still counting.",
];
