//! The style in use (#383, `docs/spec/learned-styles.md`, ADR-0052): a
//! channel's optional *Default style* and a video's *Style for this
//! video*. A video follows its channel's default as it is at each step,
//! holds a style of its own, or has none; a loose video picks among the
//! global styles. An ad takes no learned style yet.
//!
//! The Script, Narration, Pacing and Music sections of the style in use
//! reach the script, the scene plan and the music prompt as template
//! variables. A template that does not place a section's variable gets the
//! section's text after its prompt, under a fixed heading; with no section
//! on nothing is added, so a request is what it was before styles.
//! Nothing here is paid, and nothing already generated changes: a job
//! carries the prompt it was started with.

use bardo_domain::{
    ChannelId, LearnedStyle, LearnedStyleId, LearnedStyleRepository, ProjectId, RepositoryError,
    StyleInUse, StyleSection, TemplateBody, TemplateValues, TemplateVariable, VideoProject,
    VideoProjectId, VideoStyle,
};

use crate::overview::Posts;
use crate::{AppError, Bardo, Text};

/// Why a style in use was not read or saved.
#[derive(Debug, thiserror::Error)]
pub enum StyleUseError {
    #[error("channel not found")]
    ChannelNotFound,
    #[error("video not found")]
    VideoNotFound,
    #[error("style not found")]
    StyleNotFound,
    /// The style belongs to another project than the channel or video.
    #[error("the style is another project's")]
    AnotherProjects,
    /// An ad takes no learned style yet.
    #[error("an ad takes no learned style")]
    AdVideo,
    /// The channel did not take the suggested settings (#390).
    #[error("the suggested settings were not applied")]
    NotApplied,
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

impl From<AppError> for StyleUseError {
    fn from(error: AppError) -> Self {
        match error {
            AppError::Repository(error) => StyleUseError::Repository(error),
        }
    }
}

impl StyleUseError {
    pub fn message(&self) -> Text {
        match self {
            StyleUseError::ChannelNotFound => Text::StyleUseChannelNotFound,
            StyleUseError::VideoNotFound => Text::StyleUseVideoNotFound,
            StyleUseError::StyleNotFound => Text::LearnedStyleNotFound,
            StyleUseError::AnotherProjects => Text::StyleUseAnotherProjects,
            StyleUseError::AdVideo => Text::StyleUseAdVideo,
            StyleUseError::NotApplied => Text::StyleApplyFailed,
            StyleUseError::Repository(_) => Text::StyleUseNotSaved,
        }
    }
}

/// What a channel's *Default style* shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefaultStyleView {
    pub channel: ChannelId,
    /// The default as saved; `None` without one.
    pub default: Option<StyleInUse>,
    /// The styles it may pick: its project's own and the global ones, by
    /// name.
    pub styles: Vec<LearnedStyle>,
    /// The titles of the channel's videos in progress that follow the
    /// default, newest first: a change reaches their next steps.
    pub followers: Vec<String>,
}

/// What a video's *Style for this video* shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoStyleView {
    pub video: VideoProjectId,
    /// The choice as saved. A loose video never follows a channel: it
    /// reads as no style until it picks one.
    pub choice: VideoStyle,
    /// Its channel's default; `None` without one and for a loose video.
    pub channel_default: Option<StyleInUse>,
    /// Whether it has a channel to follow.
    pub has_channel: bool,
    /// The styles it may pick: its project's own and the global ones, or
    /// the global ones for a loose video, by name.
    pub styles: Vec<LearnedStyle>,
    /// Whether it is a version in another language: its script is
    /// adapted from its source's, so Script and Narration do not act.
    pub version: bool,
}

impl VideoStyleView {
    /// What the video is made with.
    pub fn in_use(&self) -> Option<StyleInUse> {
        self.choice.in_use(self.channel_default)
    }

    /// The style of `id` among the ones on offer.
    pub fn style(&self, id: LearnedStyleId) -> Option<&LearnedStyle> {
        self.styles.iter().find(|style| style.id == id)
    }
}

/// One section of a video's style in use, as a prompt takes it.
pub(crate) struct StyleLine {
    variable: TemplateVariable,
    tag: &'static str,
    /// What Bardo writes above the text when it adds it after a prompt.
    heading: &'static str,
    /// The section's text; `None` when it is off or says nothing.
    text: Option<String>,
}

/// What a placed variable reads when its section adds nothing.
pub(crate) const NO_STYLE_SECTION: &str = "None: no learned style is in use for this.";

/// The sections that reach a prompt, with the variable, the tag and the
/// heading of each. The headings are fixed and in English, as every
/// instruction a model reads.
const STYLE_LINES: [(StyleSection, TemplateVariable, &str, &str); 5] = [
    (
        StyleSection::Script,
        TemplateVariable::StyleScript,
        "style_script",
        "How this video's script is built: how it opens, how it is divided, how it ends. \
         Where these notes and the narrator disagree, the narrator's tone decides the \
         wording and these notes decide the structure",
    ),
    (
        StyleSection::Narration,
        TemplateVariable::StyleNarration,
        "style_narration",
        "How this video's script is written for the voice: rhythm on the page, such as \
         pauses and short lines. Where these notes and the narrator disagree, the \
         narrator's tone decides the wording and these notes decide the structure",
    ),
    (
        StyleSection::Pacing,
        TemplateVariable::StylePacing,
        "style_pacing",
        "How this video is paced: how long scenes run, how the opening cuts, how shots \
         vary. The fit to the narration and the rules on the plan's size still hold; \
         follow these notes within them",
    ),
    (
        StyleSection::Music,
        TemplateVariable::StyleMusic,
        "style_music",
        "What this video's music is like. It stays instrumental and names no artist and \
         no track",
    ),
    (
        StyleSection::Visual,
        TemplateVariable::StyleFraming,
        "style_framing",
        "How this video's shots are framed: the kinds of shot, the composition and how the \
         camera sits. Bardo adds how the pictures are rendered to every image itself, so \
         these notes say nothing about rendering",
    ),
];

/// Gives `values` every style variable: a section's text, or
/// [`NO_STYLE_SECTION`].
pub(crate) fn insert_style_values(values: &mut TemplateValues, lines: &[StyleLine]) {
    for line in lines {
        values.insert(
            line.variable,
            line.text
                .clone()
                .unwrap_or_else(|| NO_STYLE_SECTION.to_owned()),
        );
    }
}

/// Adds to `prompt`, each under its heading, the sections that are on
/// and that `template` can place but does not. A section the template
/// places is where the template put it and is not added again; with no
/// section on `prompt` is left exactly as it was.
pub(crate) fn add_unplaced_style(
    prompt: &mut String,
    template: &TemplateBody,
    lines: &[StyleLine],
) {
    for line in lines {
        let Some(text) = &line.text else {
            continue;
        };
        if !template.kind().variables().contains(&line.variable) || template.uses(line.variable) {
            continue;
        }
        *prompt = format!(
            "{}\n\n{heading}:\n<{tag}>\n{text}\n</{tag}>",
            prompt.trim_end(),
            heading = line.heading,
            tag = line.tag,
        );
    }
}

/// Gives a new version in another language its source's style in use as
/// its own, so what it makes next belongs with what it carries, and no
/// style when the source has none. A style the version's project cannot
/// use leaves it with none.
pub(crate) fn carry_style_to_version(
    styles: &dyn LearnedStyleRepository,
    source: &VideoProject,
    version: VideoProjectId,
    version_project: ProjectId,
) -> Result<(), RepositoryError> {
    let default = match source.channel {
        Some(channel) => styles.channel_style(channel)?,
        None => None,
    };
    let choice = match styles.video_style(source.id)?.in_use(default) {
        Some(used)
            if !source.is_ad()
                && styles.style(used.style)?.is_some_and(|style| {
                    style.owner == source.owner
                        && crate::usable_in(style.owner_project, Some(version_project))
                }) =>
        {
            VideoStyle::Own(used)
        }
        _ => VideoStyle::NoStyle,
    };
    styles.set_video_style(version, choice)
}

impl Bardo {
    fn style_channel(&self, id: ChannelId) -> Result<bardo_domain::Channel, StyleUseError> {
        self.channels
            .get(id)?
            .filter(|channel| channel.owner == self.profile.id)
            .ok_or(StyleUseError::ChannelNotFound)
    }

    fn style_video(&self, id: VideoProjectId) -> Result<VideoProject, StyleUseError> {
        self.themes
            .project(id)?
            .filter(|video| video.owner == self.profile.id)
            .ok_or(StyleUseError::VideoNotFound)
    }

    /// The channel's default while its style is still there and the
    /// profile's own.
    pub(crate) fn channel_default(
        &self,
        channel: ChannelId,
    ) -> Result<Option<StyleInUse>, RepositoryError> {
        Ok(match self.styles.channel_style(channel)? {
            Some(used) if self.style_of(used)?.is_some() => Some(used),
            _ => None,
        })
    }

    fn style_of(&self, used: StyleInUse) -> Result<Option<LearnedStyle>, RepositoryError> {
        Ok(self
            .styles
            .style(used.style)?
            .filter(|style| style.owner == self.profile.id))
    }

    /// `style` checked for work of `owner`: it exists, it is the
    /// project's own or global, and only sections with text stay on.
    fn checked_style(
        &self,
        used: StyleInUse,
        owner: Option<ProjectId>,
    ) -> Result<StyleInUse, StyleUseError> {
        let style = self.style_of(used)?.ok_or(StyleUseError::StyleNotFound)?;
        if !crate::usable_in(style.owner_project, owner) {
            return Err(StyleUseError::AnotherProjects);
        }
        Ok(StyleInUse {
            style: used.style,
            switches: used.switches.fitting(&style.text),
        })
    }

    /// The channel's *Default style*.
    pub fn default_style(&self, channel: ChannelId) -> Result<DefaultStyleView, StyleUseError> {
        let channel = self.style_channel(channel)?;
        Ok(DefaultStyleView {
            channel: channel.id,
            default: self.channel_default(channel.id)?,
            styles: self.learned_styles(Some(channel.project))?,
            followers: self.default_style_followers(channel.id)?,
        })
    }

    /// The titles of `channel`'s videos in progress that follow its
    /// default style, newest first. A posted or archived video is not in
    /// progress, and an ad takes no style.
    fn default_style_followers(&self, channel: ChannelId) -> Result<Vec<String>, StyleUseError> {
        let archived = self.archived_videos();
        let mut titles = Vec::new();
        for video in self.themes.projects(channel)? {
            if video.is_ad()
                || archived.contains(&video.id)
                || self.styles.video_style(video.id)? != VideoStyle::FollowChannel
            {
                continue;
            }
            let posts = Posts::of(&self.publications.publications(video.id)?);
            if posts.posted && !posts.sending && posts.waiting.is_none() {
                continue;
            }
            titles.push(video.title);
        }
        Ok(titles)
    }

    /// Sets or clears (`None`) the channel's default style. The videos
    /// that follow it take it from their next step on; nothing already
    /// made changes. A section the style has no text for is not switched
    /// on.
    pub fn set_default_style(
        &self,
        channel: ChannelId,
        style: Option<StyleInUse>,
    ) -> Result<Option<StyleInUse>, StyleUseError> {
        let channel = self.style_channel(channel)?;
        let style = match style {
            Some(used) => Some(self.checked_style(used, Some(channel.project))?),
            None => None,
        };
        self.styles.set_channel_style(channel.id, style)?;
        tracing::info!("set a channel's default style");
        Ok(style)
    }

    /// The video's *Style for this video*. An ad has none, and neither has
    /// a highlight, which has no script or scenes to write in one.
    pub fn style_for_video(&self, video: VideoProjectId) -> Result<VideoStyleView, StyleUseError> {
        let video = self.style_video(video)?;
        if video.is_ad() || video.is_highlight() {
            return Err(StyleUseError::AdVideo);
        }
        let owner = self.video_owner(&video)?;
        let stored = self.styles.video_style(video.id)?;
        let choice = match stored {
            // An own style of another profile reads as none.
            VideoStyle::Own(used) if self.style_of(used)?.is_none() => VideoStyle::NoStyle,
            // A loose video has no channel to follow.
            VideoStyle::FollowChannel if video.channel.is_none() => VideoStyle::NoStyle,
            other => other,
        };
        Ok(VideoStyleView {
            video: video.id,
            choice,
            channel_default: match video.channel {
                Some(channel) => self.channel_default(channel)?,
                None => None,
            },
            has_channel: video.channel.is_some(),
            styles: self.learned_styles(owner)?,
            version: self.localizations.localization(video.id)?.is_some(),
        })
    }

    /// Saves the video's choice of style. Its channel is not touched, and
    /// nothing already made changes: the next script, scene plan and
    /// music prompt follow the new choice. A loose video cannot follow a
    /// channel, so that choice leaves it with no style.
    pub fn set_style_for_video(
        &self,
        video: VideoProjectId,
        choice: VideoStyle,
    ) -> Result<VideoStyle, StyleUseError> {
        let video = self.style_video(video)?;
        if video.is_ad() || video.is_highlight() {
            return Err(StyleUseError::AdVideo);
        }
        let choice = match choice {
            VideoStyle::Own(used) => {
                VideoStyle::Own(self.checked_style(used, self.video_owner(&video)?)?)
            }
            VideoStyle::FollowChannel if video.channel.is_none() => VideoStyle::NoStyle,
            other => other,
        };
        self.styles.set_video_style(video.id, choice)?;
        tracing::info!("set a video's style");
        Ok(choice)
    }

    /// What `project` is made with: the style in use and its text. `None`
    /// for an ad or a highlight, with no style chosen, and once the style is gone.
    pub(crate) fn style_in_use(
        &self,
        project: &VideoProject,
    ) -> Result<Option<(StyleInUse, LearnedStyle)>, RepositoryError> {
        if project.is_ad() || project.is_highlight() {
            return Ok(None);
        }
        let default = match project.channel {
            Some(channel) => self.styles.channel_style(channel)?,
            None => None,
        };
        let Some(used) = self.styles.video_style(project.id)?.in_use(default) else {
            return Ok(None);
        };
        Ok(self.style_of(used)?.map(|style| (used, style)))
    }

    /// What `section` of `project`'s style in use adds to a prompt; `None`
    /// when it is off, has no text, or no style is in use.
    pub(crate) fn style_section(
        &self,
        project: &VideoProject,
        section: StyleSection,
    ) -> Result<Option<String>, RepositoryError> {
        Ok(self
            .style_in_use(project)?
            .and_then(|(used, style)| used.acting(&style.text, section).map(str::to_owned)))
    }

    /// The sections of `project`'s style in use, as a prompt takes them.
    pub(crate) fn style_lines(
        &self,
        project: &VideoProject,
    ) -> Result<Vec<StyleLine>, RepositoryError> {
        let used = self.style_in_use(project)?;
        Ok(STYLE_LINES
            .into_iter()
            .map(|(section, variable, tag, heading)| StyleLine {
                variable,
                tag,
                heading,
                text: used
                    .as_ref()
                    .and_then(|(used, style)| used.acting(&style.text, section).map(str::to_owned)),
            })
            .collect())
    }

    /// Whether `channel`'s default, or the own style of one of `videos`,
    /// is a style owned by `project`.
    pub(crate) fn uses_project_style(
        &self,
        channel: ChannelId,
        videos: &[VideoProject],
        project: ProjectId,
    ) -> Result<bool, RepositoryError> {
        let own = |used: Option<StyleInUse>| -> Result<bool, RepositoryError> {
            Ok(match used {
                Some(used) => self
                    .styles
                    .style(used.style)?
                    .is_some_and(|style| style.owner_project == Some(project)),
                None => false,
            })
        };
        if own(self.styles.channel_style(channel)?)? {
            return Ok(true);
        }
        for video in videos {
            if let VideoStyle::Own(used) = self.styles.video_style(video.id)?
                && own(Some(used))?
            {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use bardo_domain::{
        LearnedStyleDraft, Narration, NarrationRepository, ProjectColor, ProjectDraft,
        ScriptRepository, StyleSwitches, TemplateKind,
    };

    use super::*;
    use crate::scenes::tests::{Harness, SCRIPT, done, project};
    use crate::{BudgetConsent, LearnedStyleError, LearnedStyleUse, LooseVideoDraft, MoveBlock};

    const SCRIPT_NOTES: &str = "Opens on a question and closes on the answer.";
    const PACING_NOTES: &str = "Scenes of four to six seconds.";
    const MUSIC_NOTES: &str = "Sparse piano, slow.";
    const NARRATION_NOTES: &str = "Short lines, long pauses.";

    fn draft(name: &str) -> LearnedStyleDraft {
        let mut draft = LearnedStyleDraft {
            name: name.into(),
            render_line: "Soft gouache shapes on warm paper, low contrast.".into(),
            ..LearnedStyleDraft::default()
        };
        *draft.section_mut(StyleSection::Visual) = "Close on hands, then a wide.".into();
        *draft.section_mut(StyleSection::Pacing) = PACING_NOTES.into();
        *draft.section_mut(StyleSection::Script) = SCRIPT_NOTES.into();
        *draft.section_mut(StyleSection::Music) = MUSIC_NOTES.into();
        *draft.section_mut(StyleSection::Narration) = NARRATION_NOTES.into();
        *draft.section_mut(StyleSection::Themes) = "Small inventions.".into();
        draft
    }

    fn open(app: &Bardo) -> ProjectId {
        app.open_project().unwrap().unwrap().id
    }

    fn ids(styles: &[LearnedStyle]) -> Vec<LearnedStyleId> {
        styles.iter().map(|style| style.id).collect()
    }

    /// Every section that reaches a text request on: all but Visual,
    /// which changes the images' look and is tested in `learned_look`.
    fn all_on(style: &LearnedStyle) -> StyleInUse {
        StyleInUse {
            style: style.id,
            switches: StyleSwitches::of(&StyleSwitches::SWITCHABLE)
                .with(StyleSection::Visual, false),
        }
    }

    fn with(style: &LearnedStyle, sections: &[StyleSection]) -> StyleInUse {
        StyleInUse {
            style: style.id,
            switches: StyleSwitches::of(sections),
        }
    }

    /// The three requests a style reaches, as they would be sent now:
    /// the script's, the scene plan's and the music prompt's.
    fn requests(app: &Bardo, video: &VideoProject) -> [bardo_domain::RenderedPrompt; 3] {
        let video = app.themes.project(video.id).unwrap().unwrap();
        let script = app
            .channel_template(TemplateKind::Script, video.channel)
            .unwrap();
        let plan = app
            .channel_template(TemplateKind::ImagePrompt, video.channel)
            .unwrap();
        let music = app
            .channel_template(TemplateKind::MusicPrompt, video.channel)
            .unwrap();
        let narration: Narration = app.narrations.narration(video.id).unwrap().unwrap();
        [
            app.render_script(&video, &script, None).unwrap().0,
            app.render_plan(&video, &narration, &plan).unwrap().0,
            app.render_music_prompt(&video, &music).unwrap(),
        ]
    }

    fn block(tag: &str, text: &str) -> String {
        format!(":\n<{tag}>\n{text}\n</{tag}>")
    }

    #[test]
    fn with_every_section_off_the_requests_are_byte_for_byte_what_they_were() {
        let h = Harness::new();
        let app = h.start();
        let video = h.narrated_project(&app);
        let channel = video.channel.unwrap();
        let before = requests(&app, &video);
        // No default template places a style variable, so what is sent
        // with no style is the template filled with the video's facts.
        for request in &before {
            let text = format!("{}\n{}", request.instructions, request.prompt);
            assert!(!text.contains("style_"), "{text}");
            assert!(!text.contains(NO_STYLE_SECTION));
        }

        let style = app
            .create_learned_style(Some(open(&app)), draft("Quiet explainer"))
            .unwrap();
        // A default with every section off, the video following it.
        app.set_default_style(channel, Some(with(&style, &[])))
            .unwrap();
        assert_eq!(requests(&app, &video), before);
        // Its own style with every section off.
        app.set_default_style(channel, Some(all_on(&style)))
            .unwrap();
        app.set_style_for_video(video.id, VideoStyle::Own(with(&style, &[])))
            .unwrap();
        assert_eq!(requests(&app, &video), before);
        // No style, whatever the channel holds.
        app.set_style_for_video(video.id, VideoStyle::NoStyle)
            .unwrap();
        assert_eq!(requests(&app, &video), before);
        // And following a channel that has none again.
        app.set_style_for_video(video.id, VideoStyle::FollowChannel)
            .unwrap();
        app.set_default_style(channel, None).unwrap();
        assert_eq!(requests(&app, &video), before);
    }

    #[test]
    fn a_section_that_is_on_is_added_after_the_prompt_under_its_heading() {
        let h = Harness::new();
        let app = h.start();
        let video = h.narrated_project(&app);
        let [script, plan, music] = requests(&app, &video);
        let style = app
            .create_learned_style(Some(open(&app)), draft("Quiet explainer"))
            .unwrap();
        app.set_default_style(video.channel.unwrap(), Some(all_on(&style)))
            .unwrap();
        let [styled_script, styled_plan, styled_music] = requests(&app, &video);

        // The script takes Script, then Narration; each says who wins.
        let rule = "the narrator's tone decides the wording and these notes decide the structure";
        let added = styled_script
            .prompt
            .strip_prefix(script.prompt.as_str())
            .expect("the prompt as it was, then what was added");
        let (first, second) = added.split_once("</style_script>").unwrap();
        assert!(first.starts_with("\n\nHow this video's script is built"));
        assert!(first.contains(rule));
        assert!(first.ends_with(&format!(":\n<style_script>\n{SCRIPT_NOTES}\n")));
        assert!(second.starts_with("\n\nHow this video's script is written for the voice"));
        assert!(second.contains(rule));
        assert!(second.ends_with(&block("style_narration", NARRATION_NOTES)));
        assert_eq!(styled_script.instructions, script.instructions);

        let added = styled_plan
            .prompt
            .strip_prefix(plan.prompt.as_str())
            .unwrap();
        assert!(added.starts_with("\n\nHow this video is paced"));
        assert!(added.ends_with(&block("style_pacing", PACING_NOTES)));
        assert_eq!(styled_plan.instructions, plan.instructions);

        let added = styled_music
            .prompt
            .strip_prefix(music.prompt.as_str())
            .unwrap();
        assert!(added.starts_with("\n\nWhat this video's music is like"));
        assert!(added.contains("instrumental"));
        assert!(added.ends_with(&block("style_music", MUSIC_NOTES)));

        // Each section goes to its own request, and the ones that reach
        // no prompt yet (Visual, Themes, the render line) to none.
        for (request, own) in [
            (&styled_script, vec![SCRIPT_NOTES, NARRATION_NOTES]),
            (&styled_plan, vec![PACING_NOTES]),
            (&styled_music, vec![MUSIC_NOTES]),
        ] {
            for notes in [
                SCRIPT_NOTES,
                NARRATION_NOTES,
                PACING_NOTES,
                MUSIC_NOTES,
                "Close on hands",
                "Small inventions",
                "Soft gouache",
                "Quiet explainer",
            ] {
                assert_eq!(
                    request.prompt.matches(notes).count(),
                    usize::from(own.contains(&notes)),
                    "{notes}"
                );
            }
        }

        // With some sections only, only those.
        app.set_style_for_video(
            video.id,
            VideoStyle::Own(with(&style, &[StyleSection::Music])),
        )
        .unwrap();
        let [only_script, only_plan, only_music] = requests(&app, &video);
        assert_eq!((only_script, only_plan), (script, plan));
        assert_eq!(only_music, styled_music);
    }

    #[test]
    fn a_template_that_places_a_section_decides_where_and_it_is_not_added_twice() {
        let h = Harness::new();
        let app = h.start();
        let video = h.narrated_project(&app);
        app.save_template(
            TemplateKind::Script,
            "Write for the voice: {{style_narration}}",
            "Theme: {{theme_title}}\nStructure: [{{style_script}}]\nWrite it.",
        )
        .unwrap();
        app.save_template(
            TemplateKind::MusicPrompt,
            "",
            "Music for {{theme_title}}. Follow: {{style_music}}",
        )
        .unwrap();
        // Nothing in use: a placed variable reads that none is.
        let [script, _, music] = requests(&app, &video);
        assert_eq!(
            script.prompt,
            format!(
                "Theme: The probe that never came home\nStructure: [{NO_STYLE_SECTION}]\nWrite it."
            )
        );
        assert_eq!(
            script.instructions,
            format!("Write for the voice: {NO_STYLE_SECTION}")
        );
        assert!(
            music
                .prompt
                .ends_with(&format!("Follow: {NO_STYLE_SECTION}"))
        );

        let style = app
            .create_learned_style(Some(open(&app)), draft("Quiet explainer"))
            .unwrap();
        app.set_style_for_video(video.id, VideoStyle::Own(all_on(&style)))
            .unwrap();
        let [script, plan, music] = requests(&app, &video);
        assert_eq!(
            script.prompt,
            format!(
                "Theme: The probe that never came home\nStructure: [{SCRIPT_NOTES}]\nWrite it."
            ),
            "where the template put it, and nothing after the prompt"
        );
        assert_eq!(
            script.instructions,
            format!("Write for the voice: {NARRATION_NOTES}")
        );
        assert!(music.prompt.ends_with(&format!("Follow: {MUSIC_NOTES}")));
        assert_eq!(music.prompt.matches(MUSIC_NOTES).count(), 1);
        // The scene plan's template was not edited: its section is added.
        assert!(plan.prompt.ends_with(&block("style_pacing", PACING_NOTES)));

        // A template that places one of two gets the other one added.
        app.save_template(
            TemplateKind::Script,
            "",
            "Theme: {{theme_title}}\nStructure: [{{style_script}}]",
        )
        .unwrap();
        let [script, ..] = requests(&app, &video);
        assert_eq!(script.prompt.matches(SCRIPT_NOTES).count(), 1);
        assert!(!script.prompt.contains("<style_script>"));
        assert!(
            script
                .prompt
                .ends_with(&block("style_narration", NARRATION_NOTES))
        );
    }

    #[test]
    fn a_video_of_a_channel_with_a_default_can_take_another_style_some_sections_or_none() {
        let h = Harness::new();
        let app = h.start();
        let video = h.narrated_project(&app);
        let channel = video.channel.unwrap();
        let quiet = app
            .create_learned_style(Some(open(&app)), draft("Quiet explainer"))
            .unwrap();
        let mut loud = draft("Loud countdown");
        *loud.section_mut(StyleSection::Script) = "Opens on the last second.".into();
        *loud.section_mut(StyleSection::Music) = String::new();
        let loud = app.create_learned_style(None, loud).unwrap();
        app.set_default_style(channel, Some(all_on(&quiet)))
            .unwrap();

        let view = app.style_for_video(video.id).unwrap();
        assert_eq!(view.choice, VideoStyle::FollowChannel, "how a video starts");
        assert_eq!(view.channel_default, Some(all_on(&quiet)));
        assert!(view.has_channel);
        assert_eq!(view.in_use(), Some(all_on(&quiet)));
        assert_eq!(
            view.styles
                .iter()
                .map(LearnedStyle::name)
                .collect::<Vec<_>>(),
            ["Loud countdown", "Quiet explainer"],
            "the project's own and the global ones"
        );
        let script = |app: &Bardo| requests(app, &video)[0].prompt.clone();
        assert!(script(&app).contains(SCRIPT_NOTES));

        // Another style. A section with no text cannot be switched on.
        let saved = app
            .set_style_for_video(video.id, VideoStyle::Own(all_on(&loud)))
            .unwrap();
        assert_eq!(
            saved,
            VideoStyle::Own(with(
                &loud,
                &[
                    StyleSection::Script,
                    StyleSection::Pacing,
                    StyleSection::Narration
                ]
            ))
        );
        assert_eq!(app.style_for_video(video.id).unwrap().choice, saved);
        assert!(script(&app).contains("Opens on the last second."));
        assert!(!script(&app).contains(SCRIPT_NOTES));
        assert!(!requests(&app, &video)[2].prompt.contains("style_music"));
        // The channel was not touched.
        assert_eq!(
            app.default_style(channel).unwrap().default,
            Some(all_on(&quiet))
        );

        // Some sections only.
        app.set_style_for_video(
            video.id,
            VideoStyle::Own(with(&quiet, &[StyleSection::Narration])),
        )
        .unwrap();
        assert!(script(&app).contains(NARRATION_NOTES));
        assert!(!script(&app).contains(SCRIPT_NOTES));

        // None.
        app.set_style_for_video(video.id, VideoStyle::NoStyle)
            .unwrap();
        assert!(!script(&app).contains("style_"));
        assert_eq!(app.style_for_video(video.id).unwrap().in_use(), None);
    }

    #[test]
    fn deleting_a_videos_own_style_leaves_it_with_no_style_not_following_its_channel() {
        let h = Harness::new();
        let app = h.start();
        let video = h.narrated_project(&app);
        let channel = video.channel.unwrap();
        let default = app.create_learned_style(None, draft("Default")).unwrap();
        let own = app
            .create_learned_style(Some(open(&app)), draft("Own"))
            .unwrap();
        app.set_default_style(channel, Some(all_on(&default)))
            .unwrap();
        app.set_style_for_video(video.id, VideoStyle::Own(all_on(&own)))
            .unwrap();
        let without = {
            app.set_style_for_video(video.id, VideoStyle::NoStyle)
                .unwrap();
            let requests = requests(&app, &video);
            app.set_style_for_video(video.id, VideoStyle::Own(all_on(&own)))
                .unwrap();
            requests
        };

        // The style is in use: deleting it shows where first.
        let uses = match app.delete_learned_style(own.id, false) {
            Err(LearnedStyleError::InUse(uses)) => uses,
            other => panic!("{other:?}"),
        };
        assert_eq!(
            uses,
            [LearnedStyleUse::Video {
                project: Some(("Space Archives 1".into(), "Space Archives 1".into())),
                video: "The probe that never came home".into(),
            }]
        );
        app.delete_learned_style(own.id, true).unwrap();
        let view = app.style_for_video(video.id).unwrap();
        assert_eq!(view.choice, VideoStyle::NoStyle);
        assert_eq!(view.channel_default, Some(all_on(&default)));
        assert_eq!(view.in_use(), None);
        assert_eq!(requests(&app, &video), without);

        // A deleted default leaves the channel with none, and what
        // follows it with no style.
        app.set_style_for_video(video.id, VideoStyle::FollowChannel)
            .unwrap();
        assert_eq!(
            app.learned_style_uses(default.id).unwrap(),
            [LearnedStyleUse::ChannelDefault {
                project: "Space Archives 1".into(),
                channel: "Space Archives 1".into(),
            }]
        );
        app.delete_learned_style(default.id, true).unwrap();
        assert_eq!(app.default_style(channel).unwrap().default, None);
        assert_eq!(requests(&app, &video), without);
    }

    #[test]
    fn changing_a_styles_text_or_a_videos_style_changes_nothing_already_generated() {
        let h = Harness::new();
        let app = h.start();
        let video = project(&app);
        let style = app
            .create_learned_style(Some(open(&app)), draft("Quiet explainer"))
            .unwrap();
        app.set_style_for_video(video.id, VideoStyle::Own(all_on(&style)))
            .unwrap();
        h.answer(SCRIPT.to_owned());
        done(
            &app,
            app.generate_script(video.id, BudgetConsent::Ask).unwrap(),
        );
        // What was sent carried the section.
        let sent = h.text.requests().pop().unwrap();
        assert!(
            sent.prompt
                .ends_with(&block("style_narration", NARRATION_NOTES))
        );
        assert!(sent.prompt.contains(&block("style_script", SCRIPT_NOTES)));
        let written = app.scripts.script(video.id).unwrap().unwrap();
        assert_eq!(written.source().generation().prompt, sent.prompt);

        let mut edited = draft("Quiet explainer");
        *edited.section_mut(StyleSection::Script) = "Opens on a number.".into();
        app.edit_learned_style(style.id, edited, false).unwrap();
        app.set_style_for_video(video.id, VideoStyle::NoStyle)
            .unwrap();
        assert_eq!(
            app.scripts.script(video.id).unwrap().unwrap(),
            written,
            "the script and the prompt it was made from stay"
        );
        assert_eq!(h.text.requests().len(), 1, "nothing was asked again");

        // The next script follows the edited text.
        app.set_style_for_video(video.id, VideoStyle::Own(all_on(&style)))
            .unwrap();
        let template = app
            .channel_template(TemplateKind::Script, video.channel)
            .unwrap();
        let next = app.render_script(&video, &template, None).unwrap().0;
        assert!(next.prompt.contains("Opens on a number."));
        assert!(!next.prompt.contains(SCRIPT_NOTES));
    }

    #[test]
    fn a_channels_default_lists_the_videos_in_progress_that_follow_it() {
        let h = Harness::new();
        let app = h.start();
        let first = project(&app);
        let channel = first.channel.unwrap();
        let more: Vec<VideoProject> = ["Own style", "No style", "Put away"]
            .into_iter()
            .map(|title| {
                let mut theme = bardo_domain::Theme::suggested(
                    app.profile().id,
                    channel,
                    bardo_domain::Niche::new("space history").unwrap(),
                    bardo_domain::ThemeIdea::new(title, "").unwrap(),
                    std::time::SystemTime::now(),
                    0,
                    None,
                );
                app.themes
                    .save_themes(std::slice::from_ref(&theme))
                    .unwrap();
                let video = theme.approve(std::time::SystemTime::now()).unwrap();
                app.themes.start_project(&theme, &video).unwrap();
                video
            })
            .collect();
        let style = app
            .create_learned_style(Some(open(&app)), draft("Quiet explainer"))
            .unwrap();
        let view = app.default_style(channel).unwrap();
        assert_eq!(view.default, None, "as every channel starts");
        assert_eq!(view.followers.len(), 4);
        assert_eq!(ids(&view.styles), [style.id]);

        app.set_style_for_video(more[0].id, VideoStyle::Own(all_on(&style)))
            .unwrap();
        app.set_style_for_video(more[1].id, VideoStyle::NoStyle)
            .unwrap();
        app.archive_video(more[2].id).unwrap();
        assert_eq!(
            app.default_style(channel).unwrap().followers,
            ["The probe that never came home"]
        );

        // A section with no text is not switched on, and a style of
        // another project is refused.
        let mut thin = draft("Thin");
        *thin.section_mut(StyleSection::Pacing) = String::new();
        let thin = app.create_learned_style(None, thin).unwrap();
        let saved = app.set_default_style(channel, Some(all_on(&thin))).unwrap();
        assert!(!saved.unwrap().switches.is_on(StyleSection::Pacing));
        assert!(saved.unwrap().switches.is_on(StyleSection::Script));
        let elsewhere = app
            .create_project(ProjectDraft {
                name: "Sea".into(),
                color: ProjectColor::Teal,
            })
            .unwrap();
        let theirs = app
            .create_learned_style(Some(elsewhere.id), draft("Tides"))
            .unwrap();
        assert!(matches!(
            app.set_default_style(channel, Some(all_on(&theirs))),
            Err(StyleUseError::AnotherProjects)
        ));
        assert!(matches!(
            app.set_style_for_video(first.id, VideoStyle::Own(all_on(&theirs))),
            Err(StyleUseError::AnotherProjects)
        ));
        app.delete_learned_style(theirs.id, true).unwrap();
        assert!(matches!(
            app.set_default_style(channel, Some(all_on(&theirs))),
            Err(StyleUseError::StyleNotFound)
        ));
        assert_eq!(app.default_style(channel).unwrap().default, saved);
    }

    #[test]
    fn a_loose_video_picks_a_global_style_or_none_and_keeps_the_choice_in_a_project() {
        let h = Harness::new();
        let app = h.start();
        let channel = project(&app).channel.unwrap();
        let global = app.create_learned_style(None, draft("Everyone's")).unwrap();
        let own = app
            .create_learned_style(Some(open(&app)), draft("The project's"))
            .unwrap();
        app.set_default_style(channel, Some(all_on(&own))).unwrap();
        let loose = |title: &str| {
            app.start_loose_video(LooseVideoDraft {
                title: title.into(),
                angle: String::new(),
                copy_from: Some(channel),
            })
            .unwrap()
        };
        let (styled, plain) = (loose("With a style"), loose("Without one"));

        let view = app.style_for_video(styled.id).unwrap();
        assert!(!view.has_channel);
        assert_eq!(view.choice, VideoStyle::NoStyle, "nothing to follow");
        assert_eq!(view.channel_default, None);
        assert_eq!(ids(&view.styles), [global.id], "the global styles only");
        assert!(matches!(
            app.set_style_for_video(styled.id, VideoStyle::Own(all_on(&own))),
            Err(StyleUseError::AnotherProjects)
        ));
        assert_eq!(
            app.set_style_for_video(styled.id, VideoStyle::FollowChannel)
                .unwrap(),
            VideoStyle::NoStyle
        );
        app.set_style_for_video(styled.id, VideoStyle::Own(all_on(&global)))
            .unwrap();
        let template = app.channel_template(TemplateKind::Script, None).unwrap();
        let sent = app.render_script(&styled, &template, None).unwrap().0;
        assert!(sent.prompt.contains(&block("style_script", SCRIPT_NOTES)));

        // In a project each keeps its choice: the one with none does not
        // start following the channel's default.
        app.move_loose_video(styled.id, channel).unwrap();
        app.move_loose_video(plain.id, channel).unwrap();
        let view = app.style_for_video(styled.id).unwrap();
        assert_eq!(view.choice, VideoStyle::Own(all_on(&global)));
        assert!(view.has_channel);
        let view = app.style_for_video(plain.id).unwrap();
        assert_eq!(view.choice, VideoStyle::NoStyle);
        assert_eq!(view.channel_default, Some(all_on(&own)));
        assert_eq!(view.in_use(), None);
    }

    #[test]
    fn a_version_in_another_language_starts_with_its_sources_style_as_its_own() {
        let h = Harness::new();
        let app = h.start();
        let source = project(&app);
        let channel = source.channel.unwrap();
        let here = open(&app);
        let version = project(&app);
        let elsewhere = app
            .create_project(ProjectDraft {
                name: "Sea".into(),
                color: ProjectColor::Teal,
            })
            .unwrap()
            .id;
        let own = app
            .create_learned_style(Some(here), draft("The project's"))
            .unwrap();
        let global = app.create_learned_style(None, draft("Everyone's")).unwrap();
        let carry = |to: ProjectId| {
            carry_style_to_version(&*app.styles, &source, version.id, to).unwrap();
            app.styles.video_style(version.id).unwrap()
        };

        // No style in use: none, whatever its own channel holds later.
        assert_eq!(carry(here), VideoStyle::NoStyle);
        // The channel's default becomes the version's own.
        app.set_default_style(channel, Some(with(&own, &[StyleSection::Pacing])))
            .unwrap();
        assert_eq!(
            carry(here),
            VideoStyle::Own(with(&own, &[StyleSection::Pacing]))
        );
        // A project's style does not follow it into another project.
        assert_eq!(carry(elsewhere), VideoStyle::NoStyle);
        // A global one does.
        app.set_style_for_video(source.id, VideoStyle::Own(all_on(&global)))
            .unwrap();
        assert_eq!(carry(elsewhere), VideoStyle::Own(all_on(&global)));
    }

    #[test]
    fn a_channel_that_uses_its_projects_own_style_cannot_move_until_that_changes() {
        let h = Harness::new();
        let app = h.start();
        let video = project(&app);
        let channel = video.channel.unwrap();
        let own = app
            .create_learned_style(Some(open(&app)), draft("The project's"))
            .unwrap();
        let global = app.create_learned_style(None, draft("Everyone's")).unwrap();
        let blocked = |app: &Bardo| {
            app.move_channel_blocks(channel)
                .unwrap()
                .contains(&MoveBlock::ProjectItems)
        };
        assert!(!blocked(&app));
        app.set_default_style(channel, Some(all_on(&global)))
            .unwrap();
        app.set_style_for_video(video.id, VideoStyle::Own(all_on(&global)))
            .unwrap();
        assert!(!blocked(&app), "global styles go anywhere");

        app.set_default_style(channel, Some(all_on(&own))).unwrap();
        assert!(blocked(&app), "its default");
        app.set_default_style(channel, None).unwrap();
        app.set_style_for_video(video.id, VideoStyle::Own(all_on(&own)))
            .unwrap();
        assert!(blocked(&app), "a video's own");
        app.set_style_for_video(video.id, VideoStyle::NoStyle)
            .unwrap();
        assert!(!blocked(&app));
    }

    #[test]
    fn the_narration_section_is_shown_with_the_narration_as_text_to_read() {
        let h = Harness::new();
        let app = h.start();
        let video = project(&app);
        let style = app
            .create_learned_style(Some(open(&app)), draft("Quiet explainer"))
            .unwrap();
        assert_eq!(app.narration(video.id).unwrap().delivery_notes, None);
        app.set_style_for_video(video.id, VideoStyle::Own(all_on(&style)))
            .unwrap();
        let view = app.narration(video.id).unwrap();
        assert_eq!(view.delivery_notes.as_deref(), Some(NARRATION_NOTES));
        // Nothing of it reaches the narrator.
        let narrator = view.persona.unwrap();
        assert_eq!(
            app.personas().unwrap().iter().find(|p| p.id == narrator.id),
            Some(&narrator)
        );
        app.set_style_for_video(
            video.id,
            VideoStyle::Own(with(&style, &[StyleSection::Script])),
        )
        .unwrap();
        assert_eq!(app.narration(video.id).unwrap().delivery_notes, None);
    }

    #[test]
    fn an_ad_takes_no_learned_style() {
        let h = Harness::new();
        let app = crate::ad_angles::testing::start(&h);
        let (_, channel, ad) = crate::ad_angles::testing::ad_project(&h, &app);
        let style = app.create_learned_style(None, draft("Everyone's")).unwrap();
        app.set_default_style(channel.id, Some(all_on(&style)))
            .unwrap();
        assert!(matches!(
            app.style_for_video(ad.id),
            Err(StyleUseError::AdVideo)
        ));
        assert!(matches!(
            app.set_style_for_video(ad.id, VideoStyle::Own(all_on(&style))),
            Err(StyleUseError::AdVideo)
        ));
        assert!(app.style_in_use(&ad).unwrap().is_none());
        assert!(
            app.style_lines(&ad)
                .unwrap()
                .iter()
                .all(|line| line.text.is_none())
        );
        assert!(app.default_style(channel.id).unwrap().followers.is_empty());
    }
}
