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

use serde_json::{Value, json};

use crate::typed_over;
use crate::{
    ChannelId, PendingText, ProfileId, ProjectId, RepositoryError, StyleInUse, SuggestedSettings,
    VideoProjectId, VideoStyle, VisualStyle,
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

/// The words of `text` as [`words`] reads them, each with where it runs
/// in `text`: a character that takes no room inside a word stays part
/// of it, as it does for [`words`].
fn word_spans(text: &str) -> Vec<(std::ops::Range<usize>, String)> {
    let mut spans: Vec<(std::ops::Range<usize>, String)> = Vec::new();
    let mut current: Option<(std::ops::Range<usize>, String)> = None;
    for (at, c) in text.char_indices() {
        let end = at + c.len_utf8();
        match plain(c) {
            None => {
                if let Some((range, _)) = &mut current {
                    range.end = end;
                }
            }
            Some(p) if p.is_alphanumeric() => {
                let (range, word) = current.get_or_insert_with(|| (at..at, String::new()));
                range.end = end;
                word.extend(p.to_lowercase());
            }
            Some(_) => spans.extend(current.take()),
        }
    }
    spans.extend(current);
    spans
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
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum StyleProblem {
    /// The name is empty.
    Required,
    TooLong,
    /// The text holds this name of the name floor.
    HoldsName(&'static str),
    /// The text holds this name of the style's own list (#385), as the
    /// list writes it; not allowed in the field.
    HoldsListedName(String),
    /// The render line begins as this catalog style's text does.
    CatalogOpening(VisualStyle),
}

/// One problem of a draft.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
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
    /// What was typed over `read`, now that `stored` is the record: a field
    /// left as it was read takes the stored one.
    pub fn typed_over(mut self, read: &Self, stored: &Self) -> Self {
        Self {
            name: typed_over::text(self.name, &read.name, &stored.name),
            render_line: typed_over::text(self.render_line, &read.render_line, &stored.render_line),
            sections: std::array::from_fn(|ix| {
                let typed = std::mem::take(&mut self.sections[ix]);
                typed_over::text(typed, &read.sections[ix], &stored.sections[ix])
            }),
        }
    }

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
        Self::validate_with(draft, &StyleNames::default())
    }

    /// [`Self::validate`] for a style with its own list of names: a
    /// field that holds one, unless allowed in that section, is refused
    /// too.
    pub fn validate_with(
        draft: LearnedStyleDraft,
        names: &StyleNames,
    ) -> Result<Self, Vec<StyleFieldError>> {
        let text = Self::normalized(draft);
        let problems = text.problems_with(names);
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
        self.problems_with(&StyleNames::default())
    }

    /// [`Self::problems`] with the style's own list of names.
    pub fn problems_with(&self, names: &StyleNames) -> Vec<StyleFieldError> {
        let mut problems = Vec::new();
        let mut add = |field, problem| problems.push(StyleFieldError { field, problem });
        if self.name.is_empty() {
            add(StyleField::Name, StyleProblem::Required);
        } else if too_long(&self.name, Self::MAX_NAME_CHARS) {
            add(StyleField::Name, StyleProblem::TooLong);
        }
        if let Some(problem) = field_problem(StyleField::RenderLine, &self.render_line, names) {
            add(StyleField::RenderLine, problem);
        }
        for section in StyleSection::ALL {
            let field = StyleField::Section(section);
            if let Some(problem) = field_problem(field, self.section(section), names) {
                add(field, problem);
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

    /// The text of a field that takes pending text: the render line or a
    /// section; empty for the name, which takes none.
    pub fn field(&self, field: StyleField) -> &str {
        match field {
            StyleField::Name => "",
            StyleField::RenderLine => self.render_line(),
            StyleField::Section(section) => self.section(section),
        }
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

/// What a save refuses in `text` as the render line or a section of a
/// style whose list is `names`: too long, a name of the floor, a name of
/// the list not allowed in that section, or (a render line) a catalog
/// style's opening. The name is not checked here. Pending text is held
/// to the same.
pub fn field_problem(field: StyleField, text: &str, names: &StyleNames) -> Option<StyleProblem> {
    let max = match field {
        StyleField::Name => LearnedStyleText::MAX_NAME_CHARS,
        StyleField::RenderLine => LearnedStyleText::MAX_RENDER_LINE_CHARS,
        StyleField::Section(_) => LearnedStyleText::MAX_SECTION_CHARS,
    };
    if too_long(text, max) {
        return Some(StyleProblem::TooLong);
    }
    if field == StyleField::Name {
        return None;
    }
    if let Some(name) = floor_name_in(text) {
        return Some(StyleProblem::HoldsName(name));
    }
    if let Some(name) = names.held_in(field, text) {
        return Some(StyleProblem::HoldsListedName(name.to_owned()));
    }
    if field == StyleField::RenderLine
        && let Some(style) = catalog_opening(text)
    {
        return Some(StyleProblem::CatalogOpening(style));
    }
    None
}

/// A style's list of the names its analyses met (#385): creators,
/// channels, shows, studios, brands, franchises, characters, artists,
/// titles of works and songs. Kept only to keep them out of the style's
/// text, and kept when a reference video goes. The user can allow one in
/// a section where it is an ordinary word or a subject the section needs;
/// it stays refused in the others and in the render line. A name of the
/// floor is refused whatever is allowed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StyleNames {
    names: Vec<String>,
    /// The names allowed in each section, in the order of
    /// [`StyleSection::ALL`].
    allowed: [Vec<String>; 6],
}

/// Why a name cannot be allowed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum NameNotAllowed {
    /// It is not on the style's list.
    #[error("not a name of the style's list")]
    NotListed,
    /// It is a name of the floor: never allowed.
    #[error("a name of the name floor")]
    Floor,
}

impl StyleNames {
    /// The most names a style keeps: room for its reference videos'
    /// analyses many times over, as a name stays listed when its video is
    /// removed and another is added.
    pub const MAX_NAMES: usize = 2_000;
    /// The longest name kept, in characters.
    pub const MAX_NAME_CHARS: usize = 80;

    /// The names, in the order they were met.
    pub fn names(&self) -> &[String] {
        &self.names
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// The names allowed in `section`.
    pub fn allowed(&self, section: StyleSection) -> &[String] {
        &self.allowed[section.index()]
    }

    /// Adds the names it does not hold yet, as words compare them. A name
    /// with no letter or digit holds no word and is left out. Returns
    /// whether the list changed.
    pub fn add<'a>(&mut self, names: impl IntoIterator<Item = &'a str>) -> bool {
        let mut changed = false;
        for name in names {
            let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
            let name: String = name.chars().take(Self::MAX_NAME_CHARS).collect();
            let name = name.trim();
            if words(name).is_empty() || self.names.len() >= Self::MAX_NAMES {
                continue;
            }
            if self.names.iter().all(|known| words(known) != words(name)) {
                self.names.push(name.to_owned());
                changed = true;
            }
        }
        changed
    }

    /// Allows `name` of the list in `section`.
    pub fn allow(&mut self, section: StyleSection, name: &str) -> Result<(), NameNotAllowed> {
        let listed = self
            .names
            .iter()
            .find(|known| words(known) == words(name))
            .ok_or(NameNotAllowed::NotListed)?
            .clone();
        if floor_name_in(&listed).is_some() {
            return Err(NameNotAllowed::Floor);
        }
        let allowed = &mut self.allowed[section.index()];
        if allowed.iter().all(|known| words(known) != words(&listed)) {
            allowed.push(listed);
        }
        Ok(())
    }

    /// Refuses `name` in `section` again.
    pub fn refuse(&mut self, section: StyleSection, name: &str) {
        self.allowed[section.index()].retain(|known| words(known) != words(name));
    }

    /// The first name of the list that `text` holds as whole words and
    /// that is not allowed in `field`: in the render line, none is.
    pub fn held_in(&self, field: StyleField, text: &str) -> Option<&str> {
        let text = words(text);
        let allowed: &[String] = match field {
            StyleField::Section(section) => self.allowed(section),
            StyleField::RenderLine | StyleField::Name => &[],
        };
        self.names
            .iter()
            .filter(|name| allowed.iter().all(|known| words(known) != words(name)))
            .find(|name| {
                let name = words(name);
                !name.is_empty() && text.windows(name.len()).any(|run| run == name.as_slice())
            })
            .map(String::as_str)
    }

    /// `text` with every name it holds that is refused in `field` (one
    /// of the list not allowed there, or one of the floor) put out of
    /// sight as `…`: a reference video's subject listed in a request,
    /// so the request can say what not to retell without naming it. The
    /// rest of the text is kept as it is.
    pub fn masked(&self, field: StyleField, text: &str) -> String {
        let spans = word_spans(text);
        let found: Vec<&str> = spans.iter().map(|(_, word)| word.as_str()).collect();
        let allowed: &[String] = match field {
            StyleField::Section(section) => self.allowed(section),
            StyleField::RenderLine | StyleField::Name => &[],
        };
        let refused = self
            .names
            .iter()
            .filter(|name| allowed.iter().all(|known| words(known) != words(name)))
            .map(|name| words(name))
            .chain(NAME_FLOOR.into_iter().map(words));
        let mut hidden = vec![false; found.len()];
        for name in refused {
            if name.is_empty() || name.len() > found.len() {
                continue;
            }
            for start in 0..=found.len() - name.len() {
                if found[start..start + name.len()]
                    .iter()
                    .zip(&name)
                    .all(|(word, part)| *word == part)
                {
                    hidden[start..start + name.len()].fill(true);
                }
            }
        }
        let mut masked = String::with_capacity(text.len());
        let mut from = 0;
        let mut ix = 0;
        while ix < spans.len() {
            if !hidden[ix] {
                ix += 1;
                continue;
            }
            let start = spans[ix].0.start;
            let mut end = spans[ix].0.end;
            while ix + 1 < spans.len() && hidden[ix + 1] {
                ix += 1;
                end = spans[ix].0.end;
            }
            masked.push_str(&text[from..start]);
            masked.push('…');
            from = end;
            ix += 1;
        }
        masked.push_str(&text[from..]);
        masked
    }

    /// The list as it is stored; empty for no name.
    pub fn to_json(&self) -> String {
        if self.names.is_empty() {
            return String::new();
        }
        let mut allowed = serde_json::Map::new();
        for section in StyleSection::ALL {
            let names = self.allowed(section);
            if !names.is_empty() {
                allowed.insert(section.code().to_owned(), json!(names));
            }
        }
        json!({ "names": self.names, "allowed": allowed }).to_string()
    }

    /// What was stored, held to the list's limits again: a project
    /// package may bring another computer's list. Nothing for an empty or
    /// unreadable value; an allowed name off the list is dropped.
    pub fn from_json(stored: &str) -> Self {
        let Ok(stored) = serde_json::from_str::<Value>(stored) else {
            return Self::default();
        };
        let strings = |value: &Value| -> Vec<String> {
            value
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|name| name.as_str().map(str::to_owned))
                .collect()
        };
        let mut names = Self::default();
        let listed = strings(&stored["names"]);
        names.add(listed.iter().map(String::as_str));
        for section in StyleSection::ALL {
            for name in strings(&stored["allowed"][section.code()]) {
                let _ = names.allow(section, &name);
            }
        }
        names
    }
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
    /// The names its analyses met (#385), kept out of its text. Saved
    /// apart from the text ([`LearnedStyleRepository::save_style_names`]).
    pub names: StyleNames,
    /// What its writing suggested (#385), shown as text until #390.
    /// Saved apart from the text ([`LearnedStyleRepository::save_suggested`]).
    pub suggested: SuggestedSettings,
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
            names: StyleNames::default(),
            suggested: SuggestedSettings::default(),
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
    /// sharing (*Make global*). Its names and suggested settings are
    /// saved by their own calls, so a text saved from a form never puts
    /// back an older list.
    fn save_style(&self, style: &LearnedStyle) -> Result<(), RepositoryError>;

    /// Saves the style's list of names and where each is allowed.
    fn save_style_names(
        &self,
        style: LearnedStyleId,
        names: &StyleNames,
    ) -> Result<(), RepositoryError>;

    /// Saves what the style's last writing suggested.
    fn save_suggested(
        &self,
        style: LearnedStyleId,
        suggested: &SuggestedSettings,
    ) -> Result<(), RepositoryError>;

    /// The style's pending text, in the order of [`PendingText::fields`].
    fn pending_text(&self, style: LearnedStyleId) -> Result<Vec<PendingText>, RepositoryError>;

    /// Keeps `pending` as its field's pending text, in place of any
    /// older one. The field's own text is untouched.
    fn set_pending_text(
        &self,
        style: LearnedStyleId,
        pending: &PendingText,
    ) -> Result<(), RepositoryError>;

    /// Forgets the field's pending text, if any.
    fn discard_pending_text(
        &self,
        style: LearnedStyleId,
        field: StyleField,
    ) -> Result<(), RepositoryError>;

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

    fn listed(names: &[&str]) -> StyleNames {
        let mut list = StyleNames::default();
        list.add(names.iter().copied());
        list
    }

    #[test]
    fn a_styles_list_keeps_each_name_once_as_words_compare_them() {
        let mut list = listed(&[
            "Night Owl Science",
            "  night-owl   SCIENCE ",
            "",
            "--",
            "Zed",
        ]);
        assert_eq!(list.names(), ["Night Owl Science", "Zed"]);
        assert!(!list.add(["ZED"]));
        assert!(list.add(["Ada Lab"]));
        assert_eq!(list.names().len(), 3);
        let long = "x".repeat(StyleNames::MAX_NAME_CHARS + 5);
        list.add([long.as_str()]);
        assert_eq!(list.names()[3].chars().count(), StyleNames::MAX_NAME_CHARS);
    }

    #[test]
    fn a_listed_name_is_refused_in_every_field_until_allowed_in_one_section() {
        let mut list = listed(&["Night Owl", "Orion"]);
        let script = StyleField::Section(StyleSection::Script);
        let themes = StyleField::Section(StyleSection::Themes);
        let text = "Stories about orion and the night sky.";
        assert_eq!(list.held_in(themes, text), Some("Orion"));
        assert_eq!(
            field_problem(themes, text, &list),
            Some(StyleProblem::HoldsListedName("Orion".into()))
        );
        // Whole words only.
        assert_eq!(list.held_in(themes, "orionids and night owls"), None);
        assert_eq!(
            list.held_in(themes, "a night-owl channel"),
            Some("Night Owl")
        );

        list.allow(StyleSection::Themes, "ORION").unwrap();
        assert_eq!(field_problem(themes, text, &list), None);
        assert_eq!(list.held_in(script, text), Some("Orion"));
        // The render line allows none.
        assert_eq!(list.held_in(StyleField::RenderLine, text), Some("Orion"));
        list.refuse(StyleSection::Themes, "orion");
        assert_eq!(list.held_in(themes, text), Some("Orion"));
    }

    #[test]
    fn only_a_name_of_the_list_and_never_one_of_the_floor_can_be_allowed() {
        let mut list = listed(&["Disney", "Orion"]);
        assert_eq!(
            list.allow(StyleSection::Script, "Vega"),
            Err(NameNotAllowed::NotListed)
        );
        assert_eq!(
            list.allow(StyleSection::Script, "disney"),
            Err(NameNotAllowed::Floor)
        );
        assert!(list.allowed(StyleSection::Script).is_empty());
        // The floor refuses it first anyway.
        assert_eq!(
            field_problem(
                StyleField::Section(StyleSection::Script),
                "like Disney",
                &list
            ),
            Some(StyleProblem::HoldsName("disney"))
        );
    }

    #[test]
    fn a_draft_with_a_listed_name_is_not_valid_for_that_style() {
        let list = listed(&["Night Owl"]);
        let mut named = draft();
        *named.section_mut(StyleSection::Music) = "Synths as on Night Owl.".into();
        assert!(LearnedStyleText::validate(named.clone()).is_ok());
        assert_eq!(
            LearnedStyleText::validate_with(named, &list).unwrap_err(),
            [StyleFieldError {
                field: StyleField::Section(StyleSection::Music),
                problem: StyleProblem::HoldsListedName("Night Owl".into())
            }]
        );
    }

    #[test]
    fn a_text_is_masked_where_it_holds_a_name_refused_in_the_field() {
        let mut list = listed(&["Night Owl", "Orion", "Gem Office Supplies"]);
        list.allow(StyleSection::Themes, "Orion").unwrap();
        let themes = StyleField::Section(StyleSection::Themes);
        assert_eq!(
            list.masked(
                themes,
                "How Gem Office Supplies made the clip, by Night-Owl."
            ),
            "How … made the clip, by …."
        );
        // A name allowed in the field stays; elsewhere it goes.
        assert_eq!(list.masked(themes, "Orion at dusk"), "Orion at dusk");
        assert_eq!(
            list.masked(StyleField::Section(StyleSection::Script), "Orion at dusk"),
            "… at dusk"
        );
        // The floor is masked whatever the list says, in any case and
        // through a character that takes no room.
        assert_eq!(
            list.masked(themes, "Like DISNEY's castle, or Dis\u{200B}ney"),
            "Like …'s castle, or …"
        );
        // Whole words only, and nothing else of the text changes.
        assert_eq!(
            list.masked(themes, "Orionids  and night owls!"),
            "Orionids  and night owls!"
        );
        assert_eq!(
            StyleNames::default().masked(themes, "Pixar lamps"),
            "… lamps"
        );
        assert_eq!(list.masked(themes, ""), "");
    }

    #[test]
    fn a_list_round_trips_and_drops_what_it_would_not_hold() {
        let mut list = listed(&["Orion", "Night Owl"]);
        list.allow(StyleSection::Themes, "Orion").unwrap();
        assert_eq!(StyleNames::from_json(&list.to_json()), list);
        assert_eq!(StyleNames::default().to_json(), "");
        assert!(StyleNames::from_json("").is_empty());
        let edited = r#"{"names":["Orion","Pixar"],"allowed":{"themes":["Orion","Vega"],"script":["Pixar"]}}"#;
        let read = StyleNames::from_json(edited);
        assert_eq!(read.names(), ["Orion", "Pixar"]);
        assert_eq!(read.allowed(StyleSection::Themes), ["Orion"]);
        assert!(read.allowed(StyleSection::Script).is_empty());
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
