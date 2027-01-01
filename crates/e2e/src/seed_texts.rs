//! `seed-texts`: what the journeys of the script and of the narration need
//! beside the showcase, each a state they could not reach by hand in
//! minutes: a narration whose reading goes wrong, a script of 1,500 words
//! with notes from its start to its end, and two channels with videos
//! already made.

use std::time::{Duration, SystemTime};

use anyhow::{Context as _, anyhow};
use bardo_app::Bardo;
use bardo_domain::*;
use bardo_media::mp3;
use bardo_storage::{DataPaths, Database};
use serde::Deserialize;
use serde_json::{Value, json};

/// The narrations `e2e/qa/cassettes/answers/voices.py` reads aloud.
const COIN: &str = include_str!("../../../e2e/qa/cassettes/answers/voice/coin.json");
const COIN_MP3: &[u8] = include_bytes!("../../../e2e/qa/cassettes/media/voice-coin.mp3");
const NEPTUNE: &str = include_str!("../../../e2e/qa/cassettes/answers/neptune.txt");
const NEPTUNE_MP3: [&[u8]; 2] = [
    include_bytes!("../../../e2e/qa/cassettes/media/voice-neptune-1.mp3"),
    include_bytes!("../../../e2e/qa/cassettes/media/voice-neptune-2.mp3"),
];
const CLIP: &[u8] = include_bytes!("../../../e2e/qa/cassettes/media/clip-8s-tall.mp4");
const NEPTUNE_TIMES: [&str; 2] = [
    include_str!("../../../e2e/qa/cassettes/answers/voice/elevenlabs-neptune-1.http"),
    include_str!("../../../e2e/qa/cassettes/answers/voice/elevenlabs-neptune-2.http"),
];

/// How the second and the third made video of "Salt and Smoke" begin.
const SAME_OPENING: &str =
    "Most people salt their steak at the worst possible moment of the whole evening.";

/// A text and when each of its letters is said, in seconds.
#[derive(Deserialize)]
struct Read {
    text: String,
    letters: Vec<Said>,
}

/// An ElevenLabs answer, as far as it says when each letter is said.
#[derive(Deserialize)]
struct Answer {
    alignment: Times,
}

#[derive(Deserialize)]
struct Times {
    characters: Vec<String>,
    character_start_times_seconds: Vec<f64>,
    character_end_times_seconds: Vec<f64>,
}

struct Seed<'a> {
    bardo: &'a Bardo,
    db: Database,
    now: SystemTime,
}

pub fn seed_texts(bardo: &Bardo, paths: &DataPaths) -> anyhow::Result<Value> {
    let seed = Seed {
        bardo,
        db: Database::open(&paths.database)?,
        now: SystemTime::now(),
    };
    let space = seed
        .bardo
        .channels()?
        .into_iter()
        .find(|channel| channel.details.name() == "Space Archives")
        .context("seed-texts goes after seed-showcase")?;
    let coin = seed.coin(&space)?;
    let neptune = seed.neptune(&space)?;
    let kitchen = seed
        .bardo
        .projects()?
        .into_iter()
        .find(|project| project.details.name() == "Kitchen Lab")
        .context("the showcase has no Kitchen Lab")?;
    let salt = seed.channel(
        kitchen.id,
        "Salt and Smoke",
        "home cooking",
        space.details.default_persona(),
    )?;
    for (n, (title, opening)) in [
        (
            "The pan that never needs washing",
            "A cast iron pan can outlive the cook, the kitchen and the house around it.",
        ),
        ("When to salt a steak", SAME_OPENING),
        ("Why your steak is grey", SAME_OPENING),
    ]
    .into_iter()
    .enumerate()
    {
        let video = seed.video(&salt, title, None, 20 - n as u32)?;
        seed.script(
            &video,
            &format!("{opening} This is what to do instead, and it takes a minute."),
        )?;
        seed.rendered(&video, &salt)?;
    }
    let waiting = seed.video(&salt, "Smoke without a smoker", None, 2)?;
    seed.script(&waiting, "You can smoke a fish with a wok, some rice and a spoon of tea leaves. Open a window first.")?;
    seed.video(&salt, "The knife you are ruining", None, 1)?;
    // Six alike: what the editor says of a channel that repeats itself.
    let facts = seed.channel(
        kitchen.id,
        "Seven Facts",
        "kitchen facts",
        space.details.default_persona(),
    )?;
    for (n, food) in ["honey", "salt", "garlic", "coffee", "vinegar", "butter"]
        .into_iter()
        .enumerate()
    {
        let video = seed.video(
            &facts,
            &format!("7 facts about {food} you did not know"),
            None,
            12 - n as u32,
        )?;
        seed.script(
            &video,
            &format!("Did you know these seven facts about the {food} in your kitchen? Number one: it was once used as money."),
        )?;
        if n < 5 {
            seed.rendered(&video, &facts)?;
        } else {
            // The file a render of it would leave, for the journey that
            // gives it one with `set`.
            let folder = seed.bardo.video_folder(video.id);
            std::fs::create_dir_all(&folder)?;
            std::fs::write(folder.join("render-youtube.mp4"), CLIP)?;
        }
    }
    Ok(json!({ "coin": coin.to_string(), "neptune": neptune.to_string() }))
}

/// `seed-recording`: a long video narrated by a recording of over forty
/// minutes, longer than one request to a transcriber takes: the sound of
/// Neptune's narration over and over, in three stretches of 14:29.
pub fn seed_recording(bardo: &Bardo, paths: &DataPaths) -> anyhow::Result<Value> {
    let seed = Seed {
        bardo,
        db: Database::open(&paths.database)?,
        now: SystemTime::now(),
    };
    let space = seed
        .bardo
        .channels()?
        .into_iter()
        .find(|channel| channel.details.name() == "Space Archives")
        .context("seed-recording goes after seed-showcase")?;
    let video = seed.video(
        &space,
        "Forty minutes at Neptune",
        Some(VideoFormat::Long),
        1,
    )?;
    let (letters, sound) = read_neptune(&[0, 1, 0].repeat(3))?;
    let text: String = letters.iter().map(|(text, _, _)| text.as_str()).collect();
    seed.script(&video, &text)?;
    seed.narration(
        &video,
        &text,
        letters,
        &sound,
        NarrationSource::Imported {
            file_name: "forty minutes.mp3".into(),
            aligner: Provider::ElevenLabs,
            model: "scribe_v2".into(),
        },
    )?;
    Ok(json!({ "video": video.id.to_string() }))
}

/// The source of a narration the showcase's narrator read.
fn read_aloud(text: &str) -> anyhow::Result<NarrationSource> {
    Ok(NarrationSource::Generated {
        voice: VoiceRef::new(
            Provider::ElevenLabs,
            "e2eVoiceArchivist01",
            "Archivist (made up)",
        )?,
        presets: GenerationPresets::default(),
        model: "eleven_multilingual_v2".into(),
        billed_characters: text.chars().count() as u64,
    })
}

/// A word and when it is said, from and to, in seconds.
type Said = (String, f64, f64);

/// The parts of Neptune's narration named by `parts`, one after the other:
/// when each letter is said, and the sound.
fn read_neptune(parts: &[usize]) -> anyhow::Result<(Vec<Said>, Vec<u8>)> {
    let mut letters: Vec<Said> = Vec::new();
    for &part in parts {
        let (answer, sound) = (NEPTUNE_TIMES[part], NEPTUNE_MP3[part]);
        let body = answer
            .split_once("\n\n")
            .context("an answer with no body")?
            .1;
        let times = serde_json::from_str::<Answer>(body)?.alignment;
        // What parts the two is of the script and of neither part.
        let from = letters.last().map_or(0., |(_, _, end)| *end);
        if from > 0. {
            letters.extend(["\n", "\n"].map(|gap| (gap.to_owned(), from, from)));
        }
        let ends = times.character_end_times_seconds;
        letters.extend(
            times
                .characters
                .into_iter()
                .zip(times.character_start_times_seconds.into_iter().zip(ends))
                .map(|(letter, (start, end))| (letter, from + start, from + end)),
        );
        // The next part begins where the sound of this one ends.
        let length = mp3::frames(sound)?.duration().as_secs_f64();
        if let Some(last) = letters.last_mut() {
            last.2 = from + length;
        }
    }
    let sounds: Vec<&[u8]> = parts.iter().map(|&part| NEPTUNE_MP3[part]).collect();
    Ok((letters, mp3::join(&sounds)?.bytes))
}

/// `block-world`: a file where the World folder of Archives was, so that
/// no picture of the World can be kept, as in a folder that takes no
/// files.
pub fn block_world(bardo: &Bardo) -> anyhow::Result<Value> {
    let archives = bardo
        .projects()?
        .into_iter()
        .find(|project| project.details.name() == "Archives")
        .context("block-world goes after seed-showcase")?;
    let folder = bardo
        .project_folder(archives.id)
        .context("Archives has no folder")?
        .join("World");
    std::fs::rename(&folder, folder.with_file_name("World before"))?;
    std::fs::write(&folder, "")?;
    Ok(json!({ "blocked": folder }))
}

/// `seed-world`: more characters, places and objects in Archives than a
/// video may pick, one of the objects the captain's own.
pub fn seed_world(bardo: &Bardo) -> anyhow::Result<Value> {
    let archives = bardo
        .projects()?
        .into_iter()
        .find(|project| project.details.name() == "Archives")
        .context("seed-world goes after seed-showcase")?;
    let captain = bardo
        .world(Some(archives.id), false)
        .map_err(|error| anyhow!("{error:?}"))?
        .into_iter()
        .find(|card| card.character.name() == "Captain Vega")
        .context("Archives has no Captain Vega")?
        .character
        .id;
    let mut made = 0;
    for (kind, items) in [
        (
            WorldKind::Character,
            &[
                ("Ada Quill", "A young radio operator with round glasses"),
                ("The keeper", "An old man in a yellow oilskin coat"),
            ] as &[_],
        ),
        (
            WorldKind::Place,
            &[
                ("The dish", "A white antenna dish on a dry plain at dusk"),
                (
                    "The archive",
                    "A long room of steel drawers under green lamps",
                ),
                ("The pier", "A wooden pier in fog with one lit lantern"),
            ],
        ),
        (
            WorldKind::Object,
            &[
                (
                    "Flight log",
                    "A worn blue notebook held shut by a rubber band",
                ),
                ("Golden record", "A golden disc with engraved lines"),
                ("Headphones", "Heavy black headphones with a coiled cord"),
                ("Red lamp", "A small red desk lamp with a dented shade"),
                ("Star chart", "A folded paper chart of the southern sky"),
                ("Tea glass", "A tea glass in a steel holder"),
            ],
        ),
    ] {
        for (name, appearance) in items {
            let item = bardo
                .create_world_item(
                    Some(archives.id),
                    kind,
                    WorldItemDraft {
                        name: (*name).into(),
                        appearance: (*appearance).into(),
                        ..WorldItemDraft::default()
                    },
                )
                .map_err(|error| anyhow!("{error:?}"))?;
            made += 1;
            if *name == "Flight log" {
                bardo
                    .set_belongs_to(item.id, Some(captain))
                    .map_err(|error| anyhow!("{error:?}"))?;
            }
        }
    }
    Ok(json!({ "world_items": made }))
}

impl Seed<'_> {
    fn channel(
        &self,
        project: ProjectId,
        name: &str,
        niche: &str,
        narrator: Option<PersonaId>,
    ) -> anyhow::Result<Channel> {
        let details = ChannelDetails::validate(ChannelDraft {
            name: name.into(),
            niche: niche.into(),
            language: ContentLanguage::English,
            country: Country::UnitedStates,
            default_persona: narrator,
            ..ChannelDraft::default()
        })
        .map_err(|errors| anyhow!("a channel: {errors:?}"))?;
        let channel = Channel::new(self.bardo.profile().id, project, details);
        ChannelRepository::save(&self.db, &channel)?;
        let account = NetworkAccountDetails::validate(
            Network::YouTube,
            NetworkAccountDraft {
                handle: format!("@{}", name.to_lowercase().replace(' ', "")),
                ..NetworkAccountDraft::default()
            },
        )
        .map_err(|errors| anyhow!("an account: {errors:?}"))?;
        NetworkAccountRepository::save(
            &self.db,
            &NetworkAccount::new(channel.owner, channel.id, Network::YouTube, account),
        )?;
        Ok(channel)
    }

    fn video(
        &self,
        channel: &Channel,
        title: &str,
        format: Option<VideoFormat>,
        days_ago: u32,
    ) -> anyhow::Result<VideoProject> {
        let at = self.now - Duration::from_secs(24 * 3600) * days_ago;
        let mut theme = Theme::suggested(
            channel.owner,
            channel.id,
            Niche::new(channel.details.niche()).map_err(|error| anyhow!("{error:?}"))?,
            ThemeIdea::new(title, "").map_err(|error| anyhow!("{error:?}"))?,
            at,
            0,
            None,
        );
        self.db.save_themes(std::slice::from_ref(&theme))?;
        let mut video = theme.approve(at)?;
        video.created_at = at;
        video.format = format;
        self.db.start_project(&theme, &video)?;
        Ok(video)
    }

    fn script(&self, video: &VideoProject, text: &str) -> anyhow::Result<()> {
        let template = self.bardo.current_template(TemplateKind::Script)?;
        let generated = GeneratedScript::new(Generation {
            id: GenerationId::new(),
            owner: video.owner,
            project: video.id,
            provider: Provider::Claude,
            model: "claude-opus-5-6".into(),
            template: TemplateUsed {
                id: template.id,
                number: 1,
            },
            instructions: String::new(),
            prompt: "recorded fixture".into(),
            output: text.into(),
            usage: TokenUsage::default(),
            generated_at: self.now,
            job: None,
        })
        .map_err(|error| anyhow!("a script: {error:?}"))?;
        self.db.save_script(&Script::first(generated, self.now))?;
        Ok(())
    }

    fn narration(
        &self,
        video: &VideoProject,
        text: &str,
        letters: Vec<Said>,
        sound: &[u8],
        source: NarrationSource,
    ) -> anyhow::Result<()> {
        let folder = self.bardo.video_folder(video.id);
        std::fs::create_dir_all(&folder)?;
        std::fs::write(folder.join("narration-1.mp3"), sound)?;
        let alignment = Alignment {
            chars: letters
                .into_iter()
                .map(|(text, start, end)| CharTiming {
                    text,
                    start: Duration::from_secs_f64(start),
                    end: Duration::from_secs_f64(end),
                })
                .collect(),
        };
        self.db.save_narration(&Narration {
            id: NarrationId::new(),
            project: video.id,
            owner: video.owner,
            text: ScriptText::new(text).map_err(|error| anyhow!("{error:?}"))?,
            source,
            audio_file: "narration-1.mp3".into(),
            duration: mp3::frames(sound)?.duration(),
            words: WordTimings::from_alignment(text, &alignment),
            generated_at: self.now,
            job: None,
        })?;
        Ok(())
    }

    /// A narration read with a word skipped, one twice, one in another's
    /// place, a sentence cut and a silence, of a script with breaks of its
    /// own.
    fn coin(&self, channel: &Channel) -> anyhow::Result<VideoProjectId> {
        let read: Read = serde_json::from_str(COIN)?;
        let video = self.video(channel, "The cent that should not exist", None, 3)?;
        self.script(&video, &read.text)?;
        self.narration(
            &video,
            &read.text,
            read.letters,
            COIN_MP3,
            read_aloud(&read.text)?,
        )?;
        Ok(video.id)
    }

    /// A long video: a script of 1,500 words, both of its checks with notes
    /// near its start, its middle and its end, and a narration of minutes
    /// read in two parts.
    fn neptune(&self, channel: &Channel) -> anyhow::Result<VideoProjectId> {
        let video = self.video(
            channel,
            "One night over Neptune",
            Some(VideoFormat::Long),
            2,
        )?;
        let text = NEPTUNE.trim_end();
        self.script(&video, text)?;
        let (letters, sound) = read_neptune(&[0, 1])?;
        self.narration(&video, text, letters, &sound, read_aloud(text)?)?;

        let script = ScriptText::new(text).map_err(|error| anyhow!("{error:?}"))?;
        let sentences = script.sentences();
        let place = |words: &str| {
            sentences
                .iter()
                .position(|sentence| sentence.contains(words))
                .with_context(|| format!("no sentence says {words:?}"))
        };
        let note = |place, kind, weight, what: &str, why: &str, mend: &str| Finding {
            place: Some(place),
            kind: Some(kind),
            weight,
            what: what.into(),
            why: why.into(),
            mend: mend.into(),
            dismissed: false,
            heard: None,
        };
        let middle = sentences.len() / 2;
        let end = sentences.len() - 2;
        ContentReviewRepository::save_review(
            &self.db,
            &ContentReview {
                thing: ReviewedThing::script(video.id, CheckedScript::Current),
                subject: text.to_owned(),
                findings: vec![
                    note(
                        2,
                        FindingKind::HardToSay,
                        FindingWeight::Serious,
                        "Two numbers meet in one breath.",
                        "Read aloud, the second is lost.",
                        "Give each a sentence of its own.",
                    ),
                    note(
                        middle,
                        FindingKind::Order,
                        FindingWeight::Minor,
                        "The answer comes before its question.",
                        "Nobody was waiting for it yet.",
                        "Ask first.",
                    ),
                    note(
                        end,
                        FindingKind::Repetition,
                        FindingWeight::Minor,
                        "The ending says again what the part before it said.",
                        "The last line is the one people keep.",
                        "Keep one of the two.",
                    ),
                ],
                reviewed_at: self.now,
                model: "gpt-6.2-sol".into(),
                job: None,
            },
        )?;
        let mut dossier = Dossier::new(video.id, Marks::of(&[Mark::Fact]), self.now)?;
        let fact = EntryDraft {
            mark: Mark::Fact,
            kind: EntryKind::Event,
            name: "The flyby".into(),
            when: "August 1989".into(),
            text: "Voyager 2 passed Neptune on 25 August 1989, the only probe that ever did."
                .into(),
            address: String::new(),
        }
        .check()
        .map_err(|errors| anyhow!("a dossier entry: {errors:?}"))?;
        dossier.add_typed(fact, self.now)?;
        self.db.save_dossier(&dossier)?;
        let states = |sentence, says: &str| DossierStatement {
            sentence: Some(sentence),
            says: says.into(),
            framed: StatementFrame::AsTrue,
            backed_by: None,
        };
        self.db.save_dossier_check(&DossierCheck {
            project: video.id,
            of: CheckedScript::Current,
            text: text.to_owned(),
            entries: checked_entries_text(&dossier.check_entries()),
            statements: vec![
                states(place("1989")?, "the year of the last visit"),
                states(middle + 3, "what the camera saw"),
                states(
                    place("forty thousand years")?,
                    "where it will be in forty thousand years",
                ),
            ],
            checked_at: self.now,
            model: "claude-opus-5-6".into(),
            job: None,
        })?;
        Ok(video.id)
    }

    fn rendered(&self, video: &VideoProject, channel: &Channel) -> anyhow::Result<()> {
        let account = NetworkAccountRepository::list(&self.db, channel.id)?
            .into_iter()
            .next()
            .context("the channel has no account")?;
        self.db.save_render(&Render {
            id: RenderId::new(),
            owner: video.owner,
            project: video.id,
            account: account.id,
            network: account.network,
            preset: account.network.render_preset(VideoFormat::Short),
            file: "render-youtube.mp4".into(),
            encoder: "libopenh264".into(),
            duration: Duration::from_secs(45),
            size_bytes: 9_000_000,
            loudness: None,
            cut: "seeded".into(),
            timing: None,
            credits: RenderedCredits::default(),
            excerpts: None,
            graphics: None,
            job: None,
            warnings: Vec::new(),
            shows: Vec::new(),
            rendered_at: self.now,
        })?;
        Ok(())
    }
}
