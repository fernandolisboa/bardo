//! The variety notice (#476): how alike a video and its channel's last
//! ones are, on the Overview and in the upload and export reviews, beside
//! the reuse notice. It reads what Bardo already stores, asks no model and
//! never blocks: a video that cannot be read shows no notice, and stops
//! nothing.
//!
//! The channel's last videos are the ones already **made**: rendered, or
//! posted. A video still being written says little of the channel. Ads and
//! highlights are neither compared nor compared with: an ad's variations
//! are alike on purpose, and a highlight has no script, template or scenes
//! of its own.

use bardo_domain::{
    ChannelId, ExportRepository as _, LookBack, RepositoryError, UserProfile, Variety,
    VarietyAspect, VarietyThreshold, VideoProject, VideoProjectId, VideoTraits,
};

use crate::stages::publish_opens;
use crate::{AppError, Bardo, Stage};

/// A video much like its channel's last ones, as a notice shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VarietyNotice {
    pub video: VideoProjectId,
    pub variety: Variety,
    /// The share above which the notice shows.
    pub threshold: VarietyThreshold,
    /// Whether the video's Publish stage opens: it waits for a render.
    pub publish_opens: bool,
}

impl VarietyNotice {
    /// Where what repeats in `aspect` is changed; `None` while the stage
    /// it is on is locked.
    pub fn place_of(&self, aspect: VarietyAspect) -> Option<VarietyPlace> {
        Some(VarietyPlace::of(aspect))
            .filter(|place| self.publish_opens || *place != VarietyPlace::Stage(Stage::Publish))
    }
}

/// Where what repeats is changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VarietyPlace {
    /// A stage of the video.
    Stage(Stage),
    /// The settings of the video, under its header.
    VideoSettings,
    /// The Templates screen.
    Templates,
}

impl VarietyPlace {
    pub fn of(aspect: VarietyAspect) -> VarietyPlace {
        match aspect {
            VarietyAspect::Template => VarietyPlace::Templates,
            VarietyAspect::VisualStyle => VarietyPlace::VideoSettings,
            // The music prompt is written under the script.
            VarietyAspect::ScriptLength | VarietyAspect::ScriptOpening | VarietyAspect::Music => {
                VarietyPlace::Stage(Stage::Script)
            }
            VarietyAspect::SceneCount | VarietyAspect::SceneKinds => {
                VarietyPlace::Stage(Stage::Scenes)
            }
            VarietyAspect::TitleOpening | VarietyAspect::ThumbnailLook => {
                VarietyPlace::Stage(Stage::Publish)
            }
        }
    }
}

impl Bardo {
    /// The share of what is compared that may repeat before the notice
    /// shows (75% unless changed in Settings › Dossier).
    pub fn variety_threshold(&self) -> VarietyThreshold {
        self.profile.variety_threshold
    }

    /// How many of the channel's last videos a video is compared with (5
    /// unless changed in Settings › Dossier).
    pub fn variety_look_back(&self) -> LookBack {
        self.profile.variety_look_back
    }

    /// Sets the variety threshold, to the nearest one the form offers.
    pub fn set_variety_threshold(&mut self, percent: i64) -> Result<(), AppError> {
        self.save_variety(UserProfile {
            variety_threshold: VarietyThreshold::new(percent),
            ..self.profile.clone()
        })
    }

    /// Sets how many videos the notice looks back on, within its range.
    pub fn set_variety_look_back(&mut self, videos: i64) -> Result<(), AppError> {
        self.save_variety(UserProfile {
            variety_look_back: LookBack::new(videos),
            ..self.profile.clone()
        })
    }

    fn save_variety(&mut self, updated: UserProfile) -> Result<(), AppError> {
        self.profiles.save(&updated)?;
        self.profile = updated;
        Ok(())
    }

    /// `video`'s notice: `None` while it is varied enough, while its
    /// channel has fewer made videos than the look-back, and when anything
    /// cannot be read.
    pub(crate) fn variety_of(&self, video: &VideoProject) -> Option<VarietyNotice> {
        self.newest_alike(&[video])
    }

    /// The notice of the first of `videos` (one channel's, newest first)
    /// that has enough to compare, when it is much like the channel's
    /// last ones: what the Overview says of a channel.
    pub(crate) fn newest_alike(&self, videos: &[&VideoProject]) -> Option<VarietyNotice> {
        self.read_alike(videos).unwrap_or_else(|error| {
            tracing::warn!("a channel's videos could not be compared: {error}");
            None
        })
    }

    fn read_alike(
        &self,
        videos: &[&VideoProject],
    ) -> Result<Option<VarietyNotice>, RepositoryError> {
        let mut videos = videos.iter().filter(|video| is_compared(video)).peekable();
        let Some(channel) = videos.peek().and_then(|video| video.channel) else {
            return Ok(None);
        };
        // One more than the look-back: a video is not compared with itself.
        let look_back = self.variety_look_back();
        let made = self.last_made(channel, look_back.videos() + 1)?;
        if made.len() < look_back.videos() {
            return Ok(None);
        }
        let made = made
            .iter()
            .map(|video| Ok((video.id, self.traits_of(video)?)))
            .collect::<Result<Vec<_>, RepositoryError>>()?;
        for video in videos {
            let (own, last): (Vec<_>, Vec<_>) =
                made.iter().cloned().partition(|(id, _)| *id == video.id);
            let last: Vec<VideoTraits> = last.into_iter().map(|(_, traits)| traits).collect();
            let traits = match own.into_iter().next() {
                Some((_, traits)) => traits,
                None => self.traits_of(video)?,
            };
            let Some(variety) = Variety::of(&traits, &last, look_back) else {
                continue;
            };
            let threshold = self.variety_threshold();
            return Ok(variety.over(threshold).then(|| VarietyNotice {
                video: video.id,
                variety,
                threshold,
                publish_opens: self.publish_opens(video.id),
            }));
        }
        Ok(None)
    }

    /// The channel's last made videos that are compared, newest first, at
    /// most `limit`.
    fn last_made(
        &self,
        channel: ChannelId,
        limit: usize,
    ) -> Result<Vec<VideoProject>, RepositoryError> {
        let mut made: Vec<VideoProject> = Vec::new();
        let archived = self.archived_videos();
        for other in self.themes.projects(channel)? {
            if made.len() >= limit {
                break;
            }
            if is_compared(&other) && self.is_made(other.id, archived.contains(&other.id))? {
                made.push(other);
            }
        }
        Ok(made)
    }

    /// The first words of the scripts of the videos `video` is compared
    /// with, newest first and each once: what its own script does not open
    /// with (#852). Unlike the notice, one made video is enough. Empty for
    /// a loose video and for a channel with none made.
    pub(crate) fn past_openings(
        &self,
        video: &VideoProject,
    ) -> Result<Vec<String>, RepositoryError> {
        let Some(channel) = video.channel else {
            return Ok(Vec::new());
        };
        let look_back = self.variety_look_back().videos();
        // One more: a video written again is not told of itself.
        let made = self.last_made(channel, look_back + 1)?;
        let mut openings = Vec::new();
        for other in made
            .iter()
            .filter(|other| other.id != video.id)
            .take(look_back)
        {
            let Some(script) = self.scripts.script(other.id)? else {
                continue;
            };
            let opening = first_words(script.text().as_str());
            if !opening.is_empty() && !openings.contains(&opening) {
                openings.push(opening);
            }
        }
        Ok(openings)
    }

    /// Whether the Publish stage of `video` opens, as its stage strip has
    /// it.
    fn publish_opens(&self, video: VideoProjectId) -> bool {
        self.export_summary(video)
            .is_ok_and(|exports| publish_opens(&exports))
    }

    /// Whether a video is one of its channel's made ones: posted, or
    /// rendered and not put away.
    fn is_made(&self, video: VideoProjectId, archived: bool) -> Result<bool, RepositoryError> {
        if !archived && !self.renders.renders(video)?.is_empty() {
            return Ok(true);
        }
        let publications = self.publications.publications(video)?;
        Ok(publications.iter().any(|post| post.is_posted()))
    }

    /// What is compared of `video`, read from what is stored of it.
    fn traits_of(&self, video: &VideoProject) -> Result<VideoTraits, RepositoryError> {
        let script = self.scripts.script(video.id)?;
        let plan = self.scene_plans.scene_plan(video.id)?;
        let metadata = self.exports.video_metadata(video.id)?;
        // What viewers read: the first network's title, else the working
        // one the video started with.
        let title = metadata
            .iter()
            .map(|metadata| metadata.title())
            .find(|title| !title.trim().is_empty())
            .unwrap_or(&video.title);
        let thumbnail = self.thumbnails.thumbnail(video.id)?;
        let music = self.music_prompts.music_prompt(video.id)?;
        Ok(VideoTraits::of(
            script.as_ref(),
            plan.as_ref(),
            self.video_look(video)?,
            title,
            thumbnail.as_ref(),
            music.as_ref().map(|music| music.text()),
        ))
    }
}

/// How many words of a script tell how it opens, and the most characters
/// they take: some languages write no spaces.
const OPENING_WORDS: usize = 12;
const OPENING_CHARS: usize = 100;

/// The first words of `text` on one line, with "…" where they are cut.
fn first_words(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().take(OPENING_WORDS + 1).collect();
    let line = words[..words.len().min(OPENING_WORDS)].join(" ");
    let mut opening: String = line.chars().take(OPENING_CHARS).collect();
    if words.len() > OPENING_WORDS || opening.len() < line.len() {
        opening.push('…');
    }
    opening
}

/// Whether `video` is one the notice is about: a channel's own video,
/// neither an ad nor a highlight.
fn is_compared(video: &VideoProject) -> bool {
    video.channel.is_some() && !video.is_ad() && !video.is_highlight()
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use bardo_domain::{
        GeneratedScript, Generation, GenerationId, Niche, RenderId, RenderRepository as _, Script,
        ScriptRepository as _, TemplateKind, Theme, ThemeIdea, ThemeRepository as _,
    };

    use super::*;
    use crate::export::tests::{Setup, rendered};

    /// Another video of the setup's channel, `n` minutes newer: a copy of
    /// its script that opens with `opening`.
    fn another(s: &Setup, title: &str, opening: &str, n: u64) -> VideoProject {
        let now = SystemTime::now() + Duration::from_secs(60 * n);
        let channel = s.project.channel.unwrap();
        let mut theme = Theme::suggested(
            s.app.profile().id,
            channel,
            Niche::new("space history").unwrap(),
            ThemeIdea::new(title, "").unwrap(),
            now,
            0,
            None,
        );
        let video = theme.approve(now).unwrap();
        s.h.db.start_project(&theme, &video).unwrap();
        let script = s.h.db.script(s.project.id).unwrap().unwrap();
        let first = script.source().generation();
        let generation = Generation {
            id: GenerationId::new(),
            project: video.id,
            output: format!("{opening} {}", first.output),
            job: None,
            ..first.clone()
        };
        let script = Script::first(GeneratedScript::new(generation).unwrap(), now);
        s.h.db.save_script(&script).unwrap();
        video
    }

    fn render(s: &Setup, video: &VideoProject) {
        let made = s.h.db.renders(s.project.id).unwrap().remove(0);
        s.h.db
            .save_render(&bardo_domain::Render {
                id: RenderId::new(),
                project: video.id,
                ..made
            })
            .unwrap();
    }

    /// Three made videos that open alike, and one more on the way.
    fn alike() -> (Setup, Vec<VideoProject>, VideoProject) {
        let mut s = rendered();
        s.app.set_variety_look_back(3).unwrap();
        let made: Vec<_> = (1..=3)
            .map(|n| {
                let video = another(&s, &format!("{n} facts about Mars"), "Did you know that", n);
                render(&s, &video);
                video
            })
            .collect();
        let next = another(&s, "9 facts about Mars", "Did you know that", 4);
        (s, made, next)
    }

    #[test]
    fn a_script_is_told_how_the_last_videos_opened_and_not_its_own_opening() {
        let (s, made, next) = alike();
        // Three open the same way, so it is said once; the setup's own
        // rendered video is past the look-back of three.
        let openings = s.app.past_openings(&next).unwrap();
        assert_eq!(openings.len(), 1, "{openings:?}");
        assert!(openings[0].starts_with("Did you know that"), "{openings:?}");
        // A made video written again is not told of itself: the setup's
        // video takes its place.
        let again = s.app.past_openings(&made[0]).unwrap();
        assert_eq!(again.len(), 2, "{again:?}");
        // The request carries them, and a video on the way is none of them.
        let template = s.app.current_template(TemplateKind::Script).unwrap();
        let (sent, _) = s.app.render_script(&next, &template, None).unwrap();
        assert!(
            sent.prompt.contains(&format!("- {}\n", openings[0])),
            "{}",
            sent.prompt
        );
    }

    #[test]
    fn one_made_video_is_enough_and_a_channel_with_none_has_no_openings() {
        let s = rendered();
        assert_eq!(
            s.app.past_openings(&s.project).unwrap(),
            Vec::<String>::new()
        );
        let next = another(&s, "Next", "Another way", 1);
        assert_eq!(s.app.past_openings(&next).unwrap().len(), 1);
        // Not rendered or posted: it says little of the channel.
        let template = s.app.current_template(TemplateKind::Script).unwrap();
        let (sent, _) = s.app.render_script(&s.project, &template, None).unwrap();
        assert!(sent.prompt.contains(":\nnone yet\n"), "{}", sent.prompt);
        // A loose video has no channel to repeat.
        let loose = VideoProject {
            channel: None,
            ..next
        };
        assert!(s.app.past_openings(&loose).unwrap().is_empty());
    }

    #[test]
    fn an_opening_is_twelve_words_on_one_line_at_most() {
        assert_eq!(first_words("Two\n\nwords."), "Two words.");
        assert_eq!(
            first_words("1 2 3 4 5 6 7 8 9 10 11 12 13"),
            "1 2 3 4 5 6 7 8 9 10 11 12…"
        );
        assert_eq!(
            first_words("1 2 3 4 5 6 7 8 9 10 11 12").chars().last(),
            Some('2')
        );
        let unspaced = "あ".repeat(300);
        assert_eq!(first_words(&unspaced).chars().count(), OPENING_CHARS + 1);
        assert_eq!(first_words("  "), "");
    }

    #[test]
    fn a_video_much_like_the_last_ones_says_what_repeats() {
        let (s, _, next) = alike();
        let notice = s.app.variety_of(&next).unwrap();
        assert_eq!(notice.video, next.id);
        assert_eq!(notice.threshold, VarietyThreshold::DEFAULT);
        let repeated: Vec<_> = notice
            .variety
            .repeated
            .iter()
            .map(|one| one.aspect)
            .collect();
        assert_eq!(
            repeated,
            [
                VarietyAspect::Template,
                VarietyAspect::ScriptLength,
                VarietyAspect::VisualStyle,
                VarietyAspect::ScriptOpening,
                VarietyAspect::TitleOpening,
            ]
        );
        assert!(notice.variety.repeated.iter().all(|one| one.videos == 3));
        // Its title is changed on Publish, which waits for a render.
        assert_eq!(notice.place_of(VarietyAspect::TitleOpening), None);
        assert_eq!(notice.place_of(VarietyAspect::ThumbnailLook), None);
        assert_eq!(
            notice.place_of(VarietyAspect::ScriptOpening),
            Some(VarietyPlace::Stage(Stage::Script))
        );
        // The Overview says it of the channel's newest video in progress.
        assert_eq!(s.app.overview().unwrap().alike, [notice]);
    }

    #[test]
    fn the_export_and_upload_reviews_carry_the_notice() {
        let (mut s, _, _) = alike();
        // The rendered one opens another way: with its own scenes, five of
        // eight things are its own.
        let view = s.app.export_view(s.project.id).unwrap();
        assert_eq!(view.variety, None);
        s.app.set_variety_threshold(50).unwrap();
        // And once it opens as the others do, the reviews say it.
        let mut script = s.h.db.script(s.project.id).unwrap().unwrap();
        let text = format!("Did you know that {}", script.text().as_str());
        script.edit(
            bardo_domain::ScriptText::new(&text).unwrap(),
            SystemTime::now(),
        );
        s.h.db.save_script(&script).unwrap();
        let view = s.app.export_view(s.project.id).unwrap();
        let notice = view.variety.clone().unwrap();
        assert_eq!(notice.video, s.project.id);
        assert_eq!(
            notice.place_of(VarietyAspect::TitleOpening),
            Some(VarietyPlace::Stage(Stage::Publish)),
            "rendered"
        );
        let review = s
            .app
            .upload_review(s.project.id, bardo_domain::Network::YouTube);
        assert_eq!(review.unwrap().variety, Some(notice));
    }

    #[test]
    fn fewer_made_videos_than_the_look_back_show_nothing() {
        let (mut s, made, next) = alike();
        // Four are made: the setup's and three more.
        s.app.set_variety_look_back(5).unwrap();
        assert_eq!(s.app.variety_of(&next), None);
        assert!(s.app.overview().unwrap().alike.is_empty());
        // A video still being written is not one of the channel's last.
        another(&s, "5 facts about Mars", "Did you know that", 5);
        assert_eq!(s.app.variety_of(&next), None);
        s.app.set_variety_look_back(4).unwrap();
        assert!(s.app.variety_of(&next).is_some());
        // Nor does a video count itself.
        assert_eq!(s.app.variety_of(&made[2]), None);
    }

    #[test]
    fn a_higher_threshold_asks_for_more_to_repeat() {
        let (mut s, _, mut next) = alike();
        next.title = "Olympus Mons, the highest".to_owned();
        assert!(s.app.variety_of(&next).is_some(), "four of five repeat");
        s.app.set_variety_threshold(80).unwrap();
        assert_eq!(s.app.variety_of(&next), None);
    }

    #[test]
    fn ads_highlights_and_loose_videos_are_not_compared() {
        let (s, _, next) = alike();
        let highlight = VideoProject {
            highlight: true,
            ..next.clone()
        };
        let ad = VideoProject {
            product: Some(bardo_domain::ProductId::new()),
            ..next.clone()
        };
        let loose = VideoProject {
            channel: None,
            ..next
        };
        for video in [highlight, ad, loose] {
            assert_eq!(s.app.variety_of(&video), None);
        }
    }

    #[test]
    fn a_video_put_away_before_it_was_posted_does_not_count() {
        let (s, made, next) = alike();
        s.app.archive_video(made[0].id).unwrap();
        // The setup's own video takes its place: it opens another way, so
        // two of three still do.
        let notice = s.app.variety_of(&next).unwrap();
        assert!(notice.variety.repeated.contains(&bardo_domain::Repeated {
            aspect: VarietyAspect::ScriptOpening,
            videos: 2
        }));
        s.app.archive_video(made[1].id).unwrap();
        assert_eq!(s.app.variety_of(&next), None, "two are left");
    }
}
