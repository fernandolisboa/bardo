//! A learned style's suggested settings applied by the user (#390,
//! `docs/spec/learned-styles.md`, ADR-0052 decision 14): to a channel, or
//! to one video as its **own cut settings**. Until this slice only a
//! channel or a loose video held captions, a transition and motion; a
//! video with none of its own follows its channel's.
//!
//! Nothing here runs by itself: a style's suggestions reach a channel or a
//! video only through the user's click, and a cut already built keeps what
//! it was built with.

use crate::{
    CaptionHighlight, CaptionStyle, ChannelDetails, ChannelDraft, Graphics, MotionDefault,
    SuggestedSettings, Transition,
};

/// The captions, highlight, transition and motion a video holds itself
/// instead of its channel's (#390). Each is `None` while the video follows
/// its channel for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OwnCut {
    pub caption_style: Option<CaptionStyle>,
    pub caption_highlight: Option<CaptionHighlight>,
    pub transition: Option<Transition>,
    pub motion: Option<MotionDefault>,
}

impl OwnCut {
    /// Whether the video follows its channel for all four.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// `details` (its channel's, or what a loose video holds) with the
    /// video's own settings in their place.
    pub fn over(&self, details: &ChannelDetails) -> ChannelDetails {
        if self.is_empty() {
            return details.clone();
        }
        let mut draft = ChannelDraft::from(details);
        if let Some(style) = self.caption_style {
            draft.caption_style = style;
        }
        if let Some(highlight) = self.caption_highlight {
            draft.caption_highlight = highlight;
        }
        if let Some(transition) = self.transition {
            draft.transition = transition;
        }
        if let Some(motion) = self.motion {
            draft.motion = motion;
        }
        ChannelDetails::validate(draft).unwrap_or_else(|_| details.clone())
    }
}

impl SuggestedSettings {
    /// `details` with every setting the style suggests written in: the
    /// format, the caption style and highlight, the transition (keeping
    /// its length), the motion and its strength, and the graphics
    /// ([`Self::graphics_over`]). What it says nothing about stays as it
    /// is. What *Apply to this channel* saves.
    pub fn applied_to(&self, details: &ChannelDetails) -> ChannelDetails {
        let mut draft = ChannelDraft::from(details);
        if let Some(format) = self.format {
            draft.format = format;
        }
        draft.graphics = Some(self.graphics_over(details.graphics()));
        let own = self.own_cut(details, OwnCut::default());
        let applied = ChannelDetails::validate(draft).unwrap_or_else(|_| details.clone());
        own.over(&applied)
    }

    /// `graphics` with the suggested ground, ink, accent and kind of type
    /// written in (#504). A new ground replaces both grounds of a
    /// gradient. No style suggests the muted colour: it stays while it
    /// reads on the ground, else it is mixed from the ink and the ground.
    pub fn graphics_over(&self, graphics: Graphics) -> Graphics {
        let mut then = graphics;
        let colours = &mut then.colours;
        if let Some(ground) = self.ground {
            colours.ground = ground;
            // The gradient a channel already has on that ground stays.
            if ground != graphics.colours.ground {
                colours.ground_end = None;
            }
        }
        colours.ink = self.ink.unwrap_or(colours.ink);
        colours.accent = self.accent.unwrap_or(colours.accent);
        if colours.ground != graphics.colours.ground && colours.reads_poorly(colours.muted, 3.0) {
            // As far from the ink as still reads, a little inside 3:1.
            colours.muted = [0.45, 0.35, 0.25, 0.1]
                .into_iter()
                .map(|share| colours.ink.towards(colours.ground, share))
                .find(|muted| !colours.reads_poorly(*muted, 3.2))
                .unwrap_or(colours.ink);
        }
        if let Some(kind) = self.type_kind {
            then.type_pair = kind.pair();
        }
        then
    }

    /// The video's own cut settings once the suggestions are applied:
    /// `own` with each suggested one written in. A transition keeps the
    /// length the video has now (`current`), and a motion suggested in
    /// half (the pattern or the strength) takes the other half from
    /// `current`. The format is the video's own setting apart.
    pub fn own_cut(&self, current: &ChannelDetails, own: OwnCut) -> OwnCut {
        let now = own.over(current);
        let motion = (self.motion.is_some() || self.motion_strength.is_some()).then(|| {
            MotionDefault::new(
                self.motion.unwrap_or(now.motion().pattern),
                self.motion_strength.unwrap_or(now.motion().strength),
            )
            .with_depth(now.motion().depth)
        });
        // A suggestion the video already follows from its channel stays
        // followed: only what changes, or what it holds already, is its own.
        fn take<T: PartialEq + Copy>(new: Option<T>, now: T, held: Option<T>) -> Option<T> {
            match new {
                Some(new) if held.is_some() || new != now => Some(new),
                _ => held,
            }
        }
        OwnCut {
            caption_style: take(self.caption_style, now.caption_style(), own.caption_style),
            caption_highlight: take(
                self.caption_highlight,
                now.caption_highlight(),
                own.caption_highlight,
            ),
            transition: take(
                self.transition.map(|kind| now.transition().with_kind(kind)),
                now.transition(),
                own.transition,
            ),
            motion: take(motion, now.motion(), own.motion),
        }
    }

    /// Whether applying it to `details` would change nothing there.
    pub fn changes_nothing_in(&self, details: &ChannelDetails) -> bool {
        self.applied_to(details) == *details
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        MotionKind, MotionPattern, MotionStrength, Rgb, TransitionKind, TypeKind, TypePair,
        VideoFormat,
    };

    fn channel() -> ChannelDetails {
        ChannelDetails::validate(ChannelDraft {
            name: "Céu Profundo".into(),
            format: VideoFormat::Long,
            caption_style: CaptionStyle::Clean,
            caption_highlight: CaptionHighlight::Off,
            transition: Transition::new(TransitionKind::FadeBlack, 24),
            motion: MotionDefault::new(MotionPattern::None, MotionStrength::Strong),
            ..ChannelDraft::default()
        })
        .unwrap()
    }

    fn suggested() -> SuggestedSettings {
        SuggestedSettings {
            format: Some(VideoFormat::Short),
            caption_style: Some(CaptionStyle::Punch),
            caption_highlight: Some(CaptionHighlight::Yellow),
            transition: Some(TransitionKind::Crossfade),
            motion: Some(MotionPattern::Varied),
            motion_strength: None,
            ..SuggestedSettings::default()
        }
    }

    #[test]
    fn suggested_graphics_are_written_over_a_channel_s() {
        let channel = channel();
        let before = channel.graphics();
        assert!(before.colours.ground_end.is_some());
        let suggested = SuggestedSettings {
            ground: Some(Rgb(0xff, 0xff, 0xff)),
            ink: Some(Rgb(0x11, 0x11, 0x11)),
            type_kind: Some(TypeKind::Serif),
            ..SuggestedSettings::default()
        };
        let applied = suggested.applied_to(&channel);
        let after = applied.graphics();
        assert_eq!(after.colours.ground, Rgb(0xff, 0xff, 0xff));
        assert_eq!(after.colours.ground_end, None, "no gradient into the old");
        assert_eq!(after.colours.ink, Rgb(0x11, 0x11, 0x11));
        // Unsure: the channel's own stays.
        assert_eq!(after.colours.accent, before.colours.accent);
        assert_eq!(after.type_pair, TypePair::Editorial);
        assert_eq!(
            (after.corners, after.weight),
            (before.corners, before.weight)
        );
        // The night muted is too pale on white: it is mixed again.
        assert_ne!(after.colours.muted, before.colours.muted);
        assert!(
            !after
                .contrast_warnings()
                .contains(&crate::ContrastWarning::Muted)
        );
        assert_eq!(applied.propose_composed(), channel.propose_composed());
        // Applied again, nothing changes.
        assert!(suggested.changes_nothing_in(&applied));
        // The same ground keeps the gradient and the muted it has.
        let same = SuggestedSettings {
            ground: Some(before.colours.ground),
            ..SuggestedSettings::default()
        };
        assert!(same.changes_nothing_in(&channel));
        // None of it is the cut's.
        assert_eq!(
            suggested.own_cut(&channel, OwnCut::default()),
            OwnCut::default()
        );
    }

    #[test]
    fn applying_to_a_channel_writes_what_is_suggested_and_keeps_the_rest() {
        let channel = channel();
        let applied = suggested().applied_to(&channel);
        assert_eq!(applied.format(), VideoFormat::Short);
        assert_eq!(applied.caption_style(), CaptionStyle::Punch);
        assert_eq!(applied.caption_highlight(), CaptionHighlight::Yellow);
        // The transition keeps its length.
        assert_eq!(
            applied.transition(),
            Transition::new(TransitionKind::Crossfade, 24)
        );
        // The pattern is suggested, the strength is not.
        assert_eq!(
            applied.motion(),
            MotionDefault::new(MotionPattern::Varied, MotionStrength::Strong)
        );
        assert_eq!(applied.name(), channel.name());
        assert_eq!(applied.thumbnail_look(), channel.thumbnail_look());
        assert!(!suggested().changes_nothing_in(&channel));
        assert!(suggested().changes_nothing_in(&applied));
        assert!(SuggestedSettings::default().changes_nothing_in(&channel));
    }

    #[test]
    fn a_video_s_own_cut_settings_win_over_its_channel_s_one_by_one() {
        let channel = channel();
        assert_eq!(OwnCut::default().over(&channel), channel);
        let own = OwnCut {
            caption_style: Some(CaptionStyle::Boxed),
            motion: Some(MotionDefault::new(
                MotionPattern::Same(MotionKind::PanLeft),
                MotionStrength::Subtle,
            )),
            ..OwnCut::default()
        };
        let details = own.over(&channel);
        assert_eq!(details.caption_style(), CaptionStyle::Boxed);
        assert_eq!(details.caption_highlight(), channel.caption_highlight());
        assert_eq!(details.transition(), channel.transition());
        assert_eq!(details.motion(), own.motion.unwrap());
        assert_eq!(details.format(), channel.format());
    }

    #[test]
    fn applying_to_a_video_gives_it_its_own_cut_settings_and_keeps_others_it_had() {
        let channel = channel();
        let had = OwnCut {
            transition: Some(Transition::new(TransitionKind::WipeLeft, 30)),
            motion: Some(MotionDefault::new(
                MotionPattern::None,
                MotionStrength::Subtle,
            )),
            ..OwnCut::default()
        };
        let suggested = SuggestedSettings {
            caption_style: Some(CaptionStyle::Punch),
            transition: Some(TransitionKind::Crossfade),
            motion_strength: Some(MotionStrength::Strong),
            ..SuggestedSettings::default()
        };
        let own = suggested.own_cut(&channel, had);
        assert_eq!(own.caption_style, Some(CaptionStyle::Punch));
        // Not suggested, not held: it still follows the channel.
        assert_eq!(own.caption_highlight, None);
        // The video's own length stays under the new kind.
        assert_eq!(
            own.transition,
            Some(Transition::new(TransitionKind::Crossfade, 30))
        );
        // Only the strength is suggested: the video's own pattern stays.
        assert_eq!(
            own.motion,
            Some(MotionDefault::new(
                MotionPattern::None,
                MotionStrength::Strong
            ))
        );
        // Nothing suggested, nothing changes.
        assert_eq!(SuggestedSettings::default().own_cut(&channel, had), had);
        // What the video already follows from its channel stays followed.
        let same = SuggestedSettings {
            caption_style: Some(channel.caption_style()),
            transition: Some(channel.transition().kind),
            ..SuggestedSettings::default()
        };
        assert_eq!(same.own_cut(&channel, OwnCut::default()), OwnCut::default());
    }
}
