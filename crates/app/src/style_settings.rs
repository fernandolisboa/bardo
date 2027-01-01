//! A learned style's **suggested settings**, applied by the user (#390,
//! `docs/spec/learned-styles.md`, ADR-0052 decision 14).
//!
//! *Apply to this channel*, in a channel's *Default style*, writes the
//! suggested format, caption style and highlight, transition, motion and
//! graphics (#504) to the channel. *Apply to this video*, in *Style for this video*,
//! writes the format to the video and gives it its own captions,
//! highlight, transition and motion ([`OwnCut`]); a video with none of
//! its own follows its channel. Graphics go to a video only when it holds
//! settings of its own (a loose one): a channel's video follows its
//! channel's. Nothing is applied without the click, a
//! cut already built is not changed, and nothing reaches a narrator.

use bardo_domain::{
    ChannelDetails, ChannelDraft, ChannelId, LearnedStyle, LearnedStyleId, MotionPattern, OwnCut,
    Rgb, SuggestedSetting, SuggestedSettings, VideoFormat, VideoProjectId,
};

use crate::style_in_use::StyleUseError;
use crate::{Bardo, Text};

/// What a setting holds, as the screen shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingValue {
    /// One of Bardo's own choices, by its name.
    Named(Text),
    /// A colour of the graphics: shown with a swatch.
    Colour(Rgb),
}

impl SettingValue {
    pub fn label(self, bardo: &Bardo) -> String {
        match self {
            SettingValue::Named(text) => bardo.text(text).into_owned(),
            SettingValue::Colour(colour) => colour.to_string(),
        }
    }
}

/// One suggested setting beside what is in place now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuggestionRow {
    pub setting: SuggestedSetting,
    /// What the channel or the video has now.
    pub now: SettingValue,
    pub suggested: SettingValue,
    /// The line of the analyses it comes from, when the writing gave one.
    pub reason: Option<String>,
    /// Whether applying changes it.
    pub changes: bool,
}

/// What a channel's or a video's *Apply* shows for one style.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestions {
    pub style: LearnedStyleId,
    /// Each setting the style suggests, in order; empty when it suggests
    /// none.
    pub rows: Vec<SuggestionRow>,
    /// A video's cut is built: applying does not change it.
    pub cut_built: bool,
    /// The video holds captions, a transition or motion of its own.
    pub own_cut: bool,
    /// Applying the graphics composes this many scenes again (#504).
    pub composes_again: usize,
    /// The graphics it leaves hold a colour that reads poorly on its
    /// ground: said before the click (#504).
    pub reads_poorly: bool,
    /// The video is loose: it has no channel to go back to, only what it
    /// started with.
    pub loose: bool,
}

impl Suggestions {
    /// Whether *Apply* would change anything.
    pub fn changes_anything(&self) -> bool {
        self.rows.iter().any(|row| row.changes)
    }
}

/// Whether `next`, new over `now`, holds a colour that reads poorly on
/// its ground.
fn leaves_poor(now: bardo_domain::Graphics, next: bardo_domain::Graphics) -> bool {
    now != next && !next.contrast_warnings().is_empty()
}

/// What the screen names a setting's label.
pub fn setting_label(setting: SuggestedSetting) -> Text {
    match setting {
        SuggestedSetting::Format => Text::StyleSuggestedFormat,
        SuggestedSetting::CaptionStyle => Text::StyleSuggestedCaptions,
        SuggestedSetting::CaptionHighlight => Text::StyleSuggestedHighlight,
        SuggestedSetting::Transition => Text::StyleSuggestedTransition,
        SuggestedSetting::Motion => Text::StyleSuggestedMotion,
        SuggestedSetting::MotionStrength => Text::StyleSuggestedStrength,
        SuggestedSetting::Ground => Text::StyleSuggestedGround,
        SuggestedSetting::Ink => Text::StyleSuggestedInk,
        SuggestedSetting::Accent => Text::StyleSuggestedAccent,
        SuggestedSetting::Type => Text::StyleSuggestedType,
    }
}

/// The name of a motion pattern.
pub fn motion_pattern_name(pattern: MotionPattern) -> Text {
    match pattern {
        MotionPattern::None => Text::MotionNone,
        MotionPattern::Varied => Text::MotionVaried,
        MotionPattern::Same(kind) => Text::MotionName(kind),
    }
}

/// The name of what `suggested` suggests for `setting`; `None` when it
/// says nothing about it.
pub fn suggested_value(
    suggested: &SuggestedSettings,
    setting: SuggestedSetting,
) -> Option<SettingValue> {
    let named = |text: Option<Text>| text.map(SettingValue::Named);
    let colour = |colour: Option<Rgb>| colour.map(SettingValue::Colour);
    match setting {
        SuggestedSetting::Format => named(suggested.format.map(Text::VideoFormatName)),
        SuggestedSetting::CaptionStyle => {
            named(suggested.caption_style.map(Text::CaptionStyleName))
        }
        SuggestedSetting::CaptionHighlight => {
            named(suggested.caption_highlight.map(Text::CaptionHighlightName))
        }
        SuggestedSetting::Transition => named(suggested.transition.map(Text::TransitionName)),
        SuggestedSetting::Motion => named(suggested.motion.map(motion_pattern_name)),
        SuggestedSetting::MotionStrength => {
            named(suggested.motion_strength.map(Text::MotionStrengthName))
        }
        SuggestedSetting::Ground => colour(suggested.ground),
        SuggestedSetting::Ink => colour(suggested.ink),
        SuggestedSetting::Accent => colour(suggested.accent),
        SuggestedSetting::Type => named(
            suggested
                .type_kind
                .map(|kind| Text::TypePairName(kind.pair())),
        ),
    }
}

/// The value `details` (with `format`) holds for `setting`.
fn value_in(
    details: &ChannelDetails,
    format: VideoFormat,
    setting: SuggestedSetting,
) -> SettingValue {
    let graphics = details.graphics();
    SettingValue::Named(match setting {
        SuggestedSetting::Format => Text::VideoFormatName(format),
        SuggestedSetting::CaptionStyle => Text::CaptionStyleName(details.caption_style()),
        SuggestedSetting::CaptionHighlight => {
            Text::CaptionHighlightName(details.caption_highlight())
        }
        SuggestedSetting::Transition => Text::TransitionName(details.transition().kind),
        SuggestedSetting::Motion => motion_pattern_name(details.motion().pattern),
        SuggestedSetting::MotionStrength => Text::MotionStrengthName(details.motion().strength),
        SuggestedSetting::Ground => return SettingValue::Colour(graphics.colours.ground),
        SuggestedSetting::Ink => return SettingValue::Colour(graphics.colours.ink),
        SuggestedSetting::Accent => return SettingValue::Colour(graphics.colours.accent),
        SuggestedSetting::Type => Text::TypePairName(graphics.type_pair),
    })
}

/// The rows of `suggested` against what is in place: `now` (with its
/// format `now_format`) and what applying makes of it (`then`, with
/// `then_format`).
fn rows(
    suggested: &SuggestedSettings,
    now: (&ChannelDetails, VideoFormat),
    then: (&ChannelDetails, VideoFormat),
) -> Vec<SuggestionRow> {
    suggested
        .suggests()
        .map(|setting| {
            let before = value_in(now.0, now.1, setting);
            let after = value_in(then.0, then.1, setting);
            SuggestionRow {
                setting,
                now: before,
                suggested: after,
                reason: suggested.reason(setting).map(str::to_owned),
                changes: before != after,
            }
        })
        .collect()
}

impl Bardo {
    /// A style the profile owns, for a channel or video owned by
    /// `owner` (a project, or none for a loose video).
    fn suggesting_style(
        &self,
        style: LearnedStyleId,
        owner: Option<bardo_domain::ProjectId>,
    ) -> Result<LearnedStyle, StyleUseError> {
        let style = self
            .styles
            .style(style)?
            .filter(|found| found.owner == self.profile.id)
            .ok_or(StyleUseError::StyleNotFound)?;
        if !crate::usable_in(style.owner_project, owner) {
            return Err(StyleUseError::AnotherProjects);
        }
        Ok(style)
    }

    /// What *Apply to this channel* would do with `style`'s suggestions.
    pub fn channel_suggestions(
        &self,
        channel: ChannelId,
        style: LearnedStyleId,
    ) -> Result<Suggestions, StyleUseError> {
        let channel = self
            .channels
            .get(channel)?
            .filter(|channel| channel.owner == self.profile.id)
            .ok_or(StyleUseError::ChannelNotFound)?;
        let style = self.suggesting_style(style, Some(channel.project))?;
        let details = &channel.details;
        let applied = style.suggested.applied_to(details);
        Ok(Suggestions {
            style: style.id,
            rows: rows(
                &style.suggested,
                (details, details.format()),
                (&applied, applied.format()),
            ),
            cut_built: false,
            own_cut: false,
            composes_again: match applied.graphics() == details.graphics() {
                true => 0,
                false => self.scenes_following_graphics(channel.id)?,
            },
            reads_poorly: leaves_poor(details.graphics(), applied.graphics()),
            loose: false,
        })
    }

    /// Writes `style`'s suggestions to the channel. The channel's other
    /// settings, its videos' own and every cut already built stay as
    /// they are.
    pub fn apply_suggestions_to_channel(
        &self,
        channel: ChannelId,
        style: LearnedStyleId,
    ) -> Result<ChannelDetails, StyleUseError> {
        let found = self
            .channels
            .get(channel)?
            .filter(|channel| channel.owner == self.profile.id)
            .ok_or(StyleUseError::ChannelNotFound)?;
        let style = self.suggesting_style(style, Some(found.project))?;
        let applied = style.suggested.applied_to(&found.details);
        if applied == found.details {
            return Ok(applied);
        }
        let saved = self
            .update_channel(channel, ChannelDraft::from(&applied))
            .map_err(|error| match error {
                crate::ChannelError::NotFound => StyleUseError::ChannelNotFound,
                _ => StyleUseError::NotApplied,
            })?;
        tracing::info!("applied a style's suggested settings to a channel");
        Ok(saved.details)
    }

    /// The video, its settings as its stages read them now, its own cut
    /// settings and its format: what applying starts from.
    fn video_in_place(
        &self,
        video: VideoProjectId,
    ) -> Result<
        (
            bardo_domain::VideoProject,
            ChannelDetails,
            OwnCut,
            VideoFormat,
        ),
        StyleUseError,
    > {
        let video = self
            .themes
            .project(video)?
            .filter(|video| video.owner == self.profile.id)
            .ok_or(StyleUseError::VideoNotFound)?;
        if video.is_ad() || video.is_highlight() {
            return Err(StyleUseError::AdVideo);
        }
        let details = self
            .video_details(&video)?
            .ok_or(StyleUseError::VideoNotFound)?;
        let own = self.themes.own_cut(video.id)?;
        let format = video.format(details.format());
        Ok((video, details, own, format))
    }

    /// What *Apply to this video* would do with `style`'s suggestions.
    pub fn video_suggestions(
        &self,
        video: VideoProjectId,
        style: LearnedStyleId,
    ) -> Result<Suggestions, StyleUseError> {
        let (video, details, own, format) = self.video_in_place(video)?;
        let style = self.suggesting_style(style, self.video_owner(&video)?)?;
        // `details` already holds the video's own: the new own goes over
        // what is under them, which `own_cut` reads through `details`.
        let then_own = style.suggested.own_cut(&details, OwnCut::default());
        let then = then_own.over(&details);
        let then_format = style.suggested.format.unwrap_or(format);
        // Only a video with settings of its own holds graphics; any other
        // follows its channel's, and is offered none.
        let held = self.themes.video_settings(video.id)?;
        let own_graphics = held.as_ref().map(|held| held.details.graphics());
        let next_graphics = own_graphics.map(|now| style.suggested.graphics_over(now));
        let with = |details: &ChannelDetails, graphics: Option<bardo_domain::Graphics>| {
            let kept = details.graphics();
            details.clone().with_graphics(graphics.unwrap_or(kept))
        };
        let mut rows = rows(
            &style.suggested,
            (&with(&details, own_graphics), format),
            (&with(&then, next_graphics), then_format),
        );
        rows.retain(|row| held.is_some() || !row.setting.is_graphics());
        let composes_again = match own_graphics != next_graphics
            && self.themes.pinned_graphics(video.id)?.is_none()
        {
            true => self
                .video_graphics_view(video.id)
                .map_or(0, |view| view.composed),
            false => 0,
        };
        Ok(Suggestions {
            style: style.id,
            rows,
            composes_again,
            reads_poorly: own_graphics
                .zip(next_graphics)
                .is_some_and(|(now, next)| leaves_poor(now, next)),
            cut_built: self.timelines.saved_timeline(video.id)?.is_some(),
            own_cut: !own.is_empty(),
            loose: video.is_loose(),
        })
    }

    /// Writes `style`'s suggested format to the video and gives it its
    /// own captions, highlight, transition and motion. Its channel is not
    /// touched, and a cut already built keeps what it was built with:
    /// the next rough cut starts with them.
    pub fn apply_suggestions_to_video(
        &self,
        video: VideoProjectId,
        style: LearnedStyleId,
    ) -> Result<OwnCut, StyleUseError> {
        let (video, details, own, format) = self.video_in_place(video)?;
        let style = self.suggesting_style(style, self.video_owner(&video)?)?;
        let applied = style.suggested.own_cut(&details, own);
        // A format the video already has stays as it is held: its own, or
        // its channel's to follow.
        if let Some(suggested) = style.suggested.format
            && suggested != format
        {
            self.themes.set_project_format(video.id, Some(suggested))?;
        }
        if applied != own {
            self.themes.set_own_cut(video.id, &applied)?;
        }
        if let Some(held) = self.themes.video_settings(video.id)? {
            let graphics = style.suggested.graphics_over(held.details.graphics());
            let own = crate::OwnGraphics {
                graphics,
                propose_composed: held.details.propose_composed(),
                propose_custom: held.details.propose_custom(),
                propose_maps: held.details.propose_maps(),
            };
            self.save_video_graphics(video.id, own)
                .map_err(|error| match error {
                    crate::GraphicsError::Repository(error) => StyleUseError::Repository(error),
                    _ => StyleUseError::VideoNotFound,
                })?;
        }
        tracing::info!("applied a style's suggested settings to a video");
        Ok(applied)
    }

    /// The video follows its channel again for captions, transition and
    /// motion (a loose video, what it started with). Its format stays.
    pub fn clear_own_cut(&self, video: VideoProjectId) -> Result<(), StyleUseError> {
        let (video, ..) = self.video_in_place(video)?;
        self.themes.set_own_cut(video.id, &OwnCut::default())?;
        tracing::info!("a video follows its channel's cut settings again");
        Ok(())
    }

    /// The video's own captions, highlight, transition and motion; empty
    /// while it follows its channel.
    pub fn own_cut(&self, video: VideoProjectId) -> Result<OwnCut, StyleUseError> {
        let (_, _, own, _) = self.video_in_place(video)?;
        Ok(own)
    }
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use bardo_domain::{
        CaptionHighlight, CaptionStyle, LearnedStyleDraft, MotionDefault, MotionStrength,
        StyleSection, Theme, ThemeIdea, TransitionKind, VideoProject,
    };

    use super::*;
    use crate::LooseVideoDraft;
    use crate::scenes::tests::{Harness, project};
    use bardo_domain::{ChannelRepository as _, ThemeRepository as _};

    fn suggested() -> SuggestedSettings {
        let mut suggested = SuggestedSettings {
            format: Some(VideoFormat::Short),
            caption_style: Some(CaptionStyle::Punch),
            caption_highlight: Some(CaptionHighlight::Cyan),
            transition: Some(TransitionKind::FadeWhite),
            motion: Some(MotionPattern::Varied),
            motion_strength: Some(MotionStrength::Strong),
            ground: Some(Rgb(0xff, 0xff, 0xff)),
            ink: Some(Rgb(0x11, 0x11, 0x11)),
            accent: None,
            type_kind: Some(bardo_domain::TypeKind::Serif),
            reasons: Default::default(),
        };
        suggested.reasons[1] = "Big words in the middle of the frame.".to_owned();
        suggested
    }

    /// A style of the open project that suggests `suggested`.
    fn style(app: &Bardo, suggested: &SuggestedSettings) -> LearnedStyle {
        let mut draft = LearnedStyleDraft {
            name: "Quick facts".into(),
            ..LearnedStyleDraft::default()
        };
        *draft.section_mut(StyleSection::Pacing) = "Fast.".into();
        let project = app.open_project().unwrap().map(|project| project.id);
        let style = app.create_learned_style(project, draft).unwrap();
        app.styles.save_suggested(style.id, suggested).unwrap();
        app.styles.style(style.id).unwrap().unwrap()
    }

    /// Another video of `video`'s channel.
    fn sibling(app: &Bardo, video: &VideoProject) -> VideoProject {
        let mut theme = Theme::suggested(
            app.profile().id,
            video.channel.unwrap(),
            video.niche.clone(),
            ThemeIdea::new("The comet that came back", "").unwrap(),
            SystemTime::now(),
            1,
            None,
        );
        app.themes
            .save_themes(std::slice::from_ref(&theme))
            .unwrap();
        let sibling = theme.approve(SystemTime::now()).unwrap();
        app.themes.start_project(&theme, &sibling).unwrap();
        sibling
    }

    fn details(app: &Bardo, video: &VideoProject) -> ChannelDetails {
        let video = app.themes.project(video.id).unwrap().unwrap();
        app.video_details(&video).unwrap().unwrap()
    }

    #[test]
    fn a_style_s_suggestions_change_nothing_until_applied() {
        let h = Harness::new();
        let app = h.start();
        let video = project(&app);
        let channel = video.channel.unwrap();
        let before = app.channels.get(channel).unwrap().unwrap().details;
        let style = style(&app, &suggested());
        // Picking it as the default and as the video's own changes no
        // setting either.
        app.set_default_style(
            channel,
            Some(bardo_domain::StyleInUse {
                style: style.id,
                switches: bardo_domain::StyleSwitches::every_section_of(&style.text),
            }),
        )
        .unwrap();
        assert_eq!(app.channels.get(channel).unwrap().unwrap().details, before);
        assert_eq!(details(&app, &video), before);
        assert!(app.own_cut(video.id).unwrap().is_empty());
        assert_eq!(app.themes.project(video.id).unwrap().unwrap().format, None);
    }

    #[test]
    fn a_suggestion_that_leaves_text_hard_to_read_says_so_before_the_click() {
        let h = Harness::new();
        let app = h.start();
        let channel = project(&app).channel.unwrap();
        let style = style(&app, &suggested());
        let poorly = |ink| {
            let suggested = SuggestedSettings {
                accent: Some(Rgb(0xaa, 0x11, 0x11)),
                ink,
                ..suggested()
            };
            app.styles.save_suggested(style.id, &suggested).unwrap();
            app.channel_suggestions(channel, style.id)
                .unwrap()
                .reads_poorly
        };
        assert!(!poorly(Some(Rgb(0x11, 0x11, 0x11))));
        assert!(poorly(None), "the channel's pale ink on a white ground");
    }

    #[test]
    fn applying_to_a_channel_writes_its_settings_and_shows_what_changes() {
        let h = Harness::new();
        let app = h.start();
        let video = project(&app);
        let channel = video.channel.unwrap();
        let style = style(&app, &suggested());

        let shown = app.channel_suggestions(channel, style.id).unwrap();
        assert_eq!(shown.rows.len(), 9);
        let format = &shown.rows[0];
        assert_eq!(
            format.now,
            SettingValue::Named(Text::VideoFormatName(VideoFormat::Long))
        );
        assert_eq!(
            format.suggested,
            SettingValue::Named(Text::VideoFormatName(VideoFormat::Short))
        );
        assert!(format.changes);
        assert_eq!(
            shown.rows[1].reason.as_deref(),
            Some("Big words in the middle of the frame.")
        );
        assert!(shown.changes_anything());

        let before = app.channels.get(channel).unwrap().unwrap().details;
        let applied = app.apply_suggestions_to_channel(channel, style.id).unwrap();
        let stored = app.channels.get(channel).unwrap().unwrap().details;
        assert_eq!(stored, applied);
        assert_eq!(stored.format(), VideoFormat::Short);
        assert_eq!(stored.caption_style(), CaptionStyle::Punch);
        assert_eq!(stored.caption_highlight(), CaptionHighlight::Cyan);
        assert_eq!(
            stored.transition(),
            before.transition().with_kind(TransitionKind::FadeWhite)
        );
        assert_eq!(
            stored.motion(),
            MotionDefault::new(MotionPattern::Varied, MotionStrength::Strong).with_depth(true)
        );
        let graphics = stored.graphics();
        assert_eq!(graphics.colours.ground, Rgb(0xff, 0xff, 0xff));
        assert_eq!(graphics.colours.accent, before.graphics().colours.accent);
        assert_eq!(graphics.type_pair, bardo_domain::TypePair::Editorial);
        assert_eq!(stored.name(), before.name());
        assert_eq!(stored.default_persona(), before.default_persona());
        // Applied, nothing is left to change.
        assert!(
            !app.channel_suggestions(channel, style.id)
                .unwrap()
                .changes_anything()
        );
    }

    #[test]
    fn applying_to_a_video_gives_it_its_own_and_leaves_its_channel_and_siblings() {
        let h = Harness::new();
        let app = h.start();
        let video = project(&app);
        let other = sibling(&app, &video);
        let channel = video.channel.unwrap();
        let before = app.channels.get(channel).unwrap().unwrap().details;
        let style = style(&app, &suggested());

        let shown = app.video_suggestions(video.id, style.id).unwrap();
        assert!(!shown.cut_built && !shown.own_cut && !shown.loose);
        assert!(shown.changes_anything());
        assert!(
            shown.rows.iter().all(|row| !row.setting.is_graphics()),
            "a channel's video follows its channel's graphics"
        );

        let own = app.apply_suggestions_to_video(video.id, style.id).unwrap();
        assert_eq!(app.own_cut(video.id).unwrap(), own);
        let stored = app.themes.project(video.id).unwrap().unwrap();
        assert_eq!(stored.format, Some(VideoFormat::Short));
        let now = details(&app, &video);
        assert_eq!(now.caption_style(), CaptionStyle::Punch);
        assert_eq!(now.caption_highlight(), CaptionHighlight::Cyan);
        assert_eq!(now.transition().kind, TransitionKind::FadeWhite);
        assert_eq!(now.transition().frames(), before.transition().frames());
        assert_eq!(
            now.motion(),
            MotionDefault::new(MotionPattern::Varied, MotionStrength::Strong).with_depth(true)
        );
        // The channel and its other video are as they were.
        assert_eq!(app.channels.get(channel).unwrap().unwrap().details, before);
        assert_eq!(details(&app, &other), before);
        assert!(app.own_cut(other.id).unwrap().is_empty());

        let shown = app.video_suggestions(video.id, style.id).unwrap();
        assert!(shown.own_cut && !shown.changes_anything());

        // A channel change still reaches what the video does not hold.
        let mut draft = ChannelDraft::from(&before);
        draft.thumbnail_look = bardo_domain::ThumbnailLook::ALL[1];
        draft.caption_style = CaptionStyle::Boxed;
        app.update_channel(channel, draft).unwrap();
        let now = details(&app, &video);
        assert_eq!(now.thumbnail_look(), bardo_domain::ThumbnailLook::ALL[1]);
        assert_eq!(now.caption_style(), CaptionStyle::Punch);

        // Back to the channel's, the format kept.
        app.clear_own_cut(video.id).unwrap();
        assert_eq!(details(&app, &video).caption_style(), CaptionStyle::Boxed);
        assert_eq!(
            app.themes.project(video.id).unwrap().unwrap().format,
            Some(VideoFormat::Short)
        );
    }

    #[test]
    fn a_style_suggesting_part_of_the_motion_keeps_the_rest_of_the_video_s() {
        let h = Harness::new();
        let app = h.start();
        let video = project(&app);
        let before = details(&app, &video);
        let style = style(
            &app,
            &SuggestedSettings {
                motion_strength: Some(MotionStrength::Subtle),
                ..SuggestedSettings::default()
            },
        );
        let own = app.apply_suggestions_to_video(video.id, style.id).unwrap();
        assert_eq!(
            own,
            OwnCut {
                motion: Some(
                    MotionDefault::new(before.motion().pattern, MotionStrength::Subtle)
                        .with_depth(true)
                ),
                ..OwnCut::default()
            }
        );
        // No format was suggested: the video still follows its channel's.
        assert_eq!(app.themes.project(video.id).unwrap().unwrap().format, None);
        assert_eq!(details(&app, &video).transition(), before.transition());
    }

    #[test]
    fn another_project_s_style_is_refused_and_a_loose_video_takes_a_global_one() {
        let h = Harness::new();
        let app = h.start();
        let video = project(&app);
        let style = style(&app, &suggested());
        let unknown = LearnedStyleId::new();
        assert!(matches!(
            app.video_suggestions(video.id, unknown),
            Err(StyleUseError::StyleNotFound)
        ));
        assert!(matches!(
            app.apply_suggestions_to_channel(video.channel.unwrap(), unknown),
            Err(StyleUseError::StyleNotFound)
        ));
        // A loose video may use only global styles.
        let loose = app
            .start_loose_video(LooseVideoDraft {
                title: "A loose try".into(),
                angle: String::new(),
                copy_from: None,
            })
            .unwrap();
        assert!(style.owner_project.is_some());
        assert!(matches!(
            app.apply_suggestions_to_video(loose.id, style.id),
            Err(StyleUseError::AnotherProjects)
        ));
        let mut draft = LearnedStyleDraft {
            name: "Everyone's".into(),
            ..LearnedStyleDraft::default()
        };
        *draft.section_mut(StyleSection::Pacing) = "Slow.".into();
        let global = app.create_learned_style(None, draft).unwrap();
        app.styles.save_suggested(global.id, &suggested()).unwrap();
        let shown = app.video_suggestions(loose.id, global.id).unwrap();
        assert!(shown.loose && !shown.own_cut);
        // A loose video holds its own graphics: they are offered it.
        assert_eq!(
            shown
                .rows
                .iter()
                .filter(|row| row.setting.is_graphics())
                .count(),
            3
        );
        app.apply_suggestions_to_video(loose.id, global.id).unwrap();
        assert_eq!(details(&app, &loose).caption_style(), CaptionStyle::Punch);
        assert_eq!(
            details(&app, &loose).graphics().colours.ink,
            Rgb(0x11, 0x11, 0x11)
        );
        app.clear_own_cut(loose.id).unwrap();
        assert!(app.own_cut(loose.id).unwrap().is_empty());
    }
}
