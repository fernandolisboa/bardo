//! Per-network metadata and the export package (PRD stories 76-78): what a
//! post says on each network (title, description or caption, tags) and the
//! ready-to-post folder the user takes to it by hand.
//!
//! Claude writes each network's metadata from the script and the account's
//! defaults; the user edits it. Each network takes text its own way, so the
//! rules of each one ([`MetadataRules`]) are domain rules: an export holds
//! only metadata that fits them. Limits count characters (Unicode scalar
//! values), as the networks' upload forms count them.

use std::sync::Arc;
use std::time::SystemTime;

use crate::{
    AdPostReview, Generation, Network, NetworkAccountId, ProfileId, ProjectFileError, RenderId,
    RepositoryError, Touches, VideoProjectId, Visibility,
};

/// Where a network takes a post's tags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TagPlacement {
    /// A tag field of their own, apart from the text.
    Field,
    /// Hashtags at the end of the caption, counted in its length.
    Hashtags,
}

/// How a network takes a post's text, from its published upload rules
/// (checked 2026-10-02).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MetadataRules {
    /// The title's limit; `None` when the network has no title and the
    /// caption is the post.
    pub title: Option<usize>,
    /// The description's or caption's limit, footer and hashtags included;
    /// `None` when the network takes no text with a video.
    pub text: Option<usize>,
    pub tags: TagPlacement,
    /// How many tags the network takes, when it says.
    pub max_tags: Option<usize>,
    /// How long the tag field may be in all, as the network counts it.
    pub max_tag_chars: Option<usize>,
    /// The network refuses `<` and `>` in the title and description.
    pub no_angle_brackets: bool,
}

impl Network {
    /// - YouTube: title up to 100 characters, description up to 5,000, a
    ///   tag field up to 500 characters in all (a tag with a space counts
    ///   its quotes, and commas between tags count); no `<` or `>`.
    /// - TikTok: no title; the caption, hashtags included, up to 2,200.
    /// - Instagram Reels: no title; the caption up to 2,200, with up to 5
    ///   hashtags (Instagram's cap since December 2025).
    /// - X: no title; the post's text up to 280 (accounts without a paid
    ///   plan), hashtags included.
    /// - Kick: a title and up to 10 tags (its channel tags); no text. Kick
    ///   documents no title limit, so 100 keeps it in line with YouTube's.
    pub fn metadata_rules(self) -> MetadataRules {
        let caption = |limit: usize, max_tags: Option<usize>| MetadataRules {
            title: None,
            text: Some(limit),
            tags: TagPlacement::Hashtags,
            max_tags,
            max_tag_chars: None,
            no_angle_brackets: false,
        };
        match self {
            Network::YouTube => MetadataRules {
                title: Some(100),
                text: Some(5_000),
                tags: TagPlacement::Field,
                max_tags: None,
                max_tag_chars: Some(500),
                no_angle_brackets: true,
            },
            Network::TikTok => caption(2_200, None),
            Network::InstagramReels => caption(2_200, Some(5)),
            Network::X => caption(280, None),
            Network::Kick => MetadataRules {
                title: Some(100),
                text: None,
                tags: TagPlacement::Field,
                max_tags: Some(10),
                max_tag_chars: None,
                no_angle_brackets: false,
            },
        }
    }

    /// How many characters of a post's title (its caption, where there is
    /// no title) a phone shows before the network cuts it; `None` where it
    /// shows it whole. No network publishes the number, and it moves with
    /// the screen: these are what is usually seen, to show where a cut
    /// falls, never a limit.
    pub fn shown_before_cut(self, short: bool) -> Option<usize> {
        match self {
            Network::YouTube if short => Some(40),
            Network::YouTube => Some(50),
            Network::TikTok => Some(80),
            Network::InstagramReels => Some(55),
            Network::X | Network::Kick => None,
        }
    }

    /// `text` as a phone first shows it on the network, on one line, and
    /// whether it was cut.
    pub fn as_first_shown(self, short: bool, text: &str) -> (String, bool) {
        let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let cut = self
            .shown_before_cut(short)
            .and_then(|shown| line.char_indices().nth(shown))
            .map(|(at, _)| format!("{}…", line[..at].trim_end()));
        match cut {
            Some(cut) => (cut, true),
            None => (line, false),
        }
    }

    /// How the network lets a post say it holds realistic synthetic
    /// content.
    ///
    /// - YouTube: "Altered or synthetic content" in the upload's details.
    /// - TikTok: the "AI-generated content" switch in the post's settings.
    /// - Instagram: the "AI info" label in the Reel's advanced settings.
    /// - X and Kick: no label of their own, so the post's text says it.
    pub fn disclosure(self) -> DisclosureLabel {
        match self {
            Network::YouTube | Network::TikTok | Network::InstagramReels => {
                DisclosureLabel::Setting
            }
            Network::X | Network::Kick => DisclosureLabel::InText,
        }
    }

    /// The network's name as it brands itself, the same in every language:
    /// the name of its folder in an export.
    pub fn brand(self) -> &'static str {
        match self {
            Network::YouTube => "YouTube",
            Network::TikTok => "TikTok",
            Network::InstagramReels => "Instagram Reels",
            Network::X => "X",
            Network::Kick => "Kick",
        }
    }
}

/// How a network takes a synthetic-content disclosure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisclosureLabel {
    /// A switch or label in the upload form.
    Setting,
    /// No switch: the post's own text says it.
    InText,
}

/// Raw metadata fields as the user typed them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VideoMetadataDraft {
    pub title: String,
    /// The description, or the caption on networks without a title.
    pub description: String,
    /// Without `#`.
    pub tags: Vec<String>,
}

/// What breaks a network's rules. The limit comes from the network's
/// [`MetadataRules`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MetadataProblem {
    TitleRequired,
    TitleTooLong,
    /// A network without a title needs a caption.
    TextRequired,
    /// The text with the account's footer and the hashtags is too long.
    TextTooLong,
    TooManyTags,
    /// The tag field is too long in all.
    TagsTooLong,
    /// `<` or `>` where the network refuses them.
    AngleBrackets,
}

impl MetadataProblem {
    pub const ALL: [MetadataProblem; 7] = [
        MetadataProblem::TitleRequired,
        MetadataProblem::TitleTooLong,
        MetadataProblem::TextRequired,
        MetadataProblem::TextTooLong,
        MetadataProblem::TooManyTags,
        MetadataProblem::TagsTooLong,
        MetadataProblem::AngleBrackets,
    ];
}

/// A post as the network takes it: what the user pastes into each field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Post {
    pub network: Network,
    /// `None` on networks without a title.
    pub title: Option<String>,
    /// The description or caption with the footer and, where the network
    /// puts them there, the hashtags; `None` on networks without text.
    pub text: Option<String>,
    /// The tag field's tags; empty on networks that take hashtags.
    pub tags: Vec<String>,
    pub visibility: Visibility,
}

impl Post {
    /// The tag field as YouTube counts it: tags joined by commas, a tag
    /// with a space in quotes.
    pub fn tag_field(&self) -> String {
        self.tags
            .iter()
            .map(|tag| {
                if tag.contains(char::is_whitespace) {
                    format!("\"{tag}\"")
                } else {
                    tag.clone()
                }
            })
            .collect::<Vec<_>>()
            .join(",")
    }

    /// A stable fingerprint of the post (FNV-1a over its fields), so an
    /// export can tell whether the metadata changed since.
    pub fn fingerprint(&self) -> String {
        let fields = [
            self.network.code(),
            self.title.as_deref().unwrap_or(""),
            self.text.as_deref().unwrap_or(""),
            &self.tag_field(),
            self.visibility.code(),
        ];
        let hash = fields
            .iter()
            .flat_map(|field| field.bytes().chain(std::iter::once(0)))
            .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
                (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
            });
        format!("{hash:016x}")
    }
}

fn chars(text: &str) -> usize {
    text.chars().count()
}

/// How long `network` counts a post's text. X weighs it: a character
/// outside the Latin, punctuation and general-symbol ranges (CJK, emoji)
/// counts 2, and a link counts 23 whatever its length. An emoji made of
/// several code points counts each one, which only errs on the safe side.
/// Every other network counts characters.
pub fn text_length(network: Network, text: &str) -> usize {
    if network != Network::X {
        return chars(text);
    }
    const LINK: usize = 23;
    let light =
        |c: char| matches!(u32::from(c), 0..=4351 | 8192..=8205 | 8208..=8223 | 8242..=8247);
    let mut length = 0;
    let mut rest = text;
    while !rest.is_empty() {
        let word_end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let word = &rest[..word_end];
        if word.starts_with("https://") || word.starts_with("http://") {
            length += LINK;
        } else {
            length += word
                .chars()
                .map(|c| if light(c) { 1 } else { 2 })
                .sum::<usize>();
        }
        rest = &rest[word_end..];
        let space_end = rest
            .find(|c: char| !c.is_whitespace())
            .unwrap_or(rest.len());
        length += rest[..space_end]
            .chars()
            .map(|c| if light(c) { 1 } else { 2 })
            .sum::<usize>();
        rest = &rest[space_end..];
    }
    length
}

/// Tags as a network keeps them: without leading `#`, trimmed, blank ones
/// dropped, repeats (ignoring case) kept once in their first place. A
/// hashtag cannot hold spaces, so on networks that take hashtags the words
/// run together.
pub fn normalize_tags(network: Network, tags: &[String]) -> Vec<String> {
    let hashtags = network.metadata_rules().tags == TagPlacement::Hashtags;
    let mut seen = std::collections::HashSet::new();
    tags.iter()
        .map(|tag| {
            let tag = tag.trim().trim_start_matches('#').trim();
            if hashtags {
                tag.split_whitespace().collect::<String>()
            } else {
                tag.split_whitespace().collect::<Vec<_>>().join(" ")
            }
        })
        .filter(|tag| !tag.is_empty() && seen.insert(tag.to_lowercase()))
        .collect()
}

/// How many titles of a video the user picks from (#861): as many as a
/// title test in YouTube Studio takes (checked 2026-12-27).
pub const TITLES_OFFERED: usize = 3;

/// The titles of `written` a post on `network` can go with, first to last:
/// each on one line, repeats (ignoring case) and those over the network's
/// rules left out, at most [`TITLES_OFFERED`]. When none keeps the rules,
/// the first one written stands, for the user to shorten; with nothing
/// written, or where the network takes no title, there is none.
pub fn titles_to_pick(network: Network, written: &[String]) -> Vec<String> {
    let rules = network.metadata_rules();
    let Some(limit) = rules.title else {
        return Vec::new();
    };
    let mut seen = std::collections::HashSet::new();
    let titles: Vec<String> = written
        .iter()
        .map(|title| title.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|title| !title.is_empty() && seen.insert(title.to_lowercase()))
        .collect();
    let mut fit: Vec<String> = titles
        .iter()
        .filter(|title| {
            chars(title) <= limit && !(rules.no_angle_brackets && title.contains(['<', '>']))
        })
        .take(TITLES_OFFERED)
        .cloned()
        .collect();
    if fit.is_empty() {
        fit.extend(titles.into_iter().next());
    }
    fit
}

/// One network's metadata for a video project: as Claude wrote it or as
/// the user edited it, and the generation it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoMetadata {
    pub project: VideoProjectId,
    pub owner: ProfileId,
    pub network: Network,
    title: String,
    description: String,
    tags: Vec<String>,
    /// The titles the user picks from (#861), in the order they were
    /// written; empty when one was written alone. The title in use may be
    /// one of them or the user's own.
    titles: Vec<String>,
    /// The call that wrote it; one call writes every network's.
    generation: Generation,
    edited: bool,
    pub updated_at: SystemTime,
}

impl VideoMetadata {
    /// What `generation` wrote for `network`, normalized.
    pub fn generated(
        network: Network,
        draft: VideoMetadataDraft,
        generation: Generation,
        now: SystemTime,
    ) -> Self {
        let (title, description, tags) = Self::normalized(network, draft);
        Self {
            project: generation.project,
            owner: generation.owner,
            network,
            title,
            description,
            tags,
            titles: Vec::new(),
            generation,
            edited: false,
            updated_at: now,
        }
    }

    /// Stored metadata as it was saved.
    #[allow(clippy::too_many_arguments)]
    pub fn restore(
        project: VideoProjectId,
        owner: ProfileId,
        network: Network,
        draft: VideoMetadataDraft,
        generation: Generation,
        edited: bool,
        updated_at: SystemTime,
    ) -> Self {
        Self {
            project,
            owner,
            network,
            title: draft.title,
            description: draft.description,
            tags: draft.tags,
            titles: Vec::new(),
            generation,
            edited,
            updated_at,
        }
    }

    /// This post with `titles` to pick from, as [`titles_to_pick`] gives
    /// them. A choice needs two: with fewer it offers none.
    pub fn offering(mut self, titles: Vec<String>) -> Self {
        self.titles = if titles.len() < 2 { Vec::new() } else { titles };
        self
    }

    fn normalized(network: Network, draft: VideoMetadataDraft) -> (String, String, Vec<String>) {
        let rules = network.metadata_rules();
        let title = match rules.title {
            Some(_) => draft.title.split_whitespace().collect::<Vec<_>>().join(" "),
            None => String::new(),
        };
        let description = match rules.text {
            Some(_) => draft.description.trim().to_owned(),
            None => String::new(),
        };
        (title, description, normalize_tags(network, &draft.tags))
    }

    /// Replaces the fields with the user's; `false` when nothing changed.
    pub fn edit(&mut self, draft: VideoMetadataDraft, now: SystemTime) -> bool {
        let (title, description, tags) = Self::normalized(self.network, draft);
        if (&title, &description, &tags) == (&self.title, &self.description, &self.tags) {
            return false;
        }
        self.title = title;
        self.description = description;
        self.tags = tags;
        self.edited = true;
        self.updated_at = now;
        true
    }

    /// This post as `touches` let it be read: the masked words masked
    /// (#713).
    pub fn masked(mut self, touches: &Touches) -> Self {
        if touches.masked.is_some() {
            self.title = touches.masked_text(&self.title);
            self.description = touches.masked_text(&self.description);
            // A tag with a mask in it finds nothing.
            self.tags.retain(|tag| touches.masked_text(tag) == *tag);
        }
        self
    }

    /// `draft`, typed over this post as `shown`, with this post's own words
    /// where the user left a field as it was shown: a mask is what a post
    /// is read through, never what it says.
    pub fn unmasked(&self, shown: &VideoMetadata, draft: VideoMetadataDraft) -> VideoMetadataDraft {
        let own = |typed: String, shown: &str, own: &str| {
            if typed.trim() == shown {
                own.to_owned()
            } else {
                typed
            }
        };
        VideoMetadataDraft {
            title: own(draft.title, &shown.title, &self.title),
            description: own(draft.description, &shown.description, &self.description),
            tags: if draft.tags == shown.tags {
                self.tags.clone()
            } else {
                draft.tags
            },
        }
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    /// The titles written for the user to pick from; writing one of them,
    /// or another, in the field changes none.
    pub fn titles(&self) -> &[String] {
        &self.titles
    }

    pub fn description(&self) -> &str {
        &self.description
    }

    pub fn tags(&self) -> &[String] {
        &self.tags
    }

    pub fn generation(&self) -> &Generation {
        &self.generation
    }

    /// Whether the user changed what Claude wrote.
    pub fn is_edited(&self) -> bool {
        self.edited
    }

    pub fn draft(&self) -> VideoMetadataDraft {
        VideoMetadataDraft {
            title: self.title.clone(),
            description: self.description.clone(),
            tags: self.tags.clone(),
        }
    }

    /// The post as the network takes it, with the account's description
    /// footer and visibility.
    pub fn post(&self, footer: &str, visibility: Visibility) -> Post {
        self.post_with(None, footer, visibility)
    }

    /// The post with `chapters` (YouTube's chapter lines) between the
    /// description and the footer.
    /// The post with `chapters` in, when they fit ([`fitting_chapters`]).
    pub fn post_with(&self, chapters: Option<&str>, footer: &str, visibility: Visibility) -> Post {
        let draft = self.draft();
        let chapters = fitting_chapters(self.network, &draft, chapters, footer);
        compose_with(self.network, &draft, chapters, footer, visibility)
    }

    /// What breaks the network's rules, with the account's footer in
    /// place. An export holds only metadata with none.
    pub fn problems(&self, footer: &str) -> Vec<MetadataProblem> {
        self.problems_with(None, footer)
    }

    /// What breaks the network's rules with `chapters`, when they fit
    /// ([`fitting_chapters`]), and the footer in place.
    pub fn problems_with(&self, chapters: Option<&str>, footer: &str) -> Vec<MetadataProblem> {
        let draft = self.draft();
        let chapters = fitting_chapters(self.network, &draft, chapters, footer);
        problems_with(self.network, &draft, chapters, footer)
    }
}

/// `chapters` when the description still keeps the network's rules with
/// them in; `None` when they would break one the description alone keeps
/// (too long, or a `<` or `>` in a title), so chapters never keep a post
/// from going.
pub fn fitting_chapters<'a>(
    network: Network,
    draft: &VideoMetadataDraft,
    chapters: Option<&'a str>,
    footer: &str,
) -> Option<&'a str> {
    let chapters = chapters?;
    let without = problems_with(network, draft, None, footer);
    problems_with(network, draft, Some(chapters), footer)
        .iter()
        .all(|problem| without.contains(problem))
        .then_some(chapters)
}

/// `draft` as `network` takes it: the text with the footer and, where the
/// network puts them there, the hashtags.
pub fn compose(
    network: Network,
    draft: &VideoMetadataDraft,
    footer: &str,
    visibility: Visibility,
) -> Post {
    compose_with(network, draft, None, footer, visibility)
}

/// [`compose`] with `chapters`, YouTube's chapter lines, as a block of
/// their own between the description and the footer.
pub fn compose_with(
    network: Network,
    draft: &VideoMetadataDraft,
    chapters: Option<&str>,
    footer: &str,
    visibility: Visibility,
) -> Post {
    let rules = network.metadata_rules();
    let tags = normalize_tags(network, &draft.tags);
    let text = rules.text.map(|_| {
        let mut blocks = vec![
            draft.description.trim().to_owned(),
            chapters.unwrap_or_default().trim().to_owned(),
            footer.trim().to_owned(),
        ];
        if rules.tags == TagPlacement::Hashtags && !tags.is_empty() {
            blocks.push(
                tags.iter()
                    .map(|tag| format!("#{tag}"))
                    .collect::<Vec<_>>()
                    .join(" "),
            );
        }
        blocks.retain(|block| !block.is_empty());
        blocks.join("\n\n")
    });
    Post {
        network,
        title: rules
            .title
            .map(|_| draft.title.split_whitespace().collect::<Vec<_>>().join(" ")),
        text,
        tags: match rules.tags {
            TagPlacement::Field => tags,
            TagPlacement::Hashtags => Vec::new(),
        },
        visibility,
    }
}

/// What in `draft` breaks `network`'s rules, with the account's `footer`
/// in place: what the user's counters and an export check.
pub fn problems(
    network: Network,
    draft: &VideoMetadataDraft,
    footer: &str,
) -> Vec<MetadataProblem> {
    problems_with(network, draft, None, footer)
}

/// [`problems`] with `chapters` in the text, as [`compose_with`] places
/// them.
pub fn problems_with(
    network: Network,
    draft: &VideoMetadataDraft,
    chapters: Option<&str>,
    footer: &str,
) -> Vec<MetadataProblem> {
    let rules = network.metadata_rules();
    let post = compose_with(network, draft, chapters, footer, Visibility::Public);
    let tags = normalize_tags(network, &draft.tags);
    let mut problems = Vec::new();
    if let (Some(limit), Some(title)) = (rules.title, &post.title) {
        if title.is_empty() {
            problems.push(MetadataProblem::TitleRequired);
        } else if chars(title) > limit {
            problems.push(MetadataProblem::TitleTooLong);
        }
    }
    if let (Some(limit), Some(text)) = (rules.text, &post.text) {
        if rules.title.is_none() && draft.description.trim().is_empty() {
            problems.push(MetadataProblem::TextRequired);
        } else if text_length(network, text) > limit {
            problems.push(MetadataProblem::TextTooLong);
        }
    }
    if rules.max_tags.is_some_and(|max| tags.len() > max) {
        problems.push(MetadataProblem::TooManyTags);
    }
    if rules
        .max_tag_chars
        .is_some_and(|max| chars(&post.tag_field()) > max)
    {
        problems.push(MetadataProblem::TagsTooLong);
    }
    let bracketed = |text: &Option<String>| text.as_deref().is_some_and(|t| t.contains(['<', '>']));
    if rules.no_angle_brackets && (bracketed(&post.title) || bracketed(&post.text)) {
        problems.push(MetadataProblem::AngleBrackets);
    }
    problems
}

/// One network's export: the folder written, the video file in it, and
/// what it was made from, so the screen can tell when it is out of date.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Export {
    pub project: VideoProjectId,
    pub owner: ProfileId,
    pub network: Network,
    pub account: NetworkAccountId,
    /// The project's package folder, under the export root.
    pub package: String,
    /// The video's file name in the network's folder.
    pub video_file: String,
    /// The render it copied.
    pub render: RenderId,
    /// The post it wrote ([`Post::fingerprint`]), marked when the
    /// disclosure reminder was written with it.
    pub post: String,
    pub exported_at: SystemTime,
}

/// The file the metadata of each network's export is written to.
pub const METADATA_FILE: &str = "metadata.txt";

/// Characters Windows refuses in a file name.
fn file_safe(text: &str, max_chars: usize) -> String {
    let cleaned: String = text
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                ' '
            } else {
                c
            }
        })
        .collect();
    let words: Vec<&str> = cleaned.split_whitespace().collect();
    let joined: String = words.join(" ").chars().take(max_chars).collect();
    // Windows drops trailing dots and spaces from names.
    joined.trim_end_matches(['.', ' ']).trim().to_owned()
}

/// Names Windows keeps for devices, whatever follows the first dot
/// (`CON.mp4` and `nul.final.mp4` are devices too).
fn reserved(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).trim_end();
    let upper = stem.to_uppercase();
    let numbered = |prefix: &str| {
        upper.strip_prefix(prefix).is_some_and(|n| {
            let mut digits = n.chars();
            matches!(
                (digits.next(), digits.next()),
                (Some('0'..='9' | '¹' | '²' | '³'), None)
            )
        })
    };
    matches!(
        upper.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || numbered("COM")
        || numbered("LPT")
}

/// The folder a project's export goes to: its title as a safe name, with
/// the start of its id so two projects of the same title stay apart.
pub fn package_folder(title: &str, project: VideoProjectId) -> String {
    let id = project.to_string();
    let short = &id[..8];
    match file_safe(title, 60) {
        name if name.is_empty() => format!("video ({short})"),
        name => format!("{name} ({short})"),
    }
}

/// The video's file name in an export: the post's title (YouTube fills
/// its title field from the file's name), else the project's.
pub fn video_file_name(title: &str) -> String {
    match file_safe(title, 80) {
        name if name.is_empty() || reserved(&name) => "video.mp4".to_owned(),
        name => format!("{name}.mp4"),
    }
}

/// Where exports are written: `<root>/<package>/<network brand>/<file>`.
/// Names are plain names, never paths. Shared with job worker threads.
pub trait ExportFiles: Send + Sync {
    /// Writes the whole file, replacing one of that name; a reader never
    /// sees it half written.
    fn write(
        &self,
        package: &str,
        network: Network,
        name: &str,
        bytes: &[u8],
    ) -> Result<(), ProjectFileError>;

    /// Copies what `source` reads in as `name`, replacing one of that
    /// name; a reader never sees the copy half written.
    fn copy_from(
        &self,
        package: &str,
        network: Network,
        name: &str,
        source: &mut dyn std::io::Read,
    ) -> Result<(), ProjectFileError>;

    /// Removes the file; a file already gone is not an error.
    fn remove(&self, package: &str, network: Network, name: &str) -> Result<(), ProjectFileError>;

    fn exists(&self, package: &str, network: Network, name: &str) -> bool;

    /// The network's folder in the package, for "Show in folder".
    fn folder(&self, package: &str, network: Network) -> std::path::PathBuf;

    /// Copies what `source` reads in as `name` in the folder of `shape` of
    /// the package's export for ads (#283), `<package>/Ads/<shape>`, as
    /// [`ExportFiles::copy_from`] does.
    fn copy_ad_from(
        &self,
        package: &str,
        shape: crate::FrameShape,
        name: &str,
        source: &mut dyn std::io::Read,
    ) -> Result<(), ProjectFileError>;

    /// Writes the whole file in the folder of `shape` of the export for
    /// ads, as [`ExportFiles::write`] does.
    fn write_ad(
        &self,
        package: &str,
        shape: crate::FrameShape,
        name: &str,
        bytes: &[u8],
    ) -> Result<(), ProjectFileError>;

    /// Removes a file of the folder of `shape`; one already gone is not
    /// an error.
    fn remove_ad(
        &self,
        package: &str,
        shape: crate::FrameShape,
        name: &str,
    ) -> Result<(), ProjectFileError>;

    /// The folder of `shape` of the export for ads, for "Show in folder".
    fn ad_folder(&self, package: &str, shape: crate::FrameShape) -> std::path::PathBuf;
}

impl<T: ExportFiles + ?Sized> ExportFiles for Arc<T> {
    fn write(
        &self,
        package: &str,
        network: Network,
        name: &str,
        bytes: &[u8],
    ) -> Result<(), ProjectFileError> {
        (**self).write(package, network, name, bytes)
    }

    fn copy_from(
        &self,
        package: &str,
        network: Network,
        name: &str,
        source: &mut dyn std::io::Read,
    ) -> Result<(), ProjectFileError> {
        (**self).copy_from(package, network, name, source)
    }

    fn remove(&self, package: &str, network: Network, name: &str) -> Result<(), ProjectFileError> {
        (**self).remove(package, network, name)
    }

    fn exists(&self, package: &str, network: Network, name: &str) -> bool {
        (**self).exists(package, network, name)
    }

    fn folder(&self, package: &str, network: Network) -> std::path::PathBuf {
        (**self).folder(package, network)
    }

    fn copy_ad_from(
        &self,
        package: &str,
        shape: crate::FrameShape,
        name: &str,
        source: &mut dyn std::io::Read,
    ) -> Result<(), ProjectFileError> {
        (**self).copy_ad_from(package, shape, name, source)
    }

    fn write_ad(
        &self,
        package: &str,
        shape: crate::FrameShape,
        name: &str,
        bytes: &[u8],
    ) -> Result<(), ProjectFileError> {
        (**self).write_ad(package, shape, name, bytes)
    }

    fn remove_ad(
        &self,
        package: &str,
        shape: crate::FrameShape,
        name: &str,
    ) -> Result<(), ProjectFileError> {
        (**self).remove_ad(package, shape, name)
    }

    fn ad_folder(&self, package: &str, shape: crate::FrameShape) -> std::path::PathBuf {
        (**self).ad_folder(package, shape)
    }
}

/// Persistence port for per-network metadata and exports. Shared with job
/// worker threads.
pub trait ExportRepository: Send + Sync {
    /// The project's metadata, in `Network::ALL` order.
    fn video_metadata(
        &self,
        project: VideoProjectId,
    ) -> Result<Vec<VideoMetadata>, RepositoryError>;

    /// Saves each network's metadata, replacing what the project had for
    /// it, and their generations when new, in one transaction.
    fn save_video_metadata(&self, metadata: &[VideoMetadata]) -> Result<(), RepositoryError>;

    /// Puts `title` in `metadata`'s title field, in place of the one it
    /// was written with (#861). `false`, and nothing changes, when the
    /// stored post is no longer that one: the user edited it, or another
    /// call wrote it again.
    fn favor_title(&self, metadata: &VideoMetadata, title: &str) -> Result<bool, RepositoryError>;

    /// The project's exports, in `Network::ALL` order.
    fn exports(&self, project: VideoProjectId) -> Result<Vec<Export>, RepositoryError>;

    /// Saves an export, replacing the project's earlier one for the same
    /// network.
    fn save_export(&self, export: &Export) -> Result<(), RepositoryError>;

    /// What a network's last export of an ad was reviewed with (#282).
    fn export_ad_review(
        &self,
        project: VideoProjectId,
        network: Network,
    ) -> Result<Option<AdPostReview>, RepositoryError>;

    /// Keeps what a network's export of an ad was reviewed with, in place
    /// of the earlier export's.
    fn save_export_ad_review(
        &self,
        project: VideoProjectId,
        network: Network,
        review: &AdPostReview,
    ) -> Result<(), RepositoryError>;
}

impl<T: ExportRepository + ?Sized> ExportRepository for Arc<T> {
    fn video_metadata(
        &self,
        project: VideoProjectId,
    ) -> Result<Vec<VideoMetadata>, RepositoryError> {
        (**self).video_metadata(project)
    }

    fn save_video_metadata(&self, metadata: &[VideoMetadata]) -> Result<(), RepositoryError> {
        (**self).save_video_metadata(metadata)
    }

    fn favor_title(&self, metadata: &VideoMetadata, title: &str) -> Result<bool, RepositoryError> {
        (**self).favor_title(metadata, title)
    }

    fn exports(&self, project: VideoProjectId) -> Result<Vec<Export>, RepositoryError> {
        (**self).exports(project)
    }

    fn save_export(&self, export: &Export) -> Result<(), RepositoryError> {
        (**self).save_export(export)
    }

    fn export_ad_review(
        &self,
        project: VideoProjectId,
        network: Network,
    ) -> Result<Option<AdPostReview>, RepositoryError> {
        (**self).export_ad_review(project, network)
    }

    fn save_export_ad_review(
        &self,
        project: VideoProjectId,
        network: Network,
        review: &AdPostReview,
    ) -> Result<(), RepositoryError> {
        (**self).save_export_ad_review(project, network, review)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timeline::tests::generation;

    fn draft(title: &str, description: &str, tags: &[&str]) -> VideoMetadataDraft {
        VideoMetadataDraft {
            title: title.into(),
            description: description.into(),
            tags: tags.iter().map(|tag| (*tag).to_owned()).collect(),
        }
    }

    fn metadata(network: Network, draft: VideoMetadataDraft) -> VideoMetadata {
        VideoMetadata::generated(network, draft, generation(), SystemTime::UNIX_EPOCH)
    }

    fn titles(written: &[&str]) -> Vec<String> {
        written.iter().map(|title| (*title).to_owned()).collect()
    }

    #[test]
    fn a_title_is_cut_where_a_phone_cuts_it() {
        let long = "The probe nobody found, and the engineer who kept looking for it";
        let (cut, was_cut) = Network::YouTube.as_first_shown(false, long);
        assert!(was_cut);
        assert_eq!(cut, "The probe nobody found, and the engineer who kept…");
        let (short, _) = Network::YouTube.as_first_shown(true, long);
        assert!(short.chars().count() < cut.chars().count());
        // Whole where it fits, and where the network cuts nothing.
        assert_eq!(
            Network::YouTube.as_first_shown(false, "Short"),
            ("Short".to_owned(), false)
        );
        assert_eq!(
            Network::X.as_first_shown(false, long),
            (long.to_owned(), false)
        );
        // A caption's lines read as one, and letters are never split.
        let (caption, _) = Network::InstagramReels.as_first_shown(true, &"ção\n".repeat(40));
        assert!(caption.starts_with("ção ção ") && caption.ends_with('…'));
    }

    #[test]
    fn the_titles_to_pick_are_the_ones_a_post_can_go_with() {
        let long = "x".repeat(101);
        assert_eq!(
            titles_to_pick(
                Network::YouTube,
                &titles(&[
                    &long,
                    " The probe\nnobody found ",
                    "",
                    "THE PROBE nobody found",
                    "Voyager <3",
                    "Where did it go?",
                    "It left in 1977",
                    "A fourth one",
                ]),
            ),
            [
                "The probe nobody found",
                "Where did it go?",
                "It left in 1977"
            ]
        );
        // The one over the limit is all there is: the user shortens it.
        assert_eq!(
            titles_to_pick(Network::YouTube, &titles(&[&long, "a < b"])),
            [long]
        );
        assert!(titles_to_pick(Network::YouTube, &titles(&["", " "])).is_empty());
        assert!(titles_to_pick(Network::TikTok, &titles(&["One", "Two"])).is_empty());
    }

    #[test]
    fn typing_or_picking_a_title_keeps_the_ones_to_pick_from() {
        let three = titles(&["One", "Two", "Three"]);
        let mut post =
            metadata(Network::YouTube, draft("One", "Text.", &[])).offering(three.clone());
        for title in ["Two", "My own"] {
            assert!(post.edit(draft(title, "Text.", &[]), SystemTime::UNIX_EPOCH));
            assert_eq!(post.title(), title);
            assert_eq!(post.titles(), three);
        }
        let alone = metadata(Network::YouTube, draft("One", "", &[])).offering(titles(&["One"]));
        assert!(alone.titles().is_empty(), "one title is no choice");
    }

    #[test]
    fn each_network_has_its_published_limits() {
        let youtube = Network::YouTube.metadata_rules();
        assert_eq!(youtube.title, Some(100));
        assert_eq!(youtube.text, Some(5_000));
        assert_eq!(youtube.max_tag_chars, Some(500));
        assert_eq!(youtube.tags, TagPlacement::Field);
        let reels = Network::InstagramReels.metadata_rules();
        assert_eq!((reels.title, reels.text), (None, Some(2_200)));
        assert_eq!(reels.max_tags, Some(5));
        assert_eq!(Network::TikTok.metadata_rules().text, Some(2_200));
        assert_eq!(Network::X.metadata_rules().text, Some(280));
        let kick = Network::Kick.metadata_rules();
        assert_eq!(
            (kick.title, kick.text, kick.max_tags),
            (Some(100), None, Some(10))
        );
    }

    #[test]
    fn titles_count_characters_not_bytes() {
        let accented = "é".repeat(100);
        assert!(problems(Network::YouTube, &draft(&accented, "", &[]), "").is_empty());
        let over = "é".repeat(101);
        assert_eq!(
            problems(Network::YouTube, &draft(&over, "", &[]), ""),
            [MetadataProblem::TitleTooLong]
        );
        assert_eq!(
            problems(Network::Kick, &draft("  ", "", &[]), ""),
            [MetadataProblem::TitleRequired]
        );
    }

    #[test]
    fn a_caption_counts_the_footer_and_the_hashtags() {
        // 270 characters of text, then "\n\n#a #b" makes 277: fits X's 280.
        let text = "a".repeat(270);
        assert!(problems(Network::X, &draft("", &text, &["a", "b"]), "").is_empty());
        // A footer pushes it over.
        assert_eq!(
            problems(Network::X, &draft("", &text, &["a", "b"]), "link"),
            [MetadataProblem::TextTooLong]
        );
        assert_eq!(
            problems(Network::X, &draft("", " ", &["a"]), ""),
            [MetadataProblem::TextRequired]
        );
    }

    #[test]
    fn x_weighs_wide_characters_and_links() {
        assert_eq!(text_length(Network::X, "café, ação"), 10);
        assert_eq!(text_length(Network::X, "月の話"), 6);
        assert_eq!(text_length(Network::X, "go 🚀"), 5);
        assert_eq!(
            text_length(
                Network::X,
                "see https://example.com/a/very/long/path/to/a/page now"
            ),
            4 + 23 + 4
        );
        // Other networks count characters.
        assert_eq!(text_length(Network::TikTok, "月の話 🚀"), 5);
        // 140 wide characters fill X's 280.
        let wide = "月".repeat(140);
        assert!(problems(Network::X, &draft("", &wide, &[]), "").is_empty());
        let over = "月".repeat(141);
        assert_eq!(
            problems(Network::X, &draft("", &over, &[]), ""),
            [MetadataProblem::TextTooLong]
        );
    }

    #[test]
    fn hashtag_networks_cap_the_tag_count_where_they_say() {
        let six = ["a", "b", "c", "d", "e", "f"];
        assert_eq!(
            problems(Network::InstagramReels, &draft("", "Hi", &six), ""),
            [MetadataProblem::TooManyTags]
        );
        assert!(problems(Network::InstagramReels, &draft("", "Hi", &six[..5]), "").is_empty());
        assert!(problems(Network::TikTok, &draft("", "Hi", &six), "").is_empty());
        let eleven: Vec<String> = (0..11).map(|n| format!("tag{n}")).collect();
        let kick = VideoMetadataDraft {
            title: "Title".into(),
            tags: eleven,
            ..VideoMetadataDraft::default()
        };
        assert_eq!(
            problems(Network::Kick, &kick, ""),
            [MetadataProblem::TooManyTags]
        );
    }

    #[test]
    fn youtube_counts_its_tag_field_with_quotes_and_commas() {
        let post = compose(
            Network::YouTube,
            &draft("T", "", &["space history", "nasa"]),
            "",
            Visibility::Public,
        );
        assert_eq!(post.tag_field(), "\"space history\",nasa");
        // 50 tags of 9 characters with 49 commas: 499 characters.
        let fits: Vec<String> = (0..50).map(|n| format!("tag{n:06}")).collect();
        let fits = VideoMetadataDraft {
            title: "T".into(),
            tags: fits,
            ..VideoMetadataDraft::default()
        };
        assert!(problems(Network::YouTube, &fits, "").is_empty());
        let mut over = fits.clone();
        over.tags.push("x".into());
        assert_eq!(
            problems(Network::YouTube, &over, ""),
            [MetadataProblem::TagsTooLong]
        );
    }

    #[test]
    fn youtube_refuses_angle_brackets() {
        assert_eq!(
            problems(Network::YouTube, &draft("A <b> title", "", &[]), ""),
            [MetadataProblem::AngleBrackets]
        );
        assert!(problems(Network::TikTok, &draft("", "a <3 b", &[]), "").is_empty());
    }

    #[test]
    fn composing_puts_each_field_where_the_network_takes_it() {
        let input = draft(" The  Moon ", "What we found.", &["#space", "moon landing"]);
        let youtube = compose(Network::YouTube, &input, "More: link", Visibility::Unlisted);
        assert_eq!(youtube.title.as_deref(), Some("The Moon"));
        assert_eq!(
            youtube.text.as_deref(),
            Some("What we found.\n\nMore: link")
        );
        assert_eq!(youtube.tags, ["space", "moon landing"]);
        assert_eq!(youtube.visibility, Visibility::Unlisted);

        let tiktok = compose(Network::TikTok, &input, "", Visibility::Public);
        assert_eq!(tiktok.title, None);
        assert_eq!(
            tiktok.text.as_deref(),
            Some("What we found.\n\n#space #moonlanding")
        );
        assert!(tiktok.tags.is_empty());

        let kick = compose(Network::Kick, &input, "More: link", Visibility::Public);
        assert_eq!(kick.title.as_deref(), Some("The Moon"));
        assert_eq!(kick.text, None);
        assert_eq!(kick.tags, ["space", "moon landing"]);
    }

    #[test]
    fn chapters_go_between_the_description_and_the_footer_and_count() {
        let input = draft("The Moon", "What we found.", &[]);
        let chapters = "0:00 Start\n1:15 The dig";
        let post = compose_with(
            Network::YouTube,
            &input,
            Some(chapters),
            "More: link",
            Visibility::Public,
        );
        assert_eq!(
            post.text.as_deref(),
            Some("What we found.\n\n0:00 Start\n1:15 The dig\n\nMore: link")
        );
        assert_ne!(
            post.fingerprint(),
            compose(Network::YouTube, &input, "More: link", Visibility::Public).fingerprint()
        );
        let long = draft("T", &"a".repeat(4_990), &[]);
        assert!(problems(Network::YouTube, &long, "").is_empty());
        assert_eq!(
            problems_with(Network::YouTube, &long, Some(chapters), ""),
            [MetadataProblem::TextTooLong]
        );
    }

    #[test]
    fn chapters_that_would_break_the_description_do_not_fit() {
        let chapters = "0:00 Start\n1:15 The dig";
        let fitting = |description: &str, chapters: &str| {
            fitting_chapters(
                Network::YouTube,
                &draft("T", description, &[]),
                Some(chapters),
                "",
            )
            .is_some()
        };
        assert!(fitting("What we found.", chapters));
        assert!(!fitting(&"a".repeat(4_990), chapters));
        assert!(!fitting("What we found.", "0:00 Start\n1:15 The <dig>"));
        // A description already over the limit is not the chapters' doing.
        assert!(fitting(&"a".repeat(5_100), chapters));
        assert!(fitting("A <b> c", "0:00 Start\n1:15 The <dig>"));
    }

    #[test]
    fn tags_lose_hashes_blanks_and_repeats() {
        let tags: Vec<String> = ["#Moon", " moon ", "", "##NASA", "nasa"]
            .map(String::from)
            .to_vec();
        assert_eq!(normalize_tags(Network::YouTube, &tags), ["Moon", "NASA"]);
    }

    #[test]
    fn edits_normalize_and_mark_the_metadata_edited() {
        let mut meta = metadata(Network::TikTok, draft("ignored", " Caption ", &["a"]));
        assert_eq!(meta.title(), "");
        assert_eq!(meta.description(), "Caption");
        assert!(!meta.is_edited());
        let later = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1);
        assert!(!meta.edit(draft("", "Caption ", &["#a"]), later));
        assert!(!meta.is_edited());
        assert!(meta.edit(draft("", "New caption", &["a", "b"]), later));
        assert!(meta.is_edited());
        assert_eq!(meta.tags(), ["a", "b"]);
        assert_eq!(meta.updated_at, later);
    }

    #[test]
    fn the_fingerprint_follows_every_field() {
        let input = draft("T", "D", &["a"]);
        let post = |input: &VideoMetadataDraft, visibility| {
            compose(Network::YouTube, input, "", visibility).fingerprint()
        };
        let base = post(&input, Visibility::Public);
        assert_eq!(base, post(&input, Visibility::Public));
        assert_ne!(base, post(&input, Visibility::Private));
        assert_ne!(base, post(&draft("T", "D", &["b"]), Visibility::Public));
        assert_ne!(base, post(&draft("T2", "D", &["a"]), Visibility::Public));
    }

    #[test]
    fn package_and_file_names_are_safe_on_windows() {
        let project = VideoProjectId::from(uuid::Uuid::nil());
        assert_eq!(
            package_folder("Who: built <it>? ", project),
            "Who built it (00000000)"
        );
        assert_eq!(package_folder("...", project), "video (00000000)");
        assert_eq!(video_file_name("The Moon / Part 1."), "The Moon Part 1.mp4");
        assert_eq!(video_file_name("con"), "video.mp4");
        assert_eq!(video_file_name("COM1"), "video.mp4");
        assert_eq!(video_file_name("NUL.final"), "video.mp4");
        assert_eq!(video_file_name("aux .cut"), "video.mp4");
        assert_eq!(video_file_name("CONIN$"), "video.mp4");
        assert_eq!(video_file_name("lpt²"), "video.mp4");
        assert_eq!(video_file_name("COM10"), "COM10.mp4");
        assert_eq!(video_file_name("Console"), "Console.mp4");
        assert_eq!(video_file_name("Comet"), "Comet.mp4");
        assert_eq!(video_file_name(""), "video.mp4");
        assert_eq!(video_file_name(&"a".repeat(200)).chars().count(), 84);
    }

    #[test]
    fn three_networks_have_a_disclosure_setting() {
        let settings: Vec<Network> = Network::ALL
            .into_iter()
            .filter(|network| network.disclosure() == DisclosureLabel::Setting)
            .collect();
        assert_eq!(
            settings,
            [Network::YouTube, Network::TikTok, Network::InstagramReels]
        );
    }
}
