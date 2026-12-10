//! The style in use (#383, `docs/spec/learned-styles.md`, ADR-0052): what
//! a video is made with. A channel may hold a default, a learned style
//! with the sections switched on; a video follows it, holds its own, or
//! has none. The three states are kept apart from the style they point
//! at, so a video whose own style is deleted has no style and does not
//! start following its channel.
//!
//! A switched-on section acts only while it has text: the style's text
//! may change after the switch was set. Visual acts while the style has a
//! render line (#387): the line is the video's learned look, and the
//! Visual section's text is the framing notes the scene planner reads.

use crate::{LearnedLook, LearnedStyleId, LearnedStyleText, StyleSection};

/// The sections of a style that are switched on where it is used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct StyleSwitches(u8);

impl StyleSwitches {
    /// The sections that have a switch, in the order a dialog lists them.
    /// Themes acts on the ideas step and is never switched on a video.
    pub const SWITCHABLE: [StyleSection; 5] = [
        StyleSection::Visual,
        StyleSection::Script,
        StyleSection::Pacing,
        StyleSection::Music,
        StyleSection::Narration,
    ];

    fn bit(section: StyleSection) -> u8 {
        match Self::SWITCHABLE.iter().position(|s| *s == section) {
            Some(index) => 1 << index,
            None => 0,
        }
    }

    /// Every switch off.
    pub fn none() -> Self {
        Self(0)
    }

    /// These sections on; one that has no switch is left out.
    pub fn of(sections: &[StyleSection]) -> Self {
        sections.iter().fold(Self::none(), |switches, section| {
            switches.with(*section, true)
        })
    }

    /// Every section of `text` that has a switch and something to say.
    pub fn every_section_of(text: &LearnedStyleText) -> Self {
        Self::of(
            &Self::SWITCHABLE
                .into_iter()
                .filter(|section| can_act(text, *section))
                .collect::<Vec<_>>(),
        )
    }

    pub fn is_on(self, section: StyleSection) -> bool {
        self.0 & Self::bit(section) != 0
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    #[must_use]
    pub fn with(self, section: StyleSection, on: bool) -> Self {
        if on {
            Self(self.0 | Self::bit(section))
        } else {
            Self(self.0 & !Self::bit(section))
        }
    }

    /// The switched-on sections, in the dialog's order.
    pub fn sections(self) -> Vec<StyleSection> {
        Self::SWITCHABLE
            .into_iter()
            .filter(|section| self.is_on(*section))
            .collect()
    }

    /// How it is stored and written to files: the sections' codes, joined
    /// by commas.
    pub fn codes(self) -> String {
        self.sections()
            .into_iter()
            .map(StyleSection::code)
            .collect::<Vec<_>>()
            .join(",")
    }

    /// Reads [`StyleSwitches::codes`]; a code that names no switch is
    /// left out.
    pub fn from_codes(codes: &str) -> Self {
        Self::of(
            &codes
                .split(',')
                .filter_map(|code| StyleSection::from_code(code.trim()))
                .collect::<Vec<_>>(),
        )
    }

    /// The switches that can stay on for `text`: a section with no text
    /// cannot be switched on, nor Visual without a render line.
    #[must_use]
    pub fn fitting(self, text: &LearnedStyleText) -> Self {
        Self::of(
            &self
                .sections()
                .into_iter()
                .filter(|section| can_act(text, *section))
                .collect::<Vec<_>>(),
        )
    }
}

/// Whether `section` of `text` has something to act with: Visual its
/// render line (the framing notes may be empty), every other its text.
/// Pending text acts on nothing until it is accepted.
pub fn can_act(text: &LearnedStyleText, section: StyleSection) -> bool {
    match section {
        StyleSection::Visual => !text.render_line().is_empty(),
        other => !text.section(other).is_empty(),
    }
}

/// A learned style and the sections of it that are switched on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StyleInUse {
    pub style: LearnedStyleId,
    pub switches: StyleSwitches,
}

impl StyleInUse {
    /// What `section` adds to a prompt: the text of `text`, the style it
    /// names, when the section is switched on and says something.
    /// For Visual, the framing notes, while the style has a render line.
    pub fn acting<'a>(&self, text: &'a LearnedStyleText, section: StyleSection) -> Option<&'a str> {
        let words = text.section(section);
        (self.switches.is_on(section) && can_act(text, section) && !words.is_empty())
            .then_some(words)
    }

    /// Whether `section` acts: switched on, with something to act with
    /// in `text` (for Visual, a render line).
    pub fn acts(&self, text: &LearnedStyleText, section: StyleSection) -> bool {
        self.switches.is_on(section) && can_act(text, section)
    }

    /// The learned look the video is drawn in: the render line of `text`,
    /// the style it names, with Visual on.
    pub fn look(&self, text: &LearnedStyleText) -> Option<LearnedLook> {
        self.switches
            .is_on(StyleSection::Visual)
            .then(|| LearnedLook::new(text.render_line()))
            .flatten()
    }
}

/// A video's choice of style.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum VideoStyle {
    /// The channel's default, as it is at each step. How a video starts.
    #[default]
    FollowChannel,
    /// Its own style and sections, whatever the channel holds.
    Own(StyleInUse),
    /// None, whatever the channel holds. Also what is left of an own
    /// style that was deleted.
    NoStyle,
}

impl VideoStyle {
    /// What the video is made with, given its channel's default (`None`
    /// for a channel without one and for a loose video).
    pub fn in_use(self, channel_default: Option<StyleInUse>) -> Option<StyleInUse> {
        match self {
            VideoStyle::FollowChannel => channel_default,
            VideoStyle::Own(own) => Some(own),
            VideoStyle::NoStyle => None,
        }
    }

    /// The choice after a switch was touched: a video that follows its
    /// channel gets a style of its own, starting from the channel's.
    #[must_use]
    pub fn switched(
        self,
        channel_default: Option<StyleInUse>,
        section: StyleSection,
        on: bool,
    ) -> Self {
        match self.in_use(channel_default) {
            Some(used) => VideoStyle::Own(StyleInUse {
                style: used.style,
                switches: used.switches.with(section, on),
            }),
            None => self,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LearnedStyleDraft;

    fn text() -> LearnedStyleText {
        let mut draft = LearnedStyleDraft {
            name: "Quiet explainer".into(),
            ..LearnedStyleDraft::default()
        };
        *draft.section_mut(StyleSection::Script) = "Open on a question.".into();
        *draft.section_mut(StyleSection::Music) = "Slow piano.".into();
        *draft.section_mut(StyleSection::Themes) = "Everyday science.".into();
        *draft.section_mut(StyleSection::Visual) = "Wide shots.".into();
        LearnedStyleText::validate(draft).unwrap()
    }

    #[test]
    fn switches_are_stored_as_codes_and_only_for_sections_that_have_one() {
        let switches = StyleSwitches::of(&[
            StyleSection::Music,
            StyleSection::Script,
            StyleSection::Themes,
            StyleSection::Visual,
        ]);
        assert_eq!(switches.codes(), "visual,script,music");
        assert_eq!(StyleSwitches::from_codes("script,music,visual"), switches);
        assert_eq!(
            StyleSwitches::from_codes(" music , themes,holo,"),
            StyleSwitches::of(&[StyleSection::Music])
        );
        assert!(StyleSwitches::from_codes("").is_empty());
        assert!(switches.is_on(StyleSection::Script));
        assert!(!switches.is_on(StyleSection::Pacing));
        assert!(!switches.is_on(StyleSection::Themes));
        assert!(switches.is_on(StyleSection::Visual));
        assert!(
            !switches
                .with(StyleSection::Script, false)
                .is_on(StyleSection::Script)
        );
        for section in StyleSwitches::SWITCHABLE {
            let one = StyleSwitches::of(&[section]);
            assert_eq!(one.sections(), [section]);
            assert_eq!(StyleSwitches::from_codes(&one.codes()), one);
        }
    }

    #[test]
    fn a_section_with_no_text_cannot_be_on_and_adds_nothing() {
        let text = text();
        assert_eq!(
            StyleSwitches::every_section_of(&text).sections(),
            [StyleSection::Script, StyleSection::Music]
        );
        let all = StyleSwitches::of(&StyleSwitches::SWITCHABLE);
        assert_eq!(all.fitting(&text), StyleSwitches::every_section_of(&text));
        let used = StyleInUse {
            style: LearnedStyleId::new(),
            switches: all,
        };
        assert_eq!(
            used.acting(&text, StyleSection::Script),
            Some("Open on a question.")
        );
        assert_eq!(used.acting(&text, StyleSection::Pacing), None, "no text");
        let off = StyleInUse {
            switches: StyleSwitches::none(),
            ..used
        };
        assert_eq!(off.acting(&text, StyleSection::Script), None, "off");
    }

    #[test]
    fn visual_acts_with_a_render_line_and_gives_the_look_and_the_framing_notes() {
        // Framing notes alone: Visual has nothing to draw with.
        let notes_only = text();
        let all = StyleSwitches::of(&StyleSwitches::SWITCHABLE);
        assert!(!all.fitting(&notes_only).is_on(StyleSection::Visual));
        let used = StyleInUse {
            style: LearnedStyleId::new(),
            switches: all,
        };
        assert_eq!(used.look(&notes_only), None);
        assert_eq!(used.acting(&notes_only, StyleSection::Visual), None);

        let mut draft = LearnedStyleDraft {
            name: "Gouache".into(),
            render_line: "Soft gouache shapes on warm paper.".into(),
            ..LearnedStyleDraft::default()
        };
        let line_only = LearnedStyleText::validate(draft.clone()).unwrap();
        assert!(StyleSwitches::every_section_of(&line_only).is_on(StyleSection::Visual));
        assert_eq!(
            used.look(&line_only).unwrap().line(),
            "Soft gouache shapes on warm paper."
        );
        assert_eq!(
            used.acting(&line_only, StyleSection::Visual),
            None,
            "no notes"
        );
        assert!(used.acts(&line_only, StyleSection::Visual));
        assert!(!used.acts(&notes_only, StyleSection::Visual));

        *draft.section_mut(StyleSection::Visual) = "Wide shots, low camera.".into();
        let both = LearnedStyleText::validate(draft).unwrap();
        assert_eq!(
            used.acting(&both, StyleSection::Visual),
            Some("Wide shots, low camera.")
        );
        let off = StyleInUse {
            switches: all.with(StyleSection::Visual, false),
            ..used
        };
        assert_eq!(off.look(&both), None);
        assert_eq!(off.acting(&both, StyleSection::Visual), None);
    }

    #[test]
    fn a_video_follows_its_channel_holds_its_own_or_has_none() {
        let default = StyleInUse {
            style: LearnedStyleId::new(),
            switches: StyleSwitches::of(&[StyleSection::Script]),
        };
        let own = StyleInUse {
            style: LearnedStyleId::new(),
            switches: StyleSwitches::of(&[StyleSection::Music]),
        };
        assert_eq!(VideoStyle::default(), VideoStyle::FollowChannel);
        assert_eq!(
            VideoStyle::FollowChannel.in_use(Some(default)),
            Some(default)
        );
        assert_eq!(VideoStyle::FollowChannel.in_use(None), None);
        assert_eq!(VideoStyle::Own(own).in_use(Some(default)), Some(own));
        assert_eq!(VideoStyle::NoStyle.in_use(Some(default)), None);
    }

    #[test]
    fn touching_a_switch_on_a_following_video_makes_the_choice_its_own() {
        let default = StyleInUse {
            style: LearnedStyleId::new(),
            switches: StyleSwitches::of(&[StyleSection::Script]),
        };
        let touched = VideoStyle::FollowChannel.switched(Some(default), StyleSection::Music, true);
        assert_eq!(
            touched,
            VideoStyle::Own(StyleInUse {
                style: default.style,
                switches: StyleSwitches::of(&[StyleSection::Script, StyleSection::Music]),
            })
        );
        // Its own from then on: another touch starts from what it holds.
        let again = touched.switched(None, StyleSection::Script, false);
        assert_eq!(
            again.in_use(Some(default)).unwrap().switches,
            StyleSwitches::of(&[StyleSection::Music])
        );
        // With nothing to switch, nothing changes.
        assert_eq!(
            VideoStyle::FollowChannel.switched(None, StyleSection::Music, true),
            VideoStyle::FollowChannel
        );
        assert_eq!(
            VideoStyle::NoStyle.switched(Some(default), StyleSection::Music, true),
            VideoStyle::NoStyle
        );
    }
}
