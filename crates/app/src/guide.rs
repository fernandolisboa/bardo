//! The user guide (issue #106): the pages the Guide screen shows, read
//! from the same Markdown files the repository keeps in `docs/guide/`.
//! The files are embedded at build time, so the guide works offline and
//! there is no copy to keep in sync.
//!
//! A page is front matter (`id`, `title`, `group`, and the `place` and
//! `tour` it explains, if any), a `# Title`, an introduction, then
//! sections: each `## Heading` follows an `<a id="…"></a>` line, which
//! gives the section an id that stays the same in every language (GitHub
//! and the site link to it too). Links are Markdown links: another page
//! (`page.md#section`), a section of the same page (`#section`), a place
//! in Bardo (`bardo:go/<place>`), a tour (`bardo:tour/<tour>`), a control
//! to light at a place (`bardo:show/<place>#<anchor>`, #419), or the web.
//! A picture (`![…](../images/<file>)`) is one of the guide's own, shared
//! by both languages and embedded too ([`with_pictures`]).

use bardo_domain::{Network, Provider, TourId, UiLanguage};

use crate::{Destination, LibraryTab, SettingsTab, Stage, TourPlace};

#[cfg(test)]
mod gate;
mod rank;

/// One page in both languages, embedded from `docs/guide/<language>/`.
pub(crate) struct PageSource {
    pub(crate) id: &'static str,
    pub(crate) en_us: &'static str,
    pub(crate) pt_br: &'static str,
}

macro_rules! picture {
    ($file:literal) => {
        (
            $file,
            include_bytes!(concat!("../../../docs/guide/images/", $file)),
        )
    };
}

macro_rules! page {
    ($id:literal) => {
        PageSource {
            id: $id,
            en_us: include_str!(concat!("../../../docs/guide/en-US/", $id, ".md")),
            pt_br: include_str!(concat!("../../../docs/guide/pt-BR/", $id, ".md")),
        }
    };
}

/// The guide's pictures, from `docs/guide/images/`, by file name: the
/// finishes' test cards (#445), drawn by `bardo-media`'s `finish_cards`
/// example, and a video's scenes in each interface style, in each
/// language (#409), from the design sheets' walk (`docs/design/styles/`).
pub(crate) const GUIDE_PICTURES: &[(&str, &[u8])] = &[
    picture!("finish-none.jpg"),
    picture!("finish-documentary.jpg"),
    picture!("finish-aged.jpg"),
    picture!("finish-cinematic.jpg"),
    picture!("finish-vivid.jpg"),
    picture!("style-bancada-en.jpg"),
    picture!("style-palco-en.jpg"),
    picture!("style-caderno-en.jpg"),
    picture!("style-bancada-pt.jpg"),
    picture!("style-palco-pt.jpg"),
    picture!("style-caderno-pt.jpg"),
];

/// Where a page's link names a picture of the guide, next to the
/// languages' folders.
const PICTURES_AT: &str = "../images/";

/// The guide's pictures as `data:` addresses, encoded once.
fn picture_addresses() -> &'static std::collections::HashMap<&'static str, String> {
    use base64::Engine as _;
    static ADDRESSES: std::sync::OnceLock<std::collections::HashMap<&'static str, String>> =
        std::sync::OnceLock::new();
    ADDRESSES.get_or_init(|| {
        GUIDE_PICTURES
            .iter()
            .map(|(name, bytes)| {
                let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
                (*name, format!("data:image/jpeg;base64,{encoded}"))
            })
            .collect()
    })
}

/// The picture a page's link names, if the guide has it.
fn picture_of(url: &str) -> Option<&'static [u8]> {
    let name = url.strip_prefix(PICTURES_AT)?;
    GUIDE_PICTURES
        .iter()
        .find(|(file, _)| *file == name)
        .map(|(_, bytes)| *bytes)
}

/// `markdown` with each of the guide's pictures it names carried in its
/// link as a `data:` address, for what draws a page (the Guide screen and
/// the site): the pictures need no file beside the app. Search, excerpts
/// and what Ask Bardo sends keep the short link.
pub fn with_pictures(markdown: &str) -> std::borrow::Cow<'_, str> {
    if !markdown.contains(PICTURES_AT) {
        return std::borrow::Cow::Borrowed(markdown);
    }
    let mut out = String::with_capacity(markdown.len());
    let mut rest = markdown;
    while let Some(start) = rest.find("](") {
        let (before, after) = rest.split_at(start + 2);
        out.push_str(before);
        let end = after.find(')').unwrap_or(after.len());
        let url = &after[..end];
        let address = url
            .trim()
            .strip_prefix(PICTURES_AT)
            .and_then(|name| picture_addresses().get(name));
        match address {
            Some(address) => out.push_str(address),
            None => out.push_str(url),
        }
        rest = &after[end..];
    }
    out.push_str(rest);
    std::borrow::Cow::Owned(out)
}

/// Every page, in the order the contents list them within their group.
pub(crate) const GUIDE_PAGES: &[PageSource] = &[
    page!("what-bardo-is"),
    page!("install"),
    page!("api-keys"),
    page!("get-api-keys"),
    page!("ai-providers"),
    page!("claude-plan"),
    page!("chatgpt-plan"),
    page!("google-plan"),
    page!("first-video"),
    page!("your-projects"),
    page!("overview"),
    page!("global-library"),
    page!("ask-bardo"),
    page!("niche-research"),
    page!("themes-ranking"),
    page!("products"),
    page!("performance-metrics"),
    page!("projects"),
    page!("run-ahead"),
    page!("dossier"),
    page!("brief"),
    page!("script"),
    page!("ai-reviews"),
    page!("narration"),
    page!("capture"),
    page!("scenes"),
    page!("world"),
    page!("highlights"),
    page!("highlight"),
    page!("styles"),
    page!("clips"),
    page!("personas"),
    page!("templates"),
    page!("editor"),
    page!("render"),
    page!("channels"),
    page!("network-accounts"),
    page!("app-credentials"),
    page!("connect-youtube"),
    page!("connect-instagram"),
    page!("connect-tiktok"),
    page!("connect-x"),
    page!("platform-audits"),
    page!("uploading"),
    page!("exporting"),
    page!("missed-posts"),
    page!("background-agent"),
    page!("costs"),
    page!("metrics-sync"),
    page!("jobs"),
    page!("settings"),
    page!("language-and-help"),
    page!("about"),
    page!("storage"),
    page!("dossier-settings"),
    page!("checks-settings"),
    page!("media-banks"),
    page!("motion-guide-settings"),
    page!("custom-scene-settings"),
    page!("3d-scene-settings"),
    page!("project-keys"),
    page!("backup"),
    page!("data-and-keys"),
    page!("privacy"),
    page!("troubleshooting"),
    page!("glossary"),
    page!("shortcuts"),
];

/// Where a page sits in the contents, in this order. A group without
/// pages is left out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum GuideGroup {
    GettingStarted,
    Strategy,
    Production,
    Editing,
    Publishing,
    Costs,
    Reference,
}

impl GuideGroup {
    pub const ALL: [GuideGroup; 7] = [
        GuideGroup::GettingStarted,
        GuideGroup::Strategy,
        GuideGroup::Production,
        GuideGroup::Editing,
        GuideGroup::Publishing,
        GuideGroup::Costs,
        GuideGroup::Reference,
    ];

    pub fn code(self) -> &'static str {
        match self {
            GuideGroup::GettingStarted => "getting-started",
            GuideGroup::Strategy => "strategy",
            GuideGroup::Production => "production",
            GuideGroup::Editing => "editing",
            GuideGroup::Publishing => "publishing",
            GuideGroup::Costs => "costs",
            GuideGroup::Reference => "reference",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|group| group.code() == code)
    }
}

/// A place in Bardo a page explains or a link opens: a screen, a stage of
/// the open video project, or a Settings tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GuidePlace {
    Screen(Destination),
    Stage(Stage),
    Settings(SettingsTab),
    /// A tab of the global library.
    Library(LibraryTab),
}

impl GuidePlace {
    /// Every place a page can explain: the screens (the Guide itself
    /// aside), the project stages and the Settings tabs.
    pub fn all() -> Vec<GuidePlace> {
        let screens = Destination::ALL
            .into_iter()
            .filter(|place| *place != Destination::Guide)
            .map(GuidePlace::Screen);
        let stages = Stage::ALL.into_iter().map(GuidePlace::Stage);
        let tabs = SettingsTab::offered().map(GuidePlace::Settings);
        let library = LibraryTab::ALL.into_iter().map(GuidePlace::Library);
        screens.chain(stages).chain(tabs).chain(library).collect()
    }

    /// `research`, `videos/script`, `settings/keys`, `library/products`;
    /// `projects/script` from before Videos was named so.
    pub fn parse(code: &str) -> Option<Self> {
        match code.split_once('/') {
            None => Destination::from_code(code).map(GuidePlace::Screen),
            Some(("videos" | "projects", stage)) => Stage::from_code(stage).map(GuidePlace::Stage),
            Some(("settings", tab)) => SettingsTab::from_code(tab).map(GuidePlace::Settings),
            Some(("library", tab)) => LibraryTab::from_code(tab).map(GuidePlace::Library),
            Some(_) => None,
        }
    }

    pub fn code(self) -> String {
        match self {
            GuidePlace::Screen(place) => place.code().to_owned(),
            GuidePlace::Stage(stage) => format!("videos/{}", stage.code()),
            GuidePlace::Settings(tab) => format!("settings/{}", tab.code()),
            GuidePlace::Library(tab) => format!("library/{}", tab.code()),
        }
    }

    /// The screen that shows it.
    pub fn screen(self) -> Destination {
        match self {
            GuidePlace::Screen(place) => place,
            GuidePlace::Stage(_) => Destination::Videos,
            GuidePlace::Settings(_) => Destination::Settings,
            GuidePlace::Library(_) => Destination::Library,
        }
    }

    /// The places the guide must explain, each with a page and a tour of
    /// its own: every place [`GuidePlace::all`] lists but the Settings
    /// screen, which always shows one of its tabs (they carry its pages and
    /// tours), and the global library's tabs, which show screens the
    /// project's entries explain.
    pub fn covered() -> Vec<GuidePlace> {
        Self::all()
            .into_iter()
            .filter(|place| {
                *place != GuidePlace::Screen(Destination::Settings)
                    && !matches!(place, GuidePlace::Library(_))
            })
            .collect()
    }

    /// Where a tour of this place runs.
    pub fn tour_place(self) -> TourPlace {
        match self {
            GuidePlace::Screen(screen) => TourPlace::Screen(screen),
            GuidePlace::Stage(stage) => TourPlace::Stage(stage),
            GuidePlace::Settings(tab) => TourPlace::Settings(tab),
            GuidePlace::Library(_) => TourPlace::Screen(Destination::Library),
        }
    }

    /// The place a tour of `place` runs on; `None` for the missed posts
    /// list, which is no place to go to.
    pub fn of_tour(place: TourPlace) -> Option<Self> {
        match place {
            TourPlace::Screen(screen) => Some(GuidePlace::Screen(screen)),
            TourPlace::VideoList => Some(GuidePlace::Screen(Destination::Videos)),
            TourPlace::Stage(stage) => Some(GuidePlace::Stage(stage)),
            TourPlace::Settings(tab) => Some(GuidePlace::Settings(tab)),
            TourPlace::Missed => None,
        }
    }
}

/// Where a link in a page leads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuideLink {
    /// A page of the guide, at one of its sections or at its top.
    Page {
        page: String,
        section: Option<String>,
    },
    Tour(TourId),
    Go(GuidePlace),
    /// A pointer (#419): opens the place and lights the anchor.
    Show(crate::PointerTarget),
    /// A web address, opened in the browser.
    External(String),
}

impl GuideLink {
    /// What `url` leads to, read on page `from`; `None` for a link that
    /// leads nowhere Bardo knows.
    pub fn parse(url: &str, from: &str) -> Option<GuideLink> {
        let page_at = |target: &str| -> Option<GuideLink> {
            let (page, section) = match target.split_once('#') {
                Some((page, section)) => (page, Some(section)),
                None => (target, None),
            };
            let page = if page.is_empty() { from } else { page };
            let page = match (page, section) {
                // Settings › Checks took these from Settings › Dossier
                // (#878); a help answer may still link to them there.
                (
                    "dossier-settings",
                    Some("reuse-threshold" | "excerpts" | "variety" | "pacing"),
                ) => "checks-settings",
                // Settings' list gave these places of their own (#906).
                ("settings", Some("language" | "help-model" | "tours")) => "language-and-help",
                ("api-keys", Some("decision-engine" | "analysis-limit")) => "ai-providers",
                _ => page,
            };
            let valid = |part: &str| {
                !part.is_empty()
                    && part
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
            };
            (valid(page) && section.is_none_or(valid)).then(|| GuideLink::Page {
                page: page.to_owned(),
                section: section.map(str::to_owned),
            })
        };
        if let Some(rest) = url.strip_prefix("bardo:") {
            let (kind, target) = rest.split_once('/')?;
            return match kind {
                "guide" => page_at(target),
                "tour" => TourId::from_code(target).map(GuideLink::Tour),
                "go" => GuidePlace::parse(target).map(GuideLink::Go),
                "show" => crate::PointerTarget::parse(target).map(GuideLink::Show),
                _ => None,
            };
        }
        if url.starts_with("https://") {
            return Some(GuideLink::External(url.to_owned()));
        }
        if let Some(section) = url.strip_prefix('#') {
            return page_at(&format!("{from}#{section}"));
        }
        // Another page, as a file next to this one.
        let (file, section) = match url.split_once('#') {
            Some((file, section)) => (file, Some(section)),
            None => (url, None),
        };
        let page = file.strip_suffix(".md")?;
        match section {
            Some(section) => page_at(&format!("{page}#{section}")),
            None => page_at(page),
        }
    }
}

/// A section of a page: what "On this page" lists and links reach.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuideSection {
    /// The same in every language.
    pub id: String,
    pub title: String,
    /// Markdown, without its heading.
    pub body: String,
}

/// One page of the user guide, in one language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuidePage {
    /// The file name without `.md`, the same in every language.
    pub id: String,
    pub title: String,
    pub group: GuideGroup,
    /// The screen, stage or Settings tab the page explains.
    pub place: Option<GuidePlace>,
    /// The tour of that place.
    pub tour: Option<TourId>,
    /// Markdown before the first section.
    pub intro: String,
    pub sections: Vec<GuideSection>,
}

/// Why a page's source cannot be read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GuidePageError {
    #[error("the page does not start with front matter between --- lines")]
    NoFrontMatter,
    #[error("front matter line {0:?} is not `key: value`")]
    BadFrontMatter(String),
    #[error("unknown front matter field {0:?}")]
    UnknownField(String),
    #[error("front matter has no {0:?}")]
    MissingField(&'static str),
    #[error("unknown group {0:?}")]
    UnknownGroup(String),
    #[error("unknown place {0:?}")]
    UnknownPlace(String),
    #[error("unknown tour {0:?}")]
    UnknownTour(String),
    #[error("the page's # heading {0:?} is not its title")]
    TitleMismatch(String),
    #[error("the page has no # heading with its title")]
    TitleMissing,
    #[error("a ``` block is never closed")]
    UnclosedFence,
    #[error("the heading {0:?} has no <a id> line before it")]
    HeadingWithoutAnchor(String),
    #[error("the anchor {0:?} is not followed by a ## heading")]
    AnchorWithoutHeading(String),
    #[error("the section id {0:?} is used twice")]
    DuplicateSection(String),
}

/// The id of an `<a id="…"></a>` line.
fn anchor_id(line: &str) -> Option<&str> {
    line.trim()
        .strip_prefix("<a id=\"")?
        .strip_suffix("\"></a>")
        .filter(|id| !id.is_empty())
}

impl GuidePage {
    /// Reads a page's Markdown source.
    pub fn parse(source: &str) -> Result<GuidePage, GuidePageError> {
        // A Windows checkout may turn the files' line ends into CRLF, and
        // a Windows editor may start the file with a byte order mark.
        let source = source.replace("\r\n", "\n");
        let source = source.strip_prefix('\u{feff}').unwrap_or(&source);
        let rest = source
            .strip_prefix("---\n")
            .ok_or(GuidePageError::NoFrontMatter)?;
        let (front, body) = rest
            .split_once("\n---\n")
            .ok_or(GuidePageError::NoFrontMatter)?;

        let (mut id, mut title, mut group, mut place, mut tour) = (None, None, None, None, None);
        for line in front.lines().filter(|line| !line.trim().is_empty()) {
            let (key, value) = line
                .split_once(':')
                .ok_or_else(|| GuidePageError::BadFrontMatter(line.to_owned()))?;
            let value = value.trim().to_owned();
            match key.trim() {
                "id" => id = Some(value),
                "title" => title = Some(value),
                "group" => {
                    group = Some(
                        GuideGroup::from_code(&value).ok_or(GuidePageError::UnknownGroup(value))?,
                    );
                }
                "place" => {
                    place =
                        Some(GuidePlace::parse(&value).ok_or(GuidePageError::UnknownPlace(value))?);
                }
                "tour" => {
                    tour =
                        Some(TourId::from_code(&value).ok_or(GuidePageError::UnknownTour(value))?);
                }
                other => return Err(GuidePageError::UnknownField(other.to_owned())),
            }
        }
        let id = id.ok_or(GuidePageError::MissingField("id"))?;
        let title = title.ok_or(GuidePageError::MissingField("title"))?;
        let group = group.ok_or(GuidePageError::MissingField("group"))?;

        let mut intro = Vec::new();
        let mut sections: Vec<GuideSection> = Vec::new();
        let mut body_lines = Vec::new();
        let mut anchor: Option<String> = None;
        let mut fenced = false;
        let mut titled = false;
        for line in body.lines() {
            if line.trim_start().starts_with("```") {
                fenced = !fenced;
            }
            if !fenced
                && !titled
                && sections.is_empty()
                && anchor.is_none()
                && let Some(heading) = line.strip_prefix("# ")
            {
                if heading.trim() != title {
                    return Err(GuidePageError::TitleMismatch(heading.trim().to_owned()));
                }
                titled = true;
                continue;
            }
            if !fenced {
                if let Some(id) = anchor_id(line) {
                    if let Some(id) = anchor.take() {
                        return Err(GuidePageError::AnchorWithoutHeading(id));
                    }
                    anchor = Some(id.to_owned());
                    continue;
                }
                if let Some(heading) = line.strip_prefix("## ") {
                    let id = anchor
                        .take()
                        .ok_or_else(|| GuidePageError::HeadingWithoutAnchor(heading.to_owned()))?;
                    if sections.iter().any(|section| section.id == id) {
                        return Err(GuidePageError::DuplicateSection(id));
                    }
                    if let Some(last) = sections.last_mut() {
                        last.body = std::mem::take(&mut body_lines).join("\n").trim().to_owned();
                    } else {
                        intro = std::mem::take(&mut body_lines);
                    }
                    sections.push(GuideSection {
                        id,
                        title: heading.trim().to_owned(),
                        body: String::new(),
                    });
                    continue;
                }
                if anchor.is_some() && !line.trim().is_empty() {
                    return Err(GuidePageError::AnchorWithoutHeading(
                        anchor.unwrap_or_default(),
                    ));
                }
            }
            body_lines.push(line);
        }
        if let Some(id) = anchor {
            return Err(GuidePageError::AnchorWithoutHeading(id));
        }
        if fenced {
            return Err(GuidePageError::UnclosedFence);
        }
        if !titled {
            return Err(GuidePageError::TitleMissing);
        }
        match sections.last_mut() {
            Some(last) => last.body = body_lines.join("\n").trim().to_owned(),
            None => intro = body_lines,
        }
        Ok(GuidePage {
            id,
            title,
            group,
            place,
            tour,
            intro: intro.join("\n").trim().to_owned(),
            sections,
        })
    }

    pub fn section(&self, id: &str) -> Option<&GuideSection> {
        self.sections.iter().find(|section| section.id == id)
    }

    /// Every link target in the page, as written.
    pub fn links(&self) -> Vec<String> {
        std::iter::once(self.intro.as_str())
            .chain(self.sections.iter().map(|section| section.body.as_str()))
            .flat_map(links_in)
            .collect()
    }
}

/// The targets of the Markdown links in `markdown` (`[text](target)`).
fn links_in(markdown: &str) -> Vec<String> {
    let mut links = Vec::new();
    let mut rest = markdown;
    while let Some(start) = rest.find("](") {
        let after = &rest[start + 2..];
        let Some(end) = after.find(')') else {
            break;
        };
        links.push(after[..end].trim().to_owned());
        rest = &after[end..];
    }
    links
}

/// Markdown as the words a reader sees: link text without its target, no
/// emphasis, code marks, table bars or list marks.
pub fn plain_text(markdown: &str) -> String {
    let mut out = String::with_capacity(markdown.len());
    let mut chars = markdown.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            // `](target)`: keep the text before, drop the target.
            ']' if chars.peek() == Some(&'(') => {
                for skipped in chars.by_ref() {
                    if skipped == ')' {
                        break;
                    }
                }
            }
            '[' | '*' | '`' | '|' | '#' => {}
            // A picture's mark: its words are its alternative text.
            '!' if chars.peek() == Some(&'[') => {}
            '\n' => out.push(' '),
            c => out.push(c),
        }
    }
    // A no-break space stays: it holds an amount together ("US$ 5").
    let words: Vec<&str> = out
        .split(|c: char| c.is_whitespace() && c != '\u{a0}')
        .filter(|word| !word.chars().all(|c| c == '-' || c == ':'))
        .collect();
    words.join(" ")
}

/// Folds text for search: lower case and without accents, one char for
/// one char, so positions in the folded text are positions in the text.
pub fn fold(text: &str) -> Vec<char> {
    text.chars()
        .map(|c| {
            let lower = c.to_lowercase().next().unwrap_or(c);
            match lower {
                'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' => 'a',
                'é' | 'è' | 'ê' | 'ë' => 'e',
                'í' | 'ì' | 'î' | 'ï' => 'i',
                'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
                'ú' | 'ù' | 'û' | 'ü' => 'u',
                'ç' => 'c',
                'ñ' => 'n',
                'ý' | 'ÿ' => 'y',
                // Typed as a plain space in a search.
                '\u{a0}' => ' ',
                other => other,
            }
        })
        .collect()
}

/// A search result: a page, or one of its sections.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuideHit {
    pub page: String,
    pub section: Option<String>,
    pub page_title: String,
    /// The section's title, when the hit is a section.
    pub section_title: Option<String>,
    /// The words around the first match.
    pub snippet: String,
}

/// The most results the Guide's field lists.
const MAX_HITS: usize = 40;
/// The most sections a question's excerpts hold.
pub const MAX_EXCERPT_SECTIONS: usize = 12;
/// The most words a question's excerpts hold.
pub const MAX_EXCERPT_WORDS: usize = 4_000;
/// Characters of context on each side of a match in a snippet.
const SNIPPET_CONTEXT: usize = 60;

/// The user guide in one language.
#[derive(Debug, Clone)]
pub struct Guide {
    language: UiLanguage,
    pages: Vec<GuidePage>,
    index: rank::Index,
}

impl Guide {
    /// The embedded pages. They ship inside the binary and are checked by
    /// tests, so a page that does not parse is a build defect.
    pub fn load(language: UiLanguage) -> Self {
        // A tab this copy of Bardo does not show has no page either.
        Self::load_with(language, crate::three_d_offered())
    }

    /// The pages of an installed Bardo, for the site.
    pub(crate) fn load_released(language: UiLanguage) -> Self {
        Self::load_with(language, crate::blender_room::THREE_D_IN_RELEASES)
    }

    fn load_with(language: UiLanguage, three_d: bool) -> Self {
        let pages = GUIDE_PAGES
            .iter()
            .map(|source| {
                let text = match language {
                    UiLanguage::EnUs => source.en_us,
                    UiLanguage::PtBr => source.pt_br,
                };
                GuidePage::parse(text).unwrap_or_else(|error| {
                    panic!("docs/guide/{language}/{}.md is invalid: {error}", source.id)
                })
            })
            .filter(|page| three_d || page.place != Some(GuidePlace::Settings(SettingsTab::ThreeD)))
            .collect::<Vec<_>>();
        Self::from_parsed(language, pages)
    }

    fn from_parsed(language: UiLanguage, pages: Vec<GuidePage>) -> Self {
        let index = rank::Index::build(language, &pages);
        Self {
            language,
            pages,
            index,
        }
    }

    /// A guide of other pages, for tests.
    #[cfg(test)]
    pub(crate) fn from_pages(language: UiLanguage, pages: Vec<GuidePage>) -> Self {
        Self::from_parsed(language, pages)
    }

    pub fn language(&self) -> UiLanguage {
        self.language
    }

    pub fn pages(&self) -> &[GuidePage] {
        &self.pages
    }

    pub fn page(&self, id: &str) -> Option<&GuidePage> {
        self.pages.iter().find(|page| page.id == id)
    }

    /// The page the guide opens on when nothing better fits.
    pub fn first(&self) -> &GuidePage {
        self.contents()
            .first()
            .and_then(|(_, pages)| pages.first().copied())
            .expect("the guide has pages")
    }

    /// The table of contents: the groups with pages, in order, each with its
    /// pages.
    pub fn contents(&self) -> Vec<(GuideGroup, Vec<&GuidePage>)> {
        GuideGroup::ALL
            .into_iter()
            .map(|group| {
                let pages = self
                    .pages
                    .iter()
                    .filter(|page| page.group == group)
                    .collect();
                (group, pages)
            })
            .filter(|(_, pages): &(GuideGroup, Vec<&GuidePage>)| !pages.is_empty())
            .collect()
    }

    /// The page F1 opens at `place`: the one that explains it, else the
    /// one that explains its screen, else the first page.
    pub fn page_at(&self, place: Option<GuidePlace>) -> &GuidePage {
        let explaining =
            |place: GuidePlace| self.pages.iter().find(|page| page.place == Some(place));
        place
            .and_then(|place| {
                explaining(place).or_else(|| explaining(GuidePlace::Screen(place.screen())))
            })
            .unwrap_or_else(|| self.first())
    }

    /// The pages and sections that answer `question` best, for the
    /// Guide's field: the same ranking as [`Guide::excerpts`], with the
    /// words around the first match.
    pub fn ranked(&self, question: &str, place: Option<GuidePlace>) -> Vec<GuideHit> {
        self.index
            .rank(self.language, &self.pages, question, place, true)
            .into_iter()
            .take(MAX_HITS)
            .map(|scored| {
                let unit = &self.index.units[scored.unit];
                let page = &self.pages[unit.page];
                let section = unit.section.map(|ix| &page.sections[ix]);
                GuideHit {
                    page: page.id.clone(),
                    section: section.map(|section| section.id.clone()),
                    page_title: page.title.clone(),
                    section_title: section.map(|section| section.title.clone()),
                    snippet: snippet(&unit.text, scored.first_match),
                }
            })
            .collect()
    }

    /// What is sent to answer `question`, asked from `place`: the best
    /// units in order, up to [`MAX_EXCERPT_SECTIONS`] sections and
    /// [`MAX_EXCERPT_WORDS`] words. A page's introduction rides along with
    /// the first of its sections, inside the words and outside the
    /// sections. A unit that would pass the words is left out, and a later,
    /// shorter one may still fit.
    pub fn excerpts(&self, question: &str, place: Option<GuidePlace>) -> Vec<GuideExcerpt> {
        let mut out: Vec<GuideExcerpt> = Vec::new();
        let mut words = 0;
        let mut sections = 0;
        let excerpt = GuideExcerpt::of;
        // A question sent is whole: its last word is no prefix.
        for scored in self
            .index
            .rank(self.language, &self.pages, question, place, false)
        {
            if sections == MAX_EXCERPT_SECTIONS {
                break;
            }
            let unit = &self.index.units[scored.unit];
            let page = &self.pages[unit.page];
            let has_intro = |out: &[GuideExcerpt]| {
                out.iter()
                    .any(|excerpt| excerpt.page == page.id && excerpt.section.is_none())
            };
            match unit.section {
                None => {
                    if has_intro(&out) {
                        continue;
                    }
                    let intro = excerpt(page, None);
                    if words + intro.words <= MAX_EXCERPT_WORDS {
                        words += intro.words;
                        out.push(intro);
                    }
                }
                Some(ix) => {
                    let section = excerpt(page, Some(&page.sections[ix]));
                    let intro = (!has_intro(&out) && !page.intro.trim().is_empty())
                        .then(|| excerpt(page, None));
                    let cost = section.words + intro.as_ref().map_or(0, |intro| intro.words);
                    if words + cost > MAX_EXCERPT_WORDS {
                        continue;
                    }
                    words += cost;
                    sections += 1;
                    out.extend(intro);
                    out.push(section);
                }
            }
        }
        out
    }
}

/// A unit of the guide sent to answer a question: a section, or a page's
/// introduction.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct GuideExcerpt {
    pub page: String,
    /// `None` for the page's introduction.
    pub section: Option<String>,
    pub page_title: String,
    pub section_title: Option<String>,
    /// The unit's Markdown, without its heading.
    pub markdown: String,
    /// How many words `markdown` holds.
    pub words: usize,
}

impl GuideExcerpt {
    /// `section` of `page`, or the page's introduction for `None`.
    pub fn of(page: &GuidePage, section: Option<&GuideSection>) -> GuideExcerpt {
        let markdown = section.map_or(&page.intro, |section| &section.body).clone();
        GuideExcerpt {
            page: page.id.clone(),
            section: section.map(|section| section.id.clone()),
            page_title: page.title.clone(),
            section_title: section.map(|section| section.title.clone()),
            words: markdown.split_whitespace().count(),
            markdown,
        }
    }

    /// `page#section`, or `page` for an introduction: how a help answer
    /// names it as a source.
    pub fn source(&self) -> String {
        match &self.section {
            Some(section) => format!("{}#{section}", self.page),
            None => self.page.clone(),
        }
    }
}

impl Guide {
    /// The unit `source` names (`page#section`, or `page` for its
    /// introduction), if the guide has it.
    pub fn excerpt(&self, source: &str) -> Option<GuideExcerpt> {
        let (page, section) = match source.split_once('#') {
            Some((page, section)) => (page, Some(section)),
            None => (source, None),
        };
        let page = self.page(page)?;
        match section {
            Some(id) => Some(GuideExcerpt::of(page, Some(page.section(id)?))),
            None => Some(GuideExcerpt::of(page, None)),
        }
    }
}

/// The text around char `at`, or the text's start, cut at words.
fn snippet(text: &str, at: Option<usize>) -> String {
    let chars: Vec<char> = text.chars().collect();
    let at = at.unwrap_or(0);
    let mut start = at.saturating_sub(SNIPPET_CONTEXT);
    let mut end = (at + SNIPPET_CONTEXT * 2).min(chars.len());
    while start > 0 && !chars[start - 1].is_whitespace() {
        start -= 1;
    }
    while end < chars.len() && !chars[end].is_whitespace() {
        end += 1;
    }
    let mut out: String = chars[start..end].iter().collect();
    out = out.trim().to_owned();
    if start > 0 {
        out.insert(0, '…');
    }
    if end < chars.len() {
        out.push('…');
    }
    out
}

/// What is wrong between the two languages' pages: a page or section
/// missing from one, or a different group, place or tour.
pub(crate) fn sync_problems(en_us: &[GuidePage], pt_br: &[GuidePage]) -> Vec<String> {
    let mut problems = Vec::new();
    for page in en_us {
        let Some(other) = pt_br.iter().find(|other| other.id == page.id) else {
            problems.push(format!("{}: missing in pt-BR", page.id));
            continue;
        };
        if (page.group, page.place, page.tour) != (other.group, other.place, other.tour) {
            problems.push(format!("{}: group, place or tour differ", page.id));
        }
        let ids = |page: &GuidePage| -> Vec<String> {
            page.sections
                .iter()
                .map(|section| section.id.clone())
                .collect()
        };
        if ids(page) != ids(other) {
            problems.push(format!(
                "{}: sections differ: {:?} and {:?}",
                page.id,
                ids(page),
                ids(other)
            ));
        }
    }
    for page in pt_br {
        if !en_us.iter().any(|other| other.id == page.id) {
            problems.push(format!("{}: missing in en-US", page.id));
        }
    }
    problems
}

/// What a setup screen in Settings walks through: getting an API key, or
/// registering a network's app (issue #129), or the network's audits and
/// reviews of that app (issue #141).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SetupTarget {
    Key(Provider),
    App(Network),
    Audit(Network),
}

impl SetupTarget {
    /// Every key and every network app the Settings tabs ask for, then the
    /// audits of those apps.
    pub fn all() -> Vec<SetupTarget> {
        Provider::with_keys()
            .map(SetupTarget::Key)
            .chain(Network::sign_in_networks().map(SetupTarget::App))
            .chain(Network::sign_in_networks().map(SetupTarget::Audit))
            .collect()
    }

    /// The tab it opens on: the one with its card.
    pub fn tab(self) -> SettingsTab {
        match self {
            SetupTarget::Key(_) => SettingsTab::Keys,
            SetupTarget::App(_) | SetupTarget::Audit(_) => SettingsTab::Networks,
        }
    }

    /// Whether the screen ends with a card to paste into. An audit happens
    /// on the network's site alone.
    pub fn has_card(self) -> bool {
        !matches!(self, SetupTarget::Audit(_))
    }

    /// The guide page that walks through it, and the sections of that page
    /// the setup screen shows, in order. The guide is the one source of the
    /// steps; the screen adds the card's fields after them.
    pub fn steps(self) -> (&'static str, &'static [&'static str]) {
        match self {
            SetupTarget::Key(provider) => (
                "get-api-keys",
                match provider {
                    Provider::Claude => &["claude"],
                    Provider::OpenAi => &["openai"],
                    Provider::ElevenLabs => &["elevenlabs"],
                    Provider::Gemini => &["gemini"],
                    Provider::Higgsfield => &["higgsfield"],
                    Provider::HiggsfieldPlan => &["higgsfield-plan"],
                    Provider::Kling => &["kling"],
                    Provider::BytePlus => &["byteplus"],
                    Provider::TypeSafe => &["typesafe"],
                    Provider::YouTubeData => &["youtube-data"],
                    Provider::Firecrawl => &["firecrawl"],
                    // No key: the Claude plan is the user's own Claude Code.
                    Provider::ClaudePlan => return ("claude-plan", &["install", "sign-in"]),
                    // No key: the ChatGPT plan is a sign-in at OpenAI.
                    Provider::ChatGptPlan => return ("chatgpt-plan", &["sign-in"]),
                    // No key: the Google AI plan is the user's own
                    // Antigravity command line.
                    Provider::GooglePlan => return ("google-plan", &["install", "sign-in"]),
                    // No key: X is reached through the connected account.
                    Provider::X => return SetupTarget::App(Network::X).steps(),
                },
            ),
            SetupTarget::App(network) => match network {
                Network::YouTube => (
                    "connect-youtube",
                    &["need", "project", "consent", "client", "save"],
                ),
                Network::InstagramReels => ("connect-instagram", &["need", "app", "save"]),
                Network::TikTok => (
                    "connect-tiktok",
                    &["need", "register", "products", "sandbox", "review", "save"],
                ),
                Network::X => ("connect-x", &["need", "app", "credits", "save"]),
                // No app to register: Kick is exported by hand.
                Network::Kick => ("app-credentials", &["networks"]),
            },
            SetupTarget::Audit(network) => (
                "platform-audits",
                match network {
                    Network::YouTube => &[
                        "youtube-need",
                        "youtube-private",
                        "youtube-asks",
                        "youtube-form",
                        "youtube-after",
                    ],
                    Network::InstagramReels => {
                        &["instagram-need", "instagram-asks", "instagram-after"]
                    }
                    Network::TikTok => &["tiktok-need", "tiktok-asks", "tiktok-after"],
                    Network::X => &["x-need", "x-asks", "x-after"],
                    // No app, so nothing to audit.
                    Network::Kick => &["summary"],
                },
            ),
        }
    }
}

/// The steps a setup screen shows, in the guide's language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetupSteps {
    /// The page they come from, for its other links.
    pub page: String,
    pub sections: Vec<GuideSection>,
}

impl SetupSteps {
    /// The text of the steps' first fenced code block, which the screen
    /// offers to copy: what a form on the network's site asks for (the
    /// YouTube audit's API use).
    pub fn copy_block(&self) -> Option<String> {
        self.sections
            .iter()
            .find_map(|section| first_code_block(&section.body))
    }
}

/// The lines between the first ```` ``` ```` fence of `markdown` and the
/// one closing it.
fn first_code_block(markdown: &str) -> Option<String> {
    let mut lines = markdown.lines();
    let fence = lines.find(|line| line.trim_start().starts_with("```"))?;
    let indent = fence.len() - fence.trim_start().len();
    let mut block = Vec::new();
    for line in lines {
        if line.trim_start().starts_with("```") {
            return Some(block.join("\n"));
        }
        // A block inside a list item is indented with it.
        block.push(line.get(indent..).unwrap_or(line.trim_start()));
    }
    None
}

impl Guide {
    /// The steps for `target`, or `None` if the guide lost a section (a
    /// test keeps that from shipping).
    pub fn setup(&self, target: SetupTarget) -> Option<SetupSteps> {
        let (page, sections) = target.steps();
        let found = self.page(page)?;
        let sections = sections
            .iter()
            .map(|id| found.section(id).cloned())
            .collect::<Option<Vec<_>>>()?;
        Some(SetupSteps {
            page: page.to_owned(),
            sections,
        })
    }
}

/// Every link in `pages` that leads nowhere: an unknown page, section,
/// tour or place, or a web address that is not https.
pub(crate) fn link_problems(pages: &[GuidePage]) -> Vec<String> {
    let mut problems = Vec::new();
    for page in pages {
        for url in page.links() {
            if picture_of(&url).is_some() {
                continue;
            }
            let resolved = match GuideLink::parse(&url, &page.id) {
                Some(GuideLink::Page {
                    page: target,
                    section,
                }) => pages
                    .iter()
                    .find(|page| page.id == target)
                    .is_some_and(|target| {
                        section.is_none_or(|section| target.section(&section).is_some())
                    }),
                Some(GuideLink::External(url)) => url.starts_with("https://"),
                // A pointer's place and anchor were checked as it was read.
                Some(GuideLink::Tour(_) | GuideLink::Go(_) | GuideLink::Show(_)) => true,
                None => false,
            };
            if !resolved {
                problems.push(format!("{}: {url}", page.id));
            }
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Text;
    use crate::Tour;

    const PAGE: &str = "---
id: sample
title: A sample
group: strategy
place: projects/script
tour: welcome
---

# A sample

The intro, with [a link](other.md#part).

<a id=\"first\"></a>
## First part

Text of the **first** part.

### A smaller heading

```
## not a section
```

<a id=\"second\"></a>
## Second part

[Research](bardo:go/research) and [the tour](bardo:tour/welcome).
";

    fn page(source: &str) -> GuidePage {
        GuidePage::parse(source).unwrap()
    }

    fn sample(id: &str, sections: &[&str], links: &str) -> GuidePage {
        GuidePage {
            id: id.to_owned(),
            title: id.to_owned(),
            group: GuideGroup::Reference,
            place: None,
            tour: None,
            intro: links.to_owned(),
            sections: sections
                .iter()
                .map(|id| GuideSection {
                    id: (*id).to_owned(),
                    title: (*id).to_owned(),
                    body: String::new(),
                })
                .collect(),
        }
    }

    fn both() -> (Guide, Guide) {
        (Guide::load(UiLanguage::EnUs), Guide::load(UiLanguage::PtBr))
    }

    #[test]
    fn the_guide_carries_every_picture_in_its_folder_and_no_other() {
        let folder =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/guide/images");
        let mut on_disk: Vec<String> = std::fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        on_disk.sort();
        let mut carried: Vec<String> = GUIDE_PICTURES
            .iter()
            .map(|(name, _)| (*name).to_owned())
            .collect();
        carried.sort();
        assert_eq!(on_disk, carried);
    }

    #[test]
    fn a_page_draws_its_pictures_from_inside_the_app_and_keeps_other_links() {
        let markdown = "See ![Aged](../images/finish-aged.jpg) and [Channels](channels.md), \
                        not ![Gone](../images/gone.jpg).";
        let drawn = with_pictures(markdown);
        assert!(
            drawn.contains("![Aged](data:image/jpeg;base64,/9j/"),
            "{drawn}"
        );
        assert!(drawn.contains("[Channels](channels.md)"));
        assert!(
            drawn.contains("![Gone](../images/gone.jpg)"),
            "an unknown one stays"
        );
        assert!(matches!(
            with_pictures("No picture."),
            std::borrow::Cow::Borrowed(_)
        ));
        // The words of a picture are its alternative text.
        let text = plain_text(markdown);
        assert!(text.starts_with("See Aged and Channels"), "{text}");
    }

    /// Issue #409: the Guide shows each interface style as it is, in the
    /// reader's language.
    #[test]
    fn every_interface_style_shows_on_the_settings_page_in_its_language() {
        for (guide, code) in [
            (Guide::load(UiLanguage::EnUs), "en"),
            (Guide::load(UiLanguage::PtBr), "pt"),
        ] {
            let links = guide.page("settings").unwrap().links();
            for style in bardo_domain::UiStyle::ALL {
                let picture = format!("../images/style-{}-{code}.jpg", style.code());
                assert!(picture_of(&picture).is_some(), "{picture} is carried");
                assert!(links.contains(&picture), "{picture} on the settings page");
            }
        }
    }

    #[test]
    fn every_finish_shows_on_the_test_card_in_both_guides() {
        let (en, pt) = both();
        for guide in [en, pt] {
            let editor = guide.page("editor").unwrap();
            let links = editor.links();
            // Neutral draws as None on the card: one picture shows both.
            for finish in bardo_domain::Finish::ALL
                .into_iter()
                .filter(|finish| *finish != bardo_domain::Finish::Neutral)
            {
                let picture = format!("../images/finish-{}.jpg", finish.code());
                assert!(picture_of(&picture).is_some(), "{picture} is carried");
                assert!(links.contains(&picture), "{picture} on the editor page");
            }
        }
    }

    #[test]
    fn a_page_reads_its_front_matter_intro_and_sections() {
        let page = page(PAGE);
        assert_eq!(page.id, "sample");
        assert_eq!(page.title, "A sample");
        assert_eq!(page.group, GuideGroup::Strategy);
        assert_eq!(page.place, Some(GuidePlace::Stage(Stage::Script)));
        assert_eq!(page.tour, Some(TourId::Welcome));
        assert_eq!(page.intro, "The intro, with [a link](other.md#part).");
        let ids: Vec<&str> = page.sections.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["first", "second"]);
        assert_eq!(page.sections[0].title, "First part");
        assert!(
            page.sections[0]
                .body
                .starts_with("Text of the **first** part.")
        );
        assert!(
            page.sections[0].body.contains("## not a section"),
            "a fenced block keeps its lines"
        );
        assert!(page.sections[0].body.contains("### A smaller heading"));
        assert_eq!(page.section("second").unwrap().title, "Second part");
    }

    #[test]
    fn windows_line_ends_and_byte_order_mark_read_the_same() {
        assert_eq!(page(&PAGE.replace('\n', "\r\n")), page(PAGE));
        assert_eq!(page(&format!("\u{feff}{PAGE}")), page(PAGE));
    }

    #[test]
    fn a_page_lists_its_links() {
        assert_eq!(
            page(PAGE).links(),
            ["other.md#part", "bardo:go/research", "bardo:tour/welcome"]
        );
    }

    #[test]
    fn a_broken_page_says_why() {
        let with = |from: &str, to: &str| GuidePage::parse(&PAGE.replacen(from, to, 1));
        assert_eq!(
            GuidePage::parse("# No front matter"),
            Err(GuidePageError::NoFrontMatter)
        );
        assert_eq!(
            with("group: strategy\n", ""),
            Err(GuidePageError::MissingField("group"))
        );
        assert_eq!(
            with("group: strategy", "group: cooking"),
            Err(GuidePageError::UnknownGroup("cooking".into()))
        );
        assert_eq!(
            with("place: projects/script", "place: projects/bake"),
            Err(GuidePageError::UnknownPlace("projects/bake".into()))
        );
        assert_eq!(
            with("tour: welcome", "tour: nowhere"),
            Err(GuidePageError::UnknownTour("nowhere".into()))
        );
        assert_eq!(
            with("tour: welcome", "author: someone"),
            Err(GuidePageError::UnknownField("author".into()))
        );
        assert_eq!(
            with("# A sample", "# Another title"),
            Err(GuidePageError::TitleMismatch("Another title".into()))
        );
        assert_eq!(with("# A sample\n", ""), Err(GuidePageError::TitleMissing));
        assert_eq!(
            GuidePage::parse(&format!("{PAGE}\n```\nnever closed")),
            Err(GuidePageError::UnclosedFence)
        );
        assert_eq!(
            with("<a id=\"second\"></a>\n", ""),
            Err(GuidePageError::HeadingWithoutAnchor("Second part".into()))
        );
        assert_eq!(
            with("## Second part\n", ""),
            Err(GuidePageError::AnchorWithoutHeading("second".into()))
        );
        assert_eq!(
            with("id=\"second\"", "id=\"first\""),
            Err(GuidePageError::DuplicateSection("first".into()))
        );
    }

    #[test]
    fn links_lead_to_pages_sections_tours_places_and_the_web() {
        let page = |page: &str, section: Option<&str>| {
            Some(GuideLink::Page {
                page: page.into(),
                section: section.map(Into::into),
            })
        };
        assert_eq!(
            GuideLink::parse("api-keys.md", "here"),
            page("api-keys", None)
        );
        assert_eq!(
            GuideLink::parse("api-keys.md#budgets", "here"),
            page("api-keys", Some("budgets"))
        );
        assert_eq!(
            GuideLink::parse("#flow", "here"),
            page("here", Some("flow"))
        );
        assert_eq!(
            GuideLink::parse("bardo:guide/glossary#editing", "here"),
            page("glossary", Some("editing"))
        );
        // Sections that moved to a page of their own.
        assert_eq!(
            GuideLink::parse("bardo:guide/dossier-settings#variety", "here"),
            page("checks-settings", Some("variety"))
        );
        assert_eq!(
            GuideLink::parse("dossier-settings.md#licences", "here"),
            page("dossier-settings", Some("licences"))
        );
        assert_eq!(
            GuideLink::parse("bardo:tour/welcome", "here"),
            Some(GuideLink::Tour(TourId::Welcome))
        );
        assert_eq!(
            GuideLink::parse("bardo:go/settings/keys", "here"),
            Some(GuideLink::Go(GuidePlace::Settings(SettingsTab::Keys)))
        );
        assert_eq!(
            GuideLink::parse("bardo:go/projects/render", "here"),
            Some(GuideLink::Go(GuidePlace::Stage(Stage::Render)))
        );
        assert_eq!(
            GuideLink::parse("bardo:show/products#new-product", "here"),
            Some(GuideLink::Show(
                crate::PointerTarget::parse("products#new-product").unwrap()
            ))
        );
        assert_eq!(
            GuideLink::parse("bardo:show/app#open-project", "here"),
            Some(GuideLink::Show(crate::PointerTarget::switcher()))
        );
        assert_eq!(
            GuideLink::parse("https://example.com/a", "here"),
            Some(GuideLink::External("https://example.com/a".into()))
        );
        for broken in [
            "bardo:go/kitchen",
            // A pointer names a place and one of its anchors.
            "bardo:show/products",
            "bardo:show/kitchen#new-product",
            "bardo:show/products#nowhere",
            "bardo:show/costs#new-product",
            "bardo:tour/nowhere",
            "bardo:open/research",
            "../adr/0001.md",
            "file.txt",
            "Page.md",
            "javascript:alert(1)",
            "http://example.com",
        ] {
            assert_eq!(GuideLink::parse(broken, "here"), None, "{broken}");
        }
    }

    #[test]
    fn places_read_back_from_their_codes() {
        for place in GuidePlace::all() {
            assert_eq!(GuidePlace::parse(&place.code()), Some(place), "{place:?}");
        }
        assert_eq!(GuidePlace::parse("settings/kitchen"), None);
        assert_eq!(GuidePlace::parse("themes/script"), None);
        assert!(!GuidePlace::all().contains(&GuidePlace::Screen(Destination::Guide)));
    }

    #[test]
    fn links_from_before_the_project_navigation_still_land() {
        let go = |link: &str| match GuideLink::parse(link, "here") {
            Some(GuideLink::Go(place)) => Some(place),
            _ => None,
        };
        let screen = |place| Some(GuidePlace::Screen(place));
        assert_eq!(go("bardo:go/projects"), screen(Destination::Videos));
        assert_eq!(go("bardo:go/personas"), screen(Destination::Narrators));
        assert_eq!(go("bardo:go/research"), screen(Destination::Research));
        assert_eq!(go("bardo:go/themes"), screen(Destination::Themes));
        assert_eq!(
            go("bardo:go/projects/clips"),
            Some(GuidePlace::Stage(Stage::Clips))
        );
        assert_eq!(
            go("bardo:go/videos/clips"),
            Some(GuidePlace::Stage(Stage::Clips))
        );
        assert_eq!(
            go("bardo:go/library/products"),
            Some(GuidePlace::Library(LibraryTab::Products))
        );
        assert_eq!(GuidePlace::Stage(Stage::Clips).code(), "videos/clips");
    }

    #[test]
    fn plain_text_keeps_what_a_reader_sees() {
        assert_eq!(
            plain_text(
                "Save **keys** in [Settings](bardo:go/settings/keys).\n\n| A | B |\n| --- | --- |\n| `x` | y |"
            ),
            "Save keys in Settings. A B x y"
        );
    }

    #[test]
    fn folding_ignores_case_and_accents() {
        assert_eq!(fold("Narração ÉPICA"), fold("narracao epica"));
        assert_eq!(fold("Ação").len(), "Ação".chars().count());
    }

    #[test]
    fn ranking_ignores_accents_and_case() {
        let guide = Guide::load(UiLanguage::PtBr);
        let hits = guide.ranked("narracao", None);
        assert!(!hits.is_empty());
        assert!(
            hits.iter()
                .any(|hit| hit.page == "narration"
                    || hit.snippet.to_lowercase().contains("narração")),
            "{hits:?}"
        );
        assert_eq!(guide.ranked("NARRAÇÃO", None), hits);
    }

    #[test]
    fn ranking_weighs_headings_and_needs_no_every_word() {
        let guide = Guide::load(UiLanguage::EnUs);
        let hits = guide.ranked("budget", None);
        assert!(
            hits.iter().take(3).any(|hit| hit
                .section_title
                .as_deref()
                .is_some_and(|title| title.contains("udget"))),
            "a heading match comes first: {hits:?}"
        );
        assert!(
            hits.iter()
                .any(|hit| ![Some(&hit.page_title), hit.section_title.as_ref()]
                    .into_iter()
                    .flatten()
                    .any(|title| title.contains("udget"))),
            "text matches too: {hits:?}"
        );
        let with_noise = guide.ranked("budget zzzz", None);
        assert_eq!(
            with_noise[0],
            guide.ranked("budget ", None)[0],
            "a word the guide lacks is no bar"
        );
        assert!(guide.ranked("   ", None).is_empty());
        assert!(guide.ranked("zzzz", None).is_empty());
    }

    #[test]
    fn the_word_being_typed_matches_as_a_prefix() {
        let guide = Guide::load(UiLanguage::EnUs);
        let typing = guide.ranked("produ", None);
        assert!(
            typing.iter().any(|hit| hit.page == "products"),
            "{typing:?}"
        );
        assert!(
            guide.ranked("produ ", None).is_empty(),
            "a finished word is a whole word"
        );
        assert!(!guide.ranked("n", None).is_empty(), "from the first letter");
    }

    #[test]
    fn the_place_asked_from_lifts_its_page() {
        let guide = Guide::load(UiLanguage::EnUs);
        let question = "out of date";
        let anywhere = guide.ranked(question, None);
        let from_narration = guide.ranked(question, Some(GuidePlace::Stage(Stage::Narration)));
        let at = |hits: &[GuideHit]| hits.iter().position(|hit| hit.page == "narration").unwrap();
        assert!(at(&from_narration) < at(&anywhere), "{anywhere:?}");
        assert_eq!(from_narration[0].page, "narration");
    }

    #[test]
    fn excerpts_stay_within_twelve_sections_and_four_thousand_words() {
        let guide = Guide::load(UiLanguage::EnUs);
        for question in [
            "how do I upload a video to youtube and schedule it",
            "a b c",
            "key",
        ] {
            let excerpts = guide.excerpts(question, None);
            let sections = excerpts
                .iter()
                .filter(|excerpt| excerpt.section.is_some())
                .count();
            let words: usize = excerpts.iter().map(|excerpt| excerpt.words).sum();
            assert!(sections <= MAX_EXCERPT_SECTIONS, "{question}: {sections}");
            assert!(words <= MAX_EXCERPT_WORDS, "{question}: {words}");
        }
        let many = guide.excerpts("video", None);
        assert_eq!(
            many.iter()
                .filter(|excerpt| excerpt.section.is_some())
                .count(),
            MAX_EXCERPT_SECTIONS
        );
    }

    #[test]
    fn an_introduction_rides_with_the_first_of_its_sections() {
        let guide = Guide::load(UiLanguage::EnUs);
        let excerpts = guide.excerpts("budget reached", None);
        for (ix, excerpt) in excerpts.iter().enumerate() {
            let page = guide.page(&excerpt.page).unwrap();
            let intros = excerpts
                .iter()
                .filter(|other| other.page == excerpt.page && other.section.is_none())
                .count();
            assert!(intros <= 1, "one introduction per page: {excerpts:?}");
            if excerpt.section.is_some() && !page.intro.trim().is_empty() {
                let intro = excerpts
                    .iter()
                    .position(|other| other.page == excerpt.page && other.section.is_none());
                assert!(intro.is_some_and(|intro| intro < ix), "{excerpts:?}");
            }
        }
        let words: usize = excerpts.iter().map(|excerpt| excerpt.words).sum();
        assert_eq!(
            words,
            excerpts
                .iter()
                .map(|excerpt| excerpt.markdown.split_whitespace().count())
                .sum::<usize>()
        );
    }

    #[test]
    fn ranking_the_whole_guide_keeps_up_with_typing() {
        // The Guide's field ranks every unit at each keystroke, on the
        // window's thread: it must stay well under a frame's worth of work
        // in a release build. Debug builds are slower; the bound is loose.
        let guide = Guide::load(UiLanguage::PtBr);
        let question = "por que não consigo criar um produto sem projeto aberto na biblioteca";
        let rounds = 20;
        let started = std::time::Instant::now();
        for _ in 0..rounds {
            std::hint::black_box(
                guide.excerpts(question, Some(GuidePlace::Screen(Destination::Products))),
            );
            std::hint::black_box(guide.ranked("p", None));
        }
        let each = started.elapsed() / (rounds * 2);
        eprintln!("ranking {} units: {each:?} each", guide.index.units.len());
        assert!(each < std::time::Duration::from_millis(100), "{each:?}");
    }

    #[test]
    fn a_snippet_shows_the_words_around_the_match() {
        let text = "one two three four five six seven eight nine ten ".repeat(10);
        let shown = snippet(&text, Some(200));
        assert!(shown.starts_with('…') && shown.ends_with('…'), "{shown}");
        assert!(shown.chars().count() <= SNIPPET_CONTEXT * 3 + 12);
        assert_eq!(snippet("short text", None), "short text");
    }

    #[test]
    fn contents_group_the_pages_and_leave_out_empty_groups() {
        let guide = Guide::load(UiLanguage::EnUs);
        let contents = guide.contents();
        let groups: Vec<GuideGroup> = contents.iter().map(|(group, _)| *group).collect();
        assert_eq!(
            groups,
            [
                GuideGroup::GettingStarted,
                GuideGroup::Strategy,
                GuideGroup::Production,
                GuideGroup::Editing,
                GuideGroup::Publishing,
                GuideGroup::Costs,
                GuideGroup::Reference
            ]
        );
        assert_eq!(guide.first().id, "what-bardo-is");
    }

    #[test]
    fn f1_opens_the_page_for_the_place_or_its_screen_or_the_first() {
        let guide = Guide::load(UiLanguage::EnUs);
        let keys = GuidePlace::Settings(SettingsTab::Keys);
        assert_eq!(guide.page_at(Some(keys)).id, "api-keys");
        assert_eq!(guide.page_at(None).id, "what-bardo-is");
        assert_eq!(
            guide.page_at(Some(GuidePlace::Stage(Stage::Script))).id,
            "script"
        );
        assert_eq!(
            guide.page_at(Some(GuidePlace::Stage(Stage::Edit))).id,
            "editor"
        );
        assert_eq!(
            guide.page_at(Some(GuidePlace::Stage(Stage::Publish))).id,
            "uploading"
        );
        assert_eq!(
            guide
                .page_at(Some(GuidePlace::Settings(SettingsTab::Networks)))
                .id,
            "app-credentials"
        );
        assert_eq!(
            guide
                .page_at(Some(GuidePlace::Settings(SettingsTab::Metrics)))
                .id,
            "metrics-sync"
        );
        assert_eq!(
            guide
                .page_at(Some(GuidePlace::Settings(SettingsTab::Appearance)))
                .id,
            "settings"
        );
        assert_eq!(
            guide
                .page_at(Some(GuidePlace::Screen(Destination::Costs)))
                .id,
            "costs"
        );
        assert_eq!(
            guide
                .page_at(Some(GuidePlace::Screen(Destination::Jobs)))
                .id,
            "jobs"
        );
    }

    // The sync tests: the two languages, the links, the tours and the
    // files all agree.

    #[test]
    fn every_page_parses_in_every_language_under_its_file_name() {
        for language in UiLanguage::ALL {
            let guide = Guide::load(language);
            for (page, source) in guide.pages().iter().zip(GUIDE_PAGES) {
                assert_eq!(page.id, source.id, "{language}");
                assert!(!page.sections.is_empty(), "{language}: {}", page.id);
            }
        }
    }

    #[test]
    fn both_languages_have_the_same_pages_and_sections() {
        let (en_us, pt_br) = both();
        let problems = sync_problems(en_us.pages(), pt_br.pages());
        assert!(problems.is_empty(), "{problems:#?}");
    }

    #[test]
    fn the_sync_check_catches_a_missing_translation() {
        let en_us = [sample("a", &["one", "two"], ""), sample("b", &[], "")];
        let pt_br = [sample("a", &["one"], "")];
        let problems = sync_problems(&en_us, &pt_br);
        assert_eq!(problems.len(), 2, "{problems:?}");

        let mut moved = sample("a", &["one", "two"], "");
        moved.place = Some(GuidePlace::Screen(Destination::Costs));
        assert_eq!(sync_problems(&en_us[..1], &[moved]).len(), 1);
    }

    #[test]
    fn every_link_resolves() {
        for language in UiLanguage::ALL {
            let guide = Guide::load(language);
            let problems = link_problems(guide.pages());
            assert!(problems.is_empty(), "{language}: {problems:#?}");
        }
    }

    #[test]
    fn the_link_check_catches_a_broken_link() {
        let pages = [
            sample(
                "a",
                &["one"],
                "[ok](b.md#two) [ok](#one) [ok](bardo:go/costs) \
                 [ok](bardo:show/products#new-product)",
            ),
            sample(
                "b",
                &["two"],
                "[bad](a.md#nine) [bad](c.md) [bad](http://x.org) [bad](bardo:go/x) \
                 [bad](bardo:show/products#nowhere) [bad](bardo:show/nowhere#header)",
            ),
        ];
        assert_eq!(
            link_problems(&pages).len(),
            6,
            "{:?}",
            link_problems(&pages)
        );
    }

    #[test]
    fn every_guide_file_is_embedded() {
        for language in UiLanguage::ALL {
            let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../docs/guide")
                .join(language.to_string());
            let mut files: Vec<String> = std::fs::read_dir(&folder)
                .unwrap()
                .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                .filter(|name| name.ends_with(".md"))
                .collect();
            files.sort();
            let mut embedded: Vec<String> = GUIDE_PAGES
                .iter()
                .map(|page| format!("{}.md", page.id))
                .collect();
            embedded.sort();
            assert_eq!(files, embedded, "{language}: add new pages to GUIDE_PAGES");
        }
    }

    #[test]
    fn the_chatgpt_plan_page_is_in_the_guide_while_its_route_is_on() {
        // The route was built switched off (#571) and turned on by #590.
        // Turning it off again means taking the page and every link to it
        // out of the guide too: this fails until that is done.
        for language in UiLanguage::ALL {
            let guide = Guide::load(language);
            assert_eq!(
                guide.page("chatgpt-plan").is_some(),
                crate::CHATGPT_PLAN_ROUTE_ON,
                "{language}"
            );
            let page = guide.page("chatgpt-plan").expect("the ChatGPT plan's page");
            for section in ["sign-in", "check", "on-its-own", "route", "switches"] {
                assert!(
                    page.sections.iter().any(|at| at.id == section),
                    "{language}: #{section}"
                );
            }
            let (page, sections) = SetupTarget::Key(Provider::ChatGptPlan).steps();
            assert!(
                guide
                    .setup(SetupTarget::Key(Provider::ChatGptPlan))
                    .is_some()
            );
            assert_eq!((page, sections), ("chatgpt-plan", &["sign-in"][..]));
            // The pages that list the plans and the text providers name it.
            for (listing, link) in [
                ("api-keys", "chatgpt-plan.md"),
                ("ai-providers", "chatgpt-plan.md#route"),
            ] {
                let listing = guide.page(listing).unwrap();
                assert!(
                    listing
                        .sections
                        .iter()
                        .any(|section| section.body.contains(link)),
                    "{language}: {} does not link {link}",
                    listing.id
                );
            }
        }
    }

    /// Issue #782: "US$" and its number stay on one line in Portuguese,
    /// and a search with a plain space still finds the amount.
    #[test]
    fn no_portuguese_page_can_break_inside_an_amount() {
        let (_, pt_br) = both();
        let mut amounts = 0;
        for section in pt_br.pages.iter().flat_map(|page| &page.sections) {
            assert!(!section.body.contains("US$ "), "{}", section.body);
            amounts += section.body.matches("US$\u{a0}").count();
        }
        assert!(amounts > 0, "no amount was looked at");
        assert_eq!(
            plain_text("custa **US$\u{a0}5**  ou mais"),
            "custa US$\u{a0}5 ou mais"
        );
        assert_eq!(fold("US$\u{a0}5"), fold("us$ 5"));
    }

    #[test]
    fn no_markdown_file_points_at_the_old_network_guides() {
        // The network setup guides moved from `docs/guides/` into the user
        // guide (issue #110).
        fn markdown(folder: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    markdown(&path, found);
                } else if path.extension().is_some_and(|ext| ext == "md") {
                    found.push(path);
                }
            }
        }
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(!root.join("docs/guides").exists(), "docs/guides/ is gone");
        let mut files = vec![root.join("README.md")];
        markdown(&root.join("docs"), &mut files);
        markdown(&root.join("crates"), &mut files);
        let old = ["docs/guides/", "guides/publishing-"];
        for file in files {
            let text = std::fs::read_to_string(&file).unwrap();
            for old in old {
                assert!(!text.contains(old), "{} names {old}", file.display());
            }
        }
    }

    #[test]
    fn every_tour_step_guide_section_exists() {
        let (en_us, _) = both();
        for tour in Tour::ALL {
            for step in tour.steps {
                let Some(guide) = step.guide else {
                    continue;
                };
                let page = en_us
                    .page(guide.page)
                    .unwrap_or_else(|| panic!("{}: no page {}", step.key, guide.page));
                assert!(
                    page.section(guide.section).is_some(),
                    "{}: no section {}#{}",
                    step.key,
                    guide.page,
                    guide.section
                );
            }
        }
    }

    #[test]
    fn every_key_and_network_app_has_its_setup_steps_in_both_languages() {
        let targets = SetupTarget::all();
        assert_eq!(
            targets.len(),
            Provider::with_keys().count() + 2 * Network::sign_in_networks().count()
        );
        for language in UiLanguage::ALL {
            let guide = Guide::load(language);
            for target in &targets {
                let steps = guide
                    .setup(*target)
                    .unwrap_or_else(|| panic!("{language}: no setup steps for {target:?}"));
                assert!(!steps.sections.is_empty(), "{target:?}");
                for section in &steps.sections {
                    assert!(
                        !section.body.is_empty(),
                        "{language} {target:?}: {}",
                        section.id
                    );
                }
            }
        }
    }

    #[test]
    fn setup_steps_link_only_to_the_web_and_settings() {
        // The setup screen opens web links in the browser and Settings
        // places in place; anything else would lead nowhere from there.
        for language in UiLanguage::ALL {
            let guide = Guide::load(language);
            for target in SetupTarget::all() {
                let steps = guide.setup(target).unwrap();
                let mut web = 0;
                for section in &steps.sections {
                    for url in links_in(&section.body) {
                        match GuideLink::parse(&url, &steps.page) {
                            Some(GuideLink::External(_)) => web += 1,
                            Some(GuideLink::Go(GuidePlace::Settings(_))) => {}
                            other => panic!("{language} {target:?}: {url} leads to {other:?}"),
                        }
                    }
                }
                assert!(web > 0, "{language} {target:?}: no link to the provider");
            }
        }
    }

    #[test]
    fn every_audit_opens_on_the_networks_tab_with_no_card() {
        for network in Network::sign_in_networks() {
            let audit = SetupTarget::Audit(network);
            assert_eq!(audit.tab(), SettingsTab::Networks);
            assert!(!audit.has_card());
            assert!(SetupTarget::App(network).has_card());
        }
        assert!(SetupTarget::Key(Provider::Claude).has_card());
    }

    #[test]
    fn the_youtube_audit_copies_every_scope_bardo_asks_for() {
        // The block is pasted into Google's form, which is read in English:
        // both languages carry the same one.
        let blocks: Vec<String> = UiLanguage::ALL
            .into_iter()
            .map(|language| {
                Guide::load(language)
                    .setup(SetupTarget::Audit(Network::YouTube))
                    .and_then(|steps| steps.copy_block())
                    .unwrap_or_else(|| panic!("{language}: no block to copy"))
            })
            .collect();
        assert!(blocks.windows(2).all(|pair| pair[0] == pair[1]));
        for scope in bardo_publish::youtube::SCOPES {
            assert!(blocks[0].contains(scope), "{scope} missing");
        }
        for method in [
            "videos.insert",
            "videos.update",
            "videos.list",
            "channels.list",
        ] {
            assert!(blocks[0].contains(method), "{method} missing");
        }
        assert!(!blocks[0].contains("```"));
    }

    #[test]
    fn a_code_block_is_read_without_its_fences_or_list_indent() {
        let steps = SetupSteps {
            page: "p".into(),
            sections: vec![
                GuideSection {
                    id: "a".into(),
                    title: "A".into(),
                    body: "No block here.".into(),
                },
                GuideSection {
                    id: "b".into(),
                    title: "B".into(),
                    body: "1. Paste this:\n\n   ```text\n   one\n     two\n\n   three\n   ```\n\n```\nlater\n```".into(),
                },
            ],
        };
        assert_eq!(steps.copy_block().as_deref(), Some("one\n  two\n\nthree"));
        let none = SetupSteps {
            page: "p".into(),
            sections: steps.sections[..1].to_vec(),
        };
        assert_eq!(none.copy_block(), None);
    }

    #[test]
    fn a_setup_with_a_missing_section_has_no_steps() {
        let guide = Guide::from_pages(
            UiLanguage::EnUs,
            vec![sample("get-api-keys", &["claude"], "")],
        );
        assert!(guide.setup(SetupTarget::Key(Provider::Claude)).is_some());
        assert_eq!(guide.setup(SetupTarget::Key(Provider::Gemini)), None);
        assert_eq!(guide.setup(SetupTarget::App(Network::YouTube)), None);
    }

    #[test]
    fn every_place_tour_has_the_page_of_its_place() {
        for language in UiLanguage::ALL {
            let guide = Guide::load(language);
            for tour in Tour::ALL {
                let Some(place) = tour.place else {
                    continue;
                };
                // A place's page shows its first tour (the editor's has two
                // parts); "Show me" starts it. The missed posts list is no
                // place: its page names its tour alone.
                let page = guide
                    .pages()
                    .iter()
                    .find(|page| match GuidePlace::of_tour(place) {
                        Some(place) => page.place == Some(place),
                        None => page.place.is_none() && page.tour == Some(tour.id),
                    })
                    .unwrap_or_else(|| panic!("{language}: no page explains {:?}", tour.id));
                assert_eq!(
                    page.tour,
                    Tour::of(place).map(|first| first.id),
                    "{}",
                    page.id
                );
                // Every step's "Learn more" stays on the screen's page.
                for step in tour.steps {
                    assert_eq!(step.guide.map(|guide| guide.page), Some(page.id.as_str()));
                }
            }
        }
    }

    #[test]
    fn the_shortcuts_page_lists_every_shortcut() {
        for language in UiLanguage::ALL {
            let guide = Guide::load(language);
            let page = guide.page("shortcuts").unwrap();
            for group in crate::SHORTCUTS {
                let Text::ShortcutGroup(code) = group.name else {
                    panic!("{:?} is not a shortcut group", group.name);
                };
                let section = page
                    .section(code)
                    .unwrap_or_else(|| panic!("{language}: no section {code}"));
                // Each table row's keys, as the first cell writes them.
                let rows: Vec<Vec<&str>> = section
                    .body
                    .lines()
                    .filter_map(|line| line.strip_prefix('|')?.split('|').next())
                    .map(|cell| {
                        cell.split([' ', ','])
                            .filter(|key| !key.is_empty() && !["or", "ou"].contains(key))
                            .collect()
                    })
                    .collect();
                for shortcut in group.shortcuts {
                    assert!(
                        rows.iter().any(|row| row.as_slice() == shortcut.keys),
                        "{language}: {code} has no row for {:?}",
                        shortcut.keys
                    );
                }
            }
        }
    }

    /// What `places` lack: a page that explains each one, and a tour of
    /// it.
    fn coverage_gaps(
        pages: &[GuidePage],
        places: &[GuidePlace],
        tour_of: impl Fn(TourPlace) -> Option<&'static Tour>,
    ) -> Vec<String> {
        let mut gaps = Vec::new();
        for place in places {
            if !pages.iter().any(|page| page.place == Some(*place)) {
                gaps.push(format!("{}: no page", place.code()));
            }
            if tour_of(place.tour_place()).is_none() {
                gaps.push(format!("{}: no tour", place.code()));
            }
        }
        gaps
    }

    #[test]
    fn every_place_has_a_page_and_a_tour_in_both_languages() {
        let places = GuidePlace::covered();
        // Every screen but the Guide and Settings (its tabs stand in), every
        // stage with the editor, every Settings tab.
        assert_eq!(
            places.len(),
            Destination::ALL.len() - 2 + Stage::ALL.len() + SettingsTab::ALL.len()
        );
        assert!(places.contains(&GuidePlace::Stage(Stage::Edit)));
        assert!(places.contains(&GuidePlace::Screen(Destination::Jobs)));
        for language in UiLanguage::ALL {
            let guide = Guide::load(language);
            let gaps = coverage_gaps(guide.pages(), &places, Tour::of);
            assert!(gaps.is_empty(), "{language}: {gaps:#?}");
        }
    }

    #[test]
    fn the_coverage_check_catches_a_place_without_a_page_or_a_tour() {
        let costs = GuidePlace::Screen(Destination::Costs);
        let jobs = GuidePlace::Screen(Destination::Jobs);
        let mut page = sample("costs", &["one"], "");
        page.place = Some(costs);
        let pages = [page];
        assert_eq!(
            coverage_gaps(&pages, &[costs, jobs], Tour::of),
            ["jobs: no page"]
        );
        assert_eq!(
            coverage_gaps(&pages, &[costs], |_| None),
            ["costs: no tour"]
        );
    }
}
