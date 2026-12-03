//! Learned styles (#382, `docs/spec/learned-styles.md`, ADR-0052): a way of
//! making videos as written text. A library item with a name, six
//! sections (Visual, Pacing, Script, Music, Narration, Themes) and, apart
//! from the Visual section's framing notes, the **render line** a drawing
//! model reads. Owned by a project or by the global library.
//!
//! A style is text about technique: no section and no render line may
//! hold a name of the **name floor**, and a render line may not begin as a
//! catalog style's text does, so a learned look is never read as a catalog
//! one. The style's own name is the user's and reaches no prompt.

use std::time::SystemTime;

use crate::{
    ChannelId, ProfileId, ProjectId, RepositoryError, StyleInUse, VideoProjectId, VideoStyle,
    VisualStyle,
};

uuid_id!(
    /// Identifies a learned style.
    LearnedStyleId
);

/// Names whose look is commonly asked for by name: studios, franchises,
/// brands and artists. A floor, not a complete list. The visual catalog's
/// texts and every learned style's text are checked against it.
pub const NAME_FLOOR: [&str; 14] = [
    "pixar",
    "disney",
    "ghibli",
    "dreamworks",
    "marvel",
    "dc comics",
    "lego",
    "nintendo",
    "simpsons",
    "van gogh",
    "hokusai",
    "miyazaki",
    "aardman",
    "blade runner",
];

/// `c` as the name floor reads it: `None` for a character that takes no
/// room (a zero-width space, a soft hyphen, a combining accent), so it
/// cannot split a name; an accented or full-width Latin letter as its
/// plain letter, so it cannot disguise one.
fn plain(c: char) -> Option<char> {
    Some(match c {
        '\u{00AD}'
        | '\u{034F}'
        | '\u{061C}'
        | '\u{180E}'
        | '\u{200B}'..='\u{200F}'
        | '\u{202A}'..='\u{202E}'
        | '\u{2060}'..='\u{2064}'
        | '\u{FEFF}'
        | '\u{0300}'..='\u{036F}' => return None,
        'à'..='å' | 'À'..='Å' | 'ā' | 'Ā' | 'ă' | 'Ă' | 'ą' | 'Ą' => 'a',
        'ç' | 'Ç' | 'ć' | 'Ć' | 'č' | 'Č' => 'c',
        'è'..='ë' | 'È'..='Ë' | 'ē' | 'Ē' | 'ė' | 'Ė' | 'ę' | 'Ę' | 'ě' | 'Ě' => 'e',
        'ì'..='ï' | 'Ì'..='Ï' | 'ī' | 'Ī' | 'į' | 'Į' | 'ı' | 'İ' => 'i',
        'ñ' | 'Ñ' | 'ń' | 'Ń' | 'ň' | 'Ň' => 'n',
        'ò'..='ö' | 'Ò'..='Ö' | 'ø' | 'Ø' | 'ō' | 'Ō' | 'ő' | 'Ő' => 'o',
        'ù'..='ü' | 'Ù'..='Ü' | 'ū' | 'Ū' | 'ů' | 'Ů' | 'ű' | 'Ű' => 'u',
        'ý' | 'ÿ' | 'Ý' | 'Ÿ' => 'y',
        'š' | 'Š' | 'ś' | 'Ś' => 's',
        'ž' | 'Ž' | 'ź' | 'Ź' | 'ż' | 'Ż' => 'z',
        // Full-width letters and digits sit at a fixed distance from ASCII.
        '\u{FF10}'..='\u{FF19}' | '\u{FF21}'..='\u{FF3A}' | '\u{FF41}'..='\u{FF5A}' => {
            char::from_u32(u32::from(c) - 0xFEE0).unwrap_or(c)
        }
        other => other,
    })
}

/// The words of `text`, in lower case and plain letters: runs of letters
/// and digits, so punctuation, line breaks, hyphens, accents and
/// characters that take no room never hide or make a name.
fn words(text: &str) -> Vec<String> {
    let text: String = text.chars().filter_map(plain).collect();
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// The first name of the floor that `text` holds, as whole words in any
/// case: *an allegory* holds none, *Disney's* and *van-Gogh* do.
pub fn floor_name_in(text: &str) -> Option<&'static str> {
    let text = words(text);
    NAME_FLOOR.into_iter().find(|name| {
        let name = words(name);
        text.windows(name.len()).any(|run| run == name.as_slice())
    })
}

/// A part of a learned style.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StyleSection {
    /// How the pictures are framed: kinds of shot, composition, how the
    /// camera sits (the framing notes). What they are drawn from is the
    /// render line.
    Visual,
    Pacing,
    Script,
    Music,
    Narration,
    /// The territory of subjects: acts on the ideas step only.
    Themes,
}

impl StyleSection {
    pub const ALL: [StyleSection; 6] = [
        StyleSection::Visual,
        StyleSection::Pacing,
        StyleSection::Script,
        StyleSection::Music,
        StyleSection::Narration,
        StyleSection::Themes,
    ];

    /// The stable code it is stored and written to files under.
    pub fn code(self) -> &'static str {
        match self {
            StyleSection::Visual => "visual",
            StyleSection::Pacing => "pacing",
            StyleSection::Script => "script",
            StyleSection::Music => "music",
            StyleSection::Narration => "narration",
            StyleSection::Themes => "themes",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|section| section.code() == code)
    }

    fn index(self) -> usize {
        Self::ALL
            .iter()
            .position(|section| *section == self)
            .expect("a listed section")
    }
}

/// A field of a learned style, for what is wrong with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StyleField {
    Name,
    RenderLine,
    Section(StyleSection),
}

/// What is wrong with a field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StyleProblem {
    /// The name is empty.
    Required,
    TooLong,
    /// The text holds this name of the name floor.
    HoldsName(&'static str),
    /// The render line begins as this catalog style's text does.
    CatalogOpening(VisualStyle),
}

/// One problem of a draft.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StyleFieldError {
    pub field: StyleField,
    pub problem: StyleProblem,
}

/// A learned style's fields as the user typed them, before validation.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LearnedStyleDraft {
    pub name: String,
    pub render_line: String,
    /// In the order of [`StyleSection::ALL`].
    pub sections: [String; 6],
}

impl LearnedStyleDraft {
    pub fn section_mut(&mut self, section: StyleSection) -> &mut String {
        &mut self.sections[section.index()]
    }
}

/// The text of a learned style, always within its limits. Text checked by
/// [`LearnedStyleText::validate`] holds no name of the floor; text read
/// back from the store is taken as it was saved (the floor may have grown
/// since), and [`LearnedStyleText::problems`] says what a save would
/// refuse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LearnedStyleText {
    name: String,
    render_line: String,
    sections: [String; 6],
}

impl LearnedStyleText {
    /// Limits are in characters, not bytes.
    pub const MAX_NAME_CHARS: usize = 80;
    pub const MAX_RENDER_LINE_CHARS: usize = 1000;
    pub const MAX_SECTION_CHARS: usize = 4000;

    /// Validates and normalizes a draft. Surrounding whitespace is
    /// trimmed, and the render line is made one paragraph: a look is
    /// known by the line's exact text, which line breaks and doubled
    /// spaces must not change. Every problem is returned, one per field.
    pub fn validate(draft: LearnedStyleDraft) -> Result<Self, Vec<StyleFieldError>> {
        let text = Self::normalized(draft);
        let problems = text.problems();
        if problems.is_empty() {
            Ok(text)
        } else {
            Err(problems)
        }
    }

    /// The text as it was saved, unchecked.
    pub fn restore(draft: LearnedStyleDraft) -> Self {
        Self::normalized(draft)
    }

    fn normalized(draft: LearnedStyleDraft) -> Self {
        Self {
            name: draft.name.trim().to_owned(),
            render_line: draft
                .render_line
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" "),
            sections: draft.sections.map(|text| text.trim().to_owned()),
        }
    }

    /// What a save refuses, the first problem of each field.
    pub fn problems(&self) -> Vec<StyleFieldError> {
        let mut problems = Vec::new();
        let mut add = |field, problem| problems.push(StyleFieldError { field, problem });
        if self.name.is_empty() {
            add(StyleField::Name, StyleProblem::Required);
        } else if too_long(&self.name, Self::MAX_NAME_CHARS) {
            add(StyleField::Name, StyleProblem::TooLong);
        }
        if too_long(&self.render_line, Self::MAX_RENDER_LINE_CHARS) {
            add(StyleField::RenderLine, StyleProblem::TooLong);
        } else if let Some(name) = floor_name_in(&self.render_line) {
            add(StyleField::RenderLine, StyleProblem::HoldsName(name));
        } else if let Some(style) = catalog_opening(&self.render_line) {
            add(StyleField::RenderLine, StyleProblem::CatalogOpening(style));
        }
        for section in StyleSection::ALL {
            let text = self.section(section);
            if too_long(text, Self::MAX_SECTION_CHARS) {
                add(StyleField::Section(section), StyleProblem::TooLong);
            } else if let Some(name) = floor_name_in(text) {
                add(StyleField::Section(section), StyleProblem::HoldsName(name));
            }
        }
        problems
    }

    /// The user's name for it. Never part of a prompt.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// What a drawing model reads: one English paragraph on medium, line,
    /// light, texture and palette. Empty when the style has none.
    pub fn render_line(&self) -> &str {
        &self.render_line
    }

    /// A section's text; empty when the style says nothing about it.
    pub fn section(&self, section: StyleSection) -> &str {
        &self.sections[section.index()]
    }

    /// Whether two style names would read as the same to the user.
    pub fn same_name(&self, other: &str) -> bool {
        self.name.to_lowercase() == other.trim().to_lowercase()
    }
}

impl From<&LearnedStyleText> for LearnedStyleDraft {
    fn from(text: &LearnedStyleText) -> Self {
        Self {
            name: text.name.clone(),
            render_line: text.render_line.clone(),
            sections: text.sections.clone(),
        }
    }
}

fn too_long(text: &str, max_chars: usize) -> bool {
    text.chars().count() > max_chars
}

/// The catalog style whose opening words `line` begins with, in any case,
/// or whose whole mark (the words Bardo puts before a style's text in a
/// prompt) it holds anywhere. An image's catalog style is read back from
/// those words in its prompt, so a learned look's line never reads as one.
fn catalog_opening(line: &str) -> Option<VisualStyle> {
    let line = words(line);
    VisualStyle::ALL.into_iter().find(|style| {
        let opening = words(style.opening());
        let mark = words(&style.mark());
        line.starts_with(&opening) || line.windows(mark.len()).any(|run| run == mark)
    })
}

/// A learned style in the library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LearnedStyle {
    pub id: LearnedStyleId,
    pub owner: ProfileId,
    /// The project that owns it, or `None` for the global library.
    pub owner_project: Option<ProjectId>,
    pub text: LearnedStyleText,
    pub created_at: SystemTime,
    pub updated_at: SystemTime,
}

impl LearnedStyle {
    pub fn new(
        owner: ProfileId,
        owner_project: Option<ProjectId>,
        text: LearnedStyleText,
        now: SystemTime,
    ) -> Self {
        Self {
            id: LearnedStyleId::new(),
            owner,
            owner_project,
            text,
            created_at: now,
            updated_at: now,
        }
    }

    pub fn name(&self) -> &str {
        self.text.name()
    }

    pub fn is_global(&self) -> bool {
        self.owner_project.is_none()
    }
}

/// Where learned styles are kept.
pub trait LearnedStyleRepository: Send + Sync {
    /// Adds the style, or saves its text. Its owner changes only through
    /// sharing (*Make global*).
    fn save_style(&self, style: &LearnedStyle) -> Result<(), RepositoryError>;

    fn style(&self, id: LearnedStyleId) -> Result<Option<LearnedStyle>, RepositoryError>;

    /// Every style of the profile, of every project and the global
    /// library, ordered by name.
    fn styles(&self, owner: ProfileId) -> Result<Vec<LearnedStyle>, RepositoryError>;

    /// Deletes the style. Its linked copies become independent first, with
    /// the text they hold. A channel whose default it was has none, and a
    /// video whose own style it was has no style.
    fn delete_style(&self, id: LearnedStyleId) -> Result<(), RepositoryError>;

    /// The channel's default style (#383); `None` without one.
    fn channel_style(&self, channel: ChannelId) -> Result<Option<StyleInUse>, RepositoryError>;

    /// Sets or clears (`None`) the channel's default style.
    fn set_channel_style(
        &self,
        channel: ChannelId,
        style: Option<StyleInUse>,
    ) -> Result<(), RepositoryError>;

    /// The video's choice of style; a video nothing was chosen for
    /// follows its channel.
    fn video_style(&self, video: VideoProjectId) -> Result<VideoStyle, RepositoryError>;

    fn set_video_style(
        &self,
        video: VideoProjectId,
        style: VideoStyle,
    ) -> Result<(), RepositoryError>;

    /// The channels whose default is `style` and the videos whose own
    /// style it is.
    fn style_users(&self, style: LearnedStyleId) -> Result<StyleUsers, RepositoryError>;
}

/// Where a learned style is in use.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StyleUsers {
    /// The channels whose default it is.
    pub channels: Vec<ChannelId>,
    /// The videos whose own style it is.
    pub videos: Vec<VideoProjectId>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft() -> LearnedStyleDraft {
        let mut draft = LearnedStyleDraft {
            name: "  Quiet explainer ".into(),
            render_line: "Soft gouache shapes on warm paper,\n  low contrast,   a muted palette. "
                .into(),
            ..LearnedStyleDraft::default()
        };
        *draft.section_mut(StyleSection::Pacing) = " Scenes of four to six seconds. ".into();
        draft
    }

    fn problems(draft: LearnedStyleDraft) -> Vec<StyleFieldError> {
        LearnedStyleText::validate(draft).unwrap_err()
    }

    #[test]
    fn a_draft_is_trimmed_and_its_render_line_becomes_one_paragraph() {
        let text = LearnedStyleText::validate(draft()).unwrap();
        assert_eq!(text.name(), "Quiet explainer");
        assert_eq!(
            text.render_line(),
            "Soft gouache shapes on warm paper, low contrast, a muted palette."
        );
        assert_eq!(
            text.section(StyleSection::Pacing),
            "Scenes of four to six seconds."
        );
        assert_eq!(text.section(StyleSection::Music), "");
        assert!(text.same_name(" quiet EXPLAINER"));
        assert_eq!(LearnedStyleDraft::from(&text).name, "Quiet explainer");
    }

    #[test]
    fn a_style_needs_a_name_and_nothing_else() {
        let text = LearnedStyleText::validate(LearnedStyleDraft {
            name: "By hand".into(),
            ..LearnedStyleDraft::default()
        })
        .unwrap();
        assert_eq!(text.render_line(), "");
        assert!(
            StyleSection::ALL
                .iter()
                .all(|section| text.section(*section).is_empty())
        );
        assert_eq!(
            problems(LearnedStyleDraft::default()),
            [StyleFieldError {
                field: StyleField::Name,
                problem: StyleProblem::Required
            }]
        );
    }

    #[test]
    fn every_field_has_its_limit_in_characters() {
        let mut long = draft();
        long.name = "é".repeat(LearnedStyleText::MAX_NAME_CHARS);
        long.render_line = "é".repeat(LearnedStyleText::MAX_RENDER_LINE_CHARS);
        *long.section_mut(StyleSection::Themes) = "é".repeat(LearnedStyleText::MAX_SECTION_CHARS);
        assert!(LearnedStyleText::validate(long.clone()).is_ok());
        long.name.push('x');
        long.render_line.push('x');
        long.section_mut(StyleSection::Themes).push('x');
        assert_eq!(
            problems(long),
            [
                StyleFieldError {
                    field: StyleField::Name,
                    problem: StyleProblem::TooLong
                },
                StyleFieldError {
                    field: StyleField::RenderLine,
                    problem: StyleProblem::TooLong
                },
                StyleFieldError {
                    field: StyleField::Section(StyleSection::Themes),
                    problem: StyleProblem::TooLong
                },
            ]
        );
    }

    #[test]
    fn the_name_floor_refuses_a_listed_name_in_any_section_and_in_the_render_line() {
        for section in StyleSection::ALL {
            let mut named = draft();
            *named.section_mut(section) = "Rounded shapes, like a Pixar short.".into();
            assert_eq!(
                problems(named),
                [StyleFieldError {
                    field: StyleField::Section(section),
                    problem: StyleProblem::HoldsName("pixar")
                }],
                "{section:?}"
            );
        }
        let mut named = draft();
        named.render_line = "Hand-painted backgrounds in the manner of GHIBLI.".into();
        assert_eq!(
            problems(named),
            [StyleFieldError {
                field: StyleField::RenderLine,
                problem: StyleProblem::HoldsName("ghibli")
            }]
        );
        // Each field says its own name; the style's name is the user's.
        let mut named = draft();
        named.name = "My Disney phase".into();
        *named.section_mut(StyleSection::Music) = "Like a\nBlade-Runner score.".into();
        *named.section_mut(StyleSection::Script) = "Opens like a Marvel teaser.".into();
        assert_eq!(
            problems(named),
            [
                StyleFieldError {
                    field: StyleField::Section(StyleSection::Script),
                    problem: StyleProblem::HoldsName("marvel")
                },
                StyleFieldError {
                    field: StyleField::Section(StyleSection::Music),
                    problem: StyleProblem::HoldsName("blade runner")
                },
            ]
        );
    }

    #[test]
    fn a_name_is_found_as_whole_words_in_any_case_and_punctuation() {
        for held in [
            "Disney",
            "disney's castle",
            "(DISNEY)",
            "Van  Gogh",
            "van-gogh skies",
            "DC\nComics",
            "the Simpsons.",
        ] {
            assert!(floor_name_in(held).is_some(), "{held}");
        }
        for free in [
            "",
            "an allegory of light",
            "uma alegoria, ele delegou",
            "marvelous colors",
            "a van, then Gogh",
            "dc current in comics",
            "blade of a runner",
        ] {
            assert_eq!(floor_name_in(free), None, "{free}");
        }
        assert_eq!(floor_name_in("Lego bricks by Nintendo"), Some("lego"));
    }

    #[test]
    fn accents_wide_letters_and_characters_that_take_no_room_hide_no_name() {
        for held in [
            "pix\u{200B}ar",
            "pix\u{00AD}ar",
            "Pixár",
            "Pixa\u{0301}r",
            "Ghíbli",
            "ｐｉｘａｒ",
            "van\u{FEFF} gogh",
        ] {
            assert!(floor_name_in(held).is_some(), "{held:?}");
        }
        // Accents fold in ordinary words too, and make no name.
        assert_eq!(floor_name_in("ação e emoção, pôr do sol"), None);
    }

    #[test]
    fn a_render_line_cannot_hold_a_catalog_styles_mark_anywhere() {
        let mut marked = draft();
        marked.render_line = format!(
            "Loose brushwork on rough paper. {} and more.",
            VisualStyle::Watercolor.line()
        );
        assert_eq!(
            problems(marked),
            [StyleFieldError {
                field: StyleField::RenderLine,
                problem: StyleProblem::CatalogOpening(VisualStyle::Watercolor)
            }]
        );
    }

    #[test]
    fn no_floor_name_holds_another_and_each_is_lower_case_words() {
        for name in NAME_FLOOR {
            assert_eq!(words(name).join(" "), name, "{name}");
            assert_eq!(floor_name_in(name), Some(name));
        }
    }

    #[test]
    fn a_render_line_cannot_start_with_a_catalog_opening() {
        for style in VisualStyle::ALL {
            let mut copied = draft();
            copied.render_line = format!("{}: with my own words after.", style.opening());
            assert_eq!(
                problems(copied),
                [StyleFieldError {
                    field: StyleField::RenderLine,
                    problem: StyleProblem::CatalogOpening(style)
                }],
                "{style}"
            );
        }
        let mut shouted = draft();
        shouted.render_line = "  OIL PAINTING, thick strokes.".into();
        assert_eq!(
            problems(shouted)[0].problem,
            StyleProblem::CatalogOpening(VisualStyle::OilPainting)
        );
        // The words elsewhere in the line, or only some of them at its
        // start, are the style's own.
        for own in [
            "Thick strokes, as an oil painting has.",
            "Oil pastels smeared by hand.",
            "Pencil and ink on rough paper.",
        ] {
            let mut fine = draft();
            fine.render_line = own.into();
            assert!(LearnedStyleText::validate(fine).is_ok(), "{own}");
        }
        // A section is free to name a technique first.
        let mut section = draft();
        *section.section_mut(StyleSection::Visual) = "Oil painting close-ups, then wides.".into();
        assert!(LearnedStyleText::validate(section).is_ok());
    }

    #[test]
    fn saved_text_is_read_back_as_it_is_and_says_what_a_save_would_refuse() {
        let mut saved = draft();
        *saved.section_mut(StyleSection::Visual) = "Framed like a Hokusai wave.".into();
        let text = LearnedStyleText::restore(saved);
        assert_eq!(
            text.section(StyleSection::Visual),
            "Framed like a Hokusai wave."
        );
        assert_eq!(
            text.problems(),
            [StyleFieldError {
                field: StyleField::Section(StyleSection::Visual),
                problem: StyleProblem::HoldsName("hokusai")
            }]
        );
    }

    #[test]
    fn sections_have_stable_codes() {
        for section in StyleSection::ALL {
            assert_eq!(StyleSection::from_code(section.code()), Some(section));
        }
        assert_eq!(
            StyleSection::ALL.map(StyleSection::code),
            ["visual", "pacing", "script", "music", "narration", "themes"]
        );
        assert_eq!(StyleSection::from_code("look"), None);
    }
}
