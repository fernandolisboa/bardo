//! Attribution (#442, docs/spec/dossier.md *Originality and disclosure*,
//! ADR-0056 point 7): every post of a video carries the credits for what
//! its render shows that is not the user's own, in its text or on an
//! **attribution card** its render ends on.
//!
//! - The [`Attribution`] of a render is read from the files it shows, in
//!   the order they first appear: a found asset's licence record, each
//!   record a derived clip came from (*adapted from*), a declared import's
//!   credit line. Then the notices: each licence condition that speaks to
//!   the viewer, each declared import's notice, the dramatized notice and
//!   the ShareAlike note.
//! - Its **block** is the whole text, in the video's language, cleaned of
//!   markup, mentions and tags; its **card lines** are the short form the
//!   card shows.
//! - Kick (no text) and TikTok (whose caption the user finishes in its own
//!   app) always get a card when the block is not empty; YouTube,
//!   Instagram and X get one when the block does not fit their text.
//! - A highlight's video credits its source as well (#709,
//!   docs/spec/highlights.md *Credit*), in the places the user left on. Its
//!   credit on screen is a place of its own: with it on, no text and no
//!   card has to carry the source's credit ([`PostCredits`]).
//! - The card is paged at a fixed text size, each page long enough to
//!   read, and its length counts in the network's duration limit.

use std::collections::HashSet;
use std::time::Duration;

use crate::{
    AspectRatio, AssetSource, BankCode, BankResult, ContentLanguage, LicenceCode, LicenceCondition,
    LicenceReading, LicenceRecord, LicenceRecordId, MediaAsset, MediaAssetId, MediaRights,
    MetadataProblem, Network, ScenePlan, Survey, ThreeDCredit, VideoCredit, VideoMetadataDraft,
    clean_credit, problems_with, text_length,
};

/// The fixed words of an attribution, in one of the video's languages.
struct Words {
    heading: &'static str,
    untitled: &'static str,
    /// `{title}` and `{author}`.
    credit: &'static str,
    changed: &'static str,
    adapted_from: &'static str,
    public_domain: &'static str,
    us_gov: &'static str,
    pexels: &'static str,
    pixabay: &'static str,
    no_endorsement: &'static str,
    share_alike: &'static str,
    dramatized: &'static str,
    pointer: &'static str,
    /// Before the author, over the picture of a highlight.
    video_by: &'static str,
    /// Over the source, on the card a highlight ends on.
    full_video: &'static str,
}

fn words(language: ContentLanguage) -> Words {
    match language {
        ContentLanguage::English => Words {
            heading: "Credits",
            untitled: "Untitled",
            credit: "\u{201c}{title}\u{201d} by {author}",
            changed: "changed",
            adapted_from: "Adapted from",
            public_domain: "Public domain",
            us_gov: "Public domain (US government work)",
            pexels: "Pexels License",
            pixabay: "Pixabay Content License",
            no_endorsement: "The people, brands or agencies shown do not endorse this video.",
            share_alike: "Material under a ShareAlike license was changed and is shared under that same license.",
            dramatized: "This video is dramatized: it tells real facts together with fiction.",
            pointer: "Credits at the end of the video.",
            video_by: "Video",
            full_video: "Full video",
        },
        ContentLanguage::Portuguese => Words {
            heading: "Créditos",
            untitled: "Sem título",
            credit: "\u{201c}{title}\u{201d}, de {author}",
            changed: "com alterações",
            adapted_from: "Adaptado de",
            public_domain: "Domínio público",
            us_gov: "Domínio público (obra do governo dos EUA)",
            pexels: "Licença Pexels",
            pixabay: "Licença de Conteúdo do Pixabay",
            no_endorsement: "As pessoas, marcas ou agências mostradas não endossam este vídeo.",
            share_alike: "O material sob licença ShareAlike foi alterado e é compartilhado sob a mesma licença.",
            dramatized: "Este vídeo é dramatizado: mistura fatos reais com ficção.",
            pointer: "Créditos no final do vídeo.",
            video_by: "Vídeo",
            full_video: "Vídeo completo",
        },
        ContentLanguage::Spanish => Words {
            heading: "Créditos",
            untitled: "Sin título",
            credit: "\u{ab}{title}\u{bb}, de {author}",
            changed: "con cambios",
            adapted_from: "Adaptado de",
            public_domain: "Dominio público",
            us_gov: "Dominio público (obra del gobierno de EE. UU.)",
            pexels: "Licencia de Pexels",
            pixabay: "Licencia de contenido de Pixabay",
            no_endorsement: "Las personas, marcas o agencias que aparecen no respaldan este video.",
            share_alike: "El material con licencia ShareAlike se modificó y se comparte con la misma licencia.",
            dramatized: "Este video está dramatizado: mezcla hechos reales con ficción.",
            pointer: "Créditos al final del video.",
            video_by: "Video",
            full_video: "Video completo",
        },
        ContentLanguage::German => Words {
            heading: "Quellen",
            untitled: "Ohne Titel",
            credit: "\u{201e}{title}\u{201c} von {author}",
            changed: "bearbeitet",
            adapted_from: "Adaptiert nach",
            public_domain: "Gemeinfrei",
            us_gov: "Gemeinfrei (Werk der US-Regierung)",
            pexels: "Pexels-Lizenz",
            pixabay: "Pixabay-Inhaltslizenz",
            no_endorsement: "Die gezeigten Personen, Marken oder Behörden unterstützen dieses Video nicht.",
            share_alike: "Material unter einer ShareAlike-Lizenz wurde bearbeitet und wird unter derselben Lizenz geteilt.",
            dramatized: "Dieses Video ist dramatisiert: Es verbindet echte Fakten mit Fiktion.",
            pointer: "Quellen am Ende des Videos.",
            video_by: "Video",
            full_video: "Ganzes Video",
        },
        ContentLanguage::French => Words {
            heading: "Crédits",
            untitled: "Sans titre",
            credit: "\u{ab}\u{a0}{title}\u{a0}\u{bb} de {author}",
            changed: "modifié",
            adapted_from: "Adapté de",
            public_domain: "Domaine public",
            us_gov: "Domaine public (œuvre du gouvernement des États-Unis)",
            pexels: "Licence Pexels",
            pixabay: "Licence de contenu Pixabay",
            no_endorsement: "Les personnes, marques ou agences montrées ne cautionnent pas cette vidéo.",
            share_alike: "Le contenu sous licence ShareAlike a été modifié et est partagé sous la même licence.",
            dramatized: "Cette vidéo est romancée\u{a0}: elle mêle faits réels et fiction.",
            pointer: "Crédits à la fin de la vidéo.",
            video_by: "Vidéo",
            full_video: "Vidéo complète",
        },
    }
}

/// How a credit came to be in an attribution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Credit {
    /// A found asset the render shows, under its licence record.
    Found(LicenceRecord),
    /// A found asset a derived clip the render shows was made from.
    Adapted(LicenceRecord),
    /// A declared import other than the user's own: its credit line.
    Declared { asset: MediaAssetId, line: String },
    /// The source a highlight was taken from (#709).
    Source(VideoCredit),
    /// A survey whose measurements a relief map shows (#735).
    Survey(Survey),
    /// A 3D model other than the user's own (#735): its credit line.
    Model(String),
}

/// Whose work the clip of a 3D scene shows (#735), by the clip's file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreeDShown {
    pub file: String,
    pub surveys: Vec<Survey>,
    /// The credit line and the notice of a 3D model that is not the user's
    /// own.
    pub model: Option<(String, String)>,
}

impl ThreeDShown {
    /// Those of every 3D scene of `plan` that has a clip.
    pub fn of_plan(plan: &ScenePlan) -> Vec<ThreeDShown> {
        plan.scenes()
            .iter()
            .filter_map(|scene| {
                let stored = scene.three_d()?;
                let file = stored.clip()?.file.clone();
                let Some(scene) = stored.scene() else {
                    // Made by a newer Bardo: whose ground it may show is not
                    // known here, so every survey is credited.
                    return Some(ThreeDShown {
                        file,
                        surveys: Survey::ALL.to_vec(),
                        model: None,
                    });
                };
                Some(match scene.credits_of(&file)? {
                    ThreeDCredit::Surveys(surveys) => ThreeDShown {
                        file,
                        surveys,
                        model: None,
                    },
                    ThreeDCredit::Model(declared) => ThreeDShown {
                        file,
                        surveys: Vec::new(),
                        model: (!declared.basis().is_my_own())
                            .then(|| (declared.credit_line.clone(), declared.notice.clone())),
                    },
                })
            })
            .collect()
    }
}

impl Credit {
    /// The licence record it credits, if any.
    pub fn record(&self) -> Option<&LicenceRecord> {
        match self {
            Credit::Found(record) | Credit::Adapted(record) => Some(record),
            Credit::Declared { .. } | Credit::Source(_) | Credit::Survey(_) | Credit::Model(_) => {
                None
            }
        }
    }
}

/// A notice an attribution carries after its credits.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Notice {
    /// A licence's condition that no endorsement is implied (NASA,
    /// Pexels, Pixabay).
    NoEndorsement,
    /// A ShareAlike licence: the changed material is shared alike.
    ShareAlike,
    /// A declared import's notice, as the user typed it.
    Declared(String),
    /// The video tells real facts together with fiction.
    Dramatized,
}

/// What a render's posts credit: its credits in the order the render first
/// shows them, then its notices.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RenderAttribution {
    pub credits: Vec<Credit>,
    pub notices: Vec<Notice>,
}

/// What [`RenderAttribution::of`] has gathered so far.
#[derive(Default)]
struct Gathered {
    credits: Vec<Credit>,
    notices: Vec<Notice>,
    seen: HashSet<String>,
}

impl Gathered {
    fn notice(&mut self, notice: Notice) {
        if !self.notices.contains(&notice) {
            self.notices.push(notice);
        }
    }

    fn three_d(&mut self, shown: &ThreeDShown) {
        for survey in &shown.surveys {
            if self.seen.insert(format!("survey:{}", survey.code())) {
                self.credits.push(Credit::Survey(*survey));
            }
        }
        if let Some((line, notice)) = &shown.model {
            if self.seen.insert(format!("model:{line}")) {
                self.credits.push(Credit::Model(line.clone()));
            }
            let text = clean_post_text(notice);
            if !text.is_empty() {
                self.notice(Notice::Declared(text));
            }
        }
    }

    fn record(&mut self, record: &LicenceRecord, adapted: bool) {
        if !self.seen.insert(format!("{}:{adapted}", record.id)) {
            return;
        }
        for condition in &record.conditions {
            match condition {
                LicenceCondition::NoEndorsement => self.notice(Notice::NoEndorsement),
                LicenceCondition::ShareAlike => self.notice(Notice::ShareAlike),
                _ => {}
            }
        }
        if record.licence.terms().share_alike {
            self.notice(Notice::ShareAlike);
        }
        self.credits.push(if adapted {
            Credit::Adapted(record.clone())
        } else {
            Credit::Found(record.clone())
        });
    }
}

/// The file names a render shows, each once, in the order they first
/// appear.
pub fn first_appearances<'a>(files: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut seen = HashSet::new();
    files
        .into_iter()
        .filter(|file| seen.insert(*file))
        .map(str::to_owned)
        .collect()
}

impl RenderAttribution {
    /// The attribution of a render that shows `files` (each once, in the
    /// order they first appear), with the project's `assets` and `rights`.
    /// `dramatized` when the video's dossier uses facts and fiction
    /// together.
    pub fn of(
        files: &[String],
        assets: &[MediaAsset],
        rights: &MediaRights,
        dramatized: bool,
    ) -> RenderAttribution {
        Self::of_video(files, assets, rights, &[], dramatized)
    }

    /// The same, of a video with 3D scenes.
    pub fn of_video(
        files: &[String],
        assets: &[MediaAsset],
        rights: &MediaRights,
        three_d: &[ThreeDShown],
        dramatized: bool,
    ) -> RenderAttribution {
        let mut gathered = Gathered::default();
        for file in files {
            for shown in three_d.iter().filter(|shown| &shown.file == file) {
                gathered.three_d(shown);
            }
            if let Some(asset) = assets.iter().find(|asset| &asset.file == file) {
                if asset.source == AssetSource::Found
                    && let Some(record) = rights.licences.iter().find(|r| r.asset == asset.id)
                {
                    gathered.record(record, false);
                }
                if let Some(declaration) = rights
                    .declarations
                    .iter()
                    .find(|declaration| declaration.asset == asset.id)
                    .filter(|declaration| !declaration.basis.is_my_own())
                {
                    if gathered.seen.insert(format!("declared:{}", asset.id)) {
                        gathered.credits.push(Credit::Declared {
                            asset: asset.id,
                            line: declaration.credit_line.clone(),
                        });
                    }
                    let text = clean_post_text(&declaration.notice);
                    if !text.is_empty() {
                        gathered.notice(Notice::Declared(text));
                    }
                }
            }
            let mut sources: Vec<LicenceRecordId> = Vec::new();
            for link in rights.derived.iter().filter(|link| &link.file == file) {
                if !sources.contains(&link.record) {
                    sources.push(link.record);
                }
            }
            for source in sources {
                if let Some(record) = rights.licences.iter().find(|r| r.id == source) {
                    gathered.record(record, true);
                }
            }
        }
        if dramatized {
            gathered.notice(Notice::Dramatized);
        }
        let Gathered {
            credits,
            mut notices,
            ..
        } = gathered;
        // The notices in a fixed order, the declared ones as they came.
        notices.sort_by_key(|notice| match notice {
            Notice::NoEndorsement => 0,
            Notice::Declared(_) => 1,
            Notice::Dramatized => 2,
            Notice::ShareAlike => 3,
        });
        RenderAttribution { credits, notices }
    }

    /// This attribution with a highlight's source credited first: the whole
    /// video is taken from it. Nothing is added when the credit says
    /// nothing.
    #[must_use]
    pub fn with_source(mut self, credit: &VideoCredit) -> RenderAttribution {
        if !credit.is_empty() {
            self.credits.insert(0, Credit::Source(credit.clone()));
        }
        self
    }

    /// Nothing to credit and nothing to say.
    pub fn is_empty(&self) -> bool {
        self.credits.is_empty() && self.notices.is_empty()
    }

    /// The whole block, in `language`, for a post's text and the export
    /// metadata file: a heading, a line per credit, then the notices.
    /// Empty when there is nothing to credit or say.
    pub fn block(&self, language: ContentLanguage) -> String {
        if self.is_empty() {
            return String::new();
        }
        let words = words(language);
        let mut lines = Vec::new();
        if !self.credits.is_empty() {
            lines.push(format!("{}:", words.heading));
            lines.extend(
                self.credits
                    .iter()
                    .map(|credit| format!("- {}", credit_line(credit, &words, Form::Long))),
            );
        }
        lines.extend(
            self.notices
                .iter()
                .map(|notice| notice_text(notice, &words)),
        );
        lines
            .into_iter()
            .filter(|line| !line.trim().is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The card's lines, in `language`: the heading, each credit in its
    /// short form, then the notices. Empty when the block is.
    pub fn card_lines(&self, language: ContentLanguage) -> Vec<String> {
        if self.is_empty() {
            return Vec::new();
        }
        let words = words(language);
        let mut lines = vec![words.heading.to_owned()];
        lines.extend(
            self.credits
                .iter()
                .map(|credit| credit_line(credit, &words, Form::Short)),
        );
        lines.extend(
            self.notices
                .iter()
                .map(|notice| notice_text(notice, &words)),
        );
        lines.retain(|line| !line.trim().is_empty());
        lines
    }

    /// The short credit of the record `record`, in `language`: what a
    /// clip shows in its corner while it plays (*Credit on screen while it
    /// plays*).
    pub fn on_screen_line(credit: &Credit, language: ContentLanguage) -> String {
        credit_line(credit, &words(language), Form::Short)
    }
}

/// What a highlight shows over its picture (*Video: @author*), in
/// `language`: the author, or the title or the address of a source with no
/// author; `None` when its credit says nothing. An `@name` is kept: over a
/// picture it mentions nobody.
pub fn source_on_screen(credit: &VideoCredit, language: ContentLanguage) -> Option<String> {
    let name = [&credit.author, &credit.title]
        .into_iter()
        .find(|text| !text.is_empty())
        .cloned()
        .or_else(|| (!credit.address.is_empty()).then(|| short_address(&credit.address)))?;
    Some(format!("{}: {name}", words(language).video_by))
}

/// What the card a highlight ends on says of the whole video, in
/// `language`: that this is where it is, its title (else its author), and
/// its address as short as it can be typed. Empty when its credit says
/// nothing.
pub fn source_on_end_card(credit: &VideoCredit, language: ContentLanguage) -> Vec<String> {
    let name = [&credit.title, &credit.author]
        .into_iter()
        .find(|text| !text.is_empty());
    let address = source_address(&credit.address).map(|address| short_address(&address));
    let known: Vec<String> = name.cloned().into_iter().chain(address).collect();
    if known.is_empty() {
        return known;
    }
    std::iter::once(words(language).full_video.to_owned())
        .chain(known)
        .collect()
}

/// The line a post's text says when its credits are on the card at the
/// end of the video, in `language`.
pub fn card_pointer(language: ContentLanguage) -> &'static str {
    words(language).pointer
}

/// A stable fingerprint of an attribution's block (FNV-1a), so a render
/// can tell which block its card shows.
pub fn block_fingerprint(block: &str) -> String {
    let hash = block.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{hash:016x}")
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Form {
    /// For a post's text: the licence's whole address and the page.
    Long,
    /// For the card and on screen: the licence's short address, no page.
    Short,
}

/// The licence's name in the video's language: CC licences by their own
/// short names, the others in words.
fn licence_name(code: LicenceCode, words: &Words) -> String {
    code.short_name().unwrap_or_else(|| {
        match code {
            LicenceCode::UsGov => words.us_gov,
            LicenceCode::Pexels => words.pexels,
            LicenceCode::Pixabay => words.pixabay,
            _ => words.public_domain,
        }
        .to_owned()
    })
}

/// An address as a credit shows it: `http` or `https` only, cut at any
/// fragment, and left out when it holds what a network reads as a
/// mention, a tag or markup.
fn post_address(address: &str) -> Option<String> {
    let address = address.split('#').next().unwrap_or_default().trim();
    let web = address.starts_with("https://") || address.starts_with("http://");
    let clean = !address
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '<' | '>' | '@'));
    (web && clean && address.len() > "https://".len()).then(|| address.to_owned())
}

/// A licence's short address, as the card shows it:
/// `creativecommons.org/licenses/by/4.0`.
pub fn short_address(address: &str) -> String {
    let rest = address
        .strip_prefix("https://")
        .or_else(|| address.strip_prefix("http://"))
        .unwrap_or(address);
    let rest = rest.strip_prefix("www.").unwrap_or(rest);
    rest.trim_end_matches('/').to_owned()
}

/// Text that goes into a post, cleaned as a bank's credit text is but not
/// cut: what a network would read as markup, a mention or a tag (`<`,
/// `>`, `@`, `#`) taken out, on one line.
pub fn clean_post_text(text: &str) -> String {
    text.chars()
        .filter(|c| !crate::media_review::invisible(*c) && !crate::media_bank::post_sign(*c))
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// *“Title” by Author*, built from its parts: a title holding `{author}`
/// stays as it is.
fn title_by(title: &str, author: &str, words: &Words) -> String {
    let mut line = String::new();
    for (ix, piece) in words.credit.split("{title}").enumerate() {
        if ix > 0 {
            line.push_str(title);
        }
        line.push_str(&piece.replace("{author}", author));
    }
    line
}

/// A source's own address: as [`post_address`], where an `@` starts a part
/// of the path, as TikTok and YouTube name their users.
fn source_address(address: &str) -> Option<String> {
    post_address(&address.replace("/@", "/")).and_then(|_| {
        let address = address.split('#').next().unwrap_or_default().trim();
        (!address.is_empty()).then(|| address.to_owned())
    })
}

/// A highlight's source in one line, of what is known of it.
fn source_line(source: &VideoCredit, words: &Words, form: Form) -> String {
    let (title, author) = (
        clean_post_text(&source.title),
        clean_post_text(&source.author),
    );
    let mut parts = Vec::new();
    match (title.is_empty(), author.is_empty()) {
        (false, false) => parts.push(title_by(&title, &author, words)),
        (false, true) => parts.push(title),
        (true, false) => parts.push(author),
        (true, true) => {}
    }
    match form {
        Form::Long => parts.extend(source_address(&source.address)),
        // On the card there is nothing to click: the address stands only
        // for a source known by nothing else.
        Form::Short if parts.is_empty() => {
            parts.extend(source_address(&source.address).map(|address| short_address(&address)));
        }
        Form::Short => {}
    }
    if parts.is_empty() {
        parts.push(words.untitled.to_owned());
    }
    parts.join(" \u{b7} ")
}

fn credit_line(credit: &Credit, words: &Words, form: Form) -> String {
    let record = match credit {
        // As its owner wrote it, in every language.
        Credit::Survey(survey) => return survey.credit().to_owned(),
        Credit::Declared { line, .. } | Credit::Model(line) => {
            // A line made only of what cleaning takes out still credits.
            let line = clean_post_text(line);
            return if line.is_empty() {
                words.untitled.to_owned()
            } else {
                line
            };
        }
        Credit::Source(source) => return source_line(source, words, form),
        Credit::Found(record) | Credit::Adapted(record) => record,
    };
    let title = clean_credit(&record.title);
    let title = if title.is_empty() {
        words.untitled.to_owned()
    } else {
        title
    };
    let author = clean_credit(&record.author);
    let author = if author.is_empty() {
        record
            .bank
            .parse::<BankCode>()
            .map(|bank| bank.name().to_owned())
            .unwrap_or_else(|_| clean_credit(&record.bank))
    } else {
        author
    };
    let mut line = title_by(&title, &author, words);
    if matches!(credit, Credit::Adapted(_)) {
        line = format!("{} {line}", words.adapted_from);
    }
    let address = record.licence.address();
    let mut parts = vec![line, licence_name(record.licence, words)];
    match form {
        Form::Long => parts.push(address),
        Form::Short => parts.push(short_address(&address)),
    }
    // Every licence Bardo offers allows changes, and Bardo always crops,
    // scales and grades.
    if record.licence.terms().changes {
        parts.push(words.changed.to_owned());
    }
    if form == Form::Long
        && let Some(page) = post_address(&record.page)
    {
        parts.push(page);
    }
    parts.join(" \u{b7} ")
}

fn notice_text(notice: &Notice, words: &Words) -> String {
    match notice {
        Notice::NoEndorsement => words.no_endorsement.to_owned(),
        Notice::ShareAlike => words.share_alike.to_owned(),
        Notice::Declared(text) => clean_post_text(text),
        Notice::Dramatized => words.dramatized.to_owned(),
    }
}

// ---------------------------------------------------------------------
// Where the block goes

/// Whether `network` always gets the attribution card when its block is
/// not empty: Kick takes no text, and TikTok's caption is finished in its
/// own app.
pub fn card_always(network: Network) -> bool {
    matches!(network, Network::Kick | Network::TikTok)
}

/// `footer` with `addition` after it, a blank line between.
pub fn footer_with(footer: &str, addition: &str) -> String {
    [footer.trim(), addition.trim()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// Whether `block` fits `network`'s text with the post as it is: the
/// network takes text, is not one that always gets the card, and the
/// post's text with the block after the footer keeps the network's
/// length.
pub fn block_fits(network: Network, draft: &VideoMetadataDraft, footer: &str, block: &str) -> bool {
    if card_always(network) || network.metadata_rules().text.is_none() {
        return false;
    }
    !problems_with(network, draft, None, &footer_with(footer, block))
        .contains(&MetadataProblem::TextTooLong)
}

/// The credits of a post, by where they have to be, may be and are asked to
/// be (#442, #709). For a video of the user's own the three texts are one;
/// a highlight's source is in each as the user chose its places.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PostCredits {
    /// What the text or the card has to carry: a post with it in neither is
    /// refused. A source credited on screen is not in it.
    pub required: String,
    /// What the text carries where it fits; at least `required`.
    pub text: String,
    /// What a card shows; empty for none.
    pub card: String,
    /// The user asked for the card: every network's file ends on it.
    pub card_asked: bool,
    /// What the source's credit over the picture says; `None` for none.
    pub on_screen: Option<String>,
    /// Nothing but the source is credited: there is no licence's page to
    /// look at again.
    pub source_alone: bool,
}

impl PostCredits {
    /// Credits that have to be in the text or on the card (#442).
    pub fn all_required(block: String) -> PostCredits {
        PostCredits {
            required: block.clone(),
            text: block.clone(),
            card: block,
            ..PostCredits::default()
        }
    }

    /// The credits as a review shows them: what the text carries, or the
    /// card alone.
    pub fn shown(&self) -> &str {
        if self.text.is_empty() {
            &self.card
        } else {
            &self.text
        }
    }

    /// Nothing is credited anywhere.
    pub fn is_empty(&self) -> bool {
        self.shown().is_empty() && self.on_screen.is_none()
    }

    /// The most of them that the text of a post for `network` has room for.
    fn fitting(&self, network: Network, draft: &VideoMetadataDraft, footer: &str) -> Option<&str> {
        [&self.text, &self.required]
            .into_iter()
            .filter(|block| !block.is_empty())
            .find(|block| block_fits(network, draft, footer, block))
            .map(String::as_str)
    }
}

/// Whether a render for `network` ends on the attribution card, decided
/// before it is rendered: when the user asked for one; always on Kick and
/// TikTok; on YouTube, Instagram and X when what has to be credited takes
/// more than half of the network's text, or does not fit the post as it is
/// written (`draft`, when there is one). A text that later grows past the
/// block's room is refused at the upload and export reviews, which offer to
/// render again.
pub fn needs_card(
    network: Network,
    draft: Option<&VideoMetadataDraft>,
    footer: &str,
    credits: &PostCredits,
) -> bool {
    if credits.card_asked && !credits.card.is_empty() {
        return true;
    }
    let block = credits.required.as_str();
    if block.is_empty() {
        return false;
    }
    let Some(limit) = network.metadata_rules().text else {
        return true;
    };
    if card_always(network) || text_length(network, block) > limit / 2 {
        return true;
    }
    draft.is_some_and(|draft| !block_fits(network, draft, footer, block))
}

/// Where a post's credits are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Placement {
    /// Nothing to credit or say.
    None,
    /// In the post's text, after the footer.
    Text,
    /// On the card the render ends on; the text says so where it can.
    Card,
    /// Over the picture alone (#709): the text has no room for them, or
    /// takes none.
    OnScreen,
    /// Nowhere: the render has no card for this block and the text cannot
    /// carry it. The upload and the export are refused.
    Missing,
}

/// Where the credits of a post go: on the render's card when it shows them
/// (`card` is the fingerprint the render recorded), else in the text when
/// they fit, else over the picture where that is enough, else nowhere,
/// which is refused.
pub fn placement(
    network: Network,
    draft: Option<&VideoMetadataDraft>,
    footer: &str,
    credits: &PostCredits,
    card: Option<&str>,
) -> Placement {
    let shown = !credits.card.is_empty() && card == Some(block_fingerprint(&credits.card).as_str());
    if shown {
        Placement::Card
    } else if draft.is_some_and(|draft| credits.fitting(network, draft, footer).is_some()) {
        Placement::Text
    } else if !credits.required.is_empty() {
        Placement::Missing
    } else if credits.on_screen.is_some() {
        Placement::OnScreen
    } else {
        Placement::None
    }
}

/// The footer a post is composed with: the account's, then the credits, or
/// the line that points at the card (left out where it would not fit). A
/// card the user asked for does not take from the text what fits in it.
pub fn footer_for(
    network: Network,
    draft: &VideoMetadataDraft,
    footer: &str,
    credits: &PostCredits,
    placement: &Placement,
    language: ContentLanguage,
) -> String {
    let in_text = || credits.fitting(network, draft, footer);
    match placement {
        Placement::Text => footer_with(footer, in_text().unwrap_or_default()),
        Placement::Card if credits.text.is_empty() => footer.to_owned(),
        Placement::Card => {
            if credits.card_asked
                && let Some(block) = in_text()
            {
                return footer_with(footer, block);
            }
            let with = footer_with(footer, card_pointer(language));
            let fits = network.metadata_rules().text.is_some()
                && !problems_with(network, draft, None, &with)
                    .contains(&MetadataProblem::TextTooLong);
            if fits { with } else { footer.to_owned() }
        }
        Placement::None | Placement::OnScreen | Placement::Missing => footer.to_owned(),
    }
}

// ---------------------------------------------------------------------
// The card

/// The card's letters' height, as a share of the frame's short side: the
/// fixed minimum the card is set at, readable on a phone.
pub const CARD_TEXT: f64 = 0.04;
/// How tall a line of the card is, as a share of the letters' size.
pub const CARD_LINE_HEIGHT: f64 = 1.5;
/// A generous guess at a letter's advance in the card's font (Poppins), as
/// a share of its size, so the lines the card is paged by are never fewer
/// than libass draws.
pub const CARD_ADVANCE: f64 = 0.66;
/// The space kept at each side, as a share of the width, and above and
/// below, as a share of the height.
pub const CARD_SIDE: f64 = 0.08;
pub const CARD_TOP: f64 = 0.1;
/// The least a page stays on screen.
pub const CARD_PAGE_LEAST: Duration = Duration::from_secs(3);

/// One page of the attribution card: its lines and how long it shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardPage {
    pub lines: Vec<String>,
    pub length: Duration,
}

/// How many advances `c` takes: two for East Asian wide letters, which
/// are about square.
fn advance(c: char) -> usize {
    let wide = matches!(
        c,
        '\u{1100}'..='\u{115F}'
            | '\u{2E80}'..='\u{A4CF}'
            | '\u{AC00}'..='\u{D7A3}'
            | '\u{F900}'..='\u{FAFF}'
            | '\u{FE30}'..='\u{FE4F}'
            | '\u{FF00}'..='\u{FF60}'
            | '\u{FFE0}'..='\u{FFE6}'
            | '\u{1F300}'..='\u{1FAFF}'
            | '\u{20000}'..='\u{3FFFD}'
    );
    if wide { 2 } else { 1 }
}

/// `text` broken into rows of at most `width` advances: at spaces where it
/// can, and inside a word too long for a row, so nothing runs past the
/// frame's edge (libass breaks only at spaces).
fn rows(text: &str, width: usize) -> Vec<String> {
    let width = width.max(2);
    let mut rows: Vec<String> = Vec::new();
    let mut row = String::new();
    let mut used = 0usize;
    for word in text.split_whitespace() {
        let wide: usize = word.chars().map(advance).sum();
        let gap = usize::from(used > 0);
        if used + gap + wide <= width {
            if gap == 1 {
                row.push(' ');
            }
            row.push_str(word);
            used += gap + wide;
            continue;
        }
        if used > 0 {
            rows.push(std::mem::take(&mut row));
            used = 0;
        }
        // Too long for a row: broken after a slash or a dot where it can
        // (an address reads best so), else between letters.
        let mut pieces: Vec<String> = Vec::new();
        let mut piece = String::new();
        for c in word.chars() {
            piece.push(c);
            if matches!(c, '/' | '.' | '_' | '-') {
                pieces.push(std::mem::take(&mut piece));
            }
        }
        if !piece.is_empty() {
            pieces.push(piece);
        }
        for piece in pieces {
            let wide: usize = piece.chars().map(advance).sum();
            if used > 0 && used + wide > width {
                rows.push(std::mem::take(&mut row));
                used = 0;
            }
            for c in piece.chars() {
                if used + advance(c) > width {
                    rows.push(std::mem::take(&mut row));
                    used = 0;
                }
                row.push(c);
                used += advance(c);
            }
        }
    }
    if !row.is_empty() || rows.is_empty() {
        rows.push(row);
    }
    rows
}

/// The letters a card line holds and the lines a page holds, for frames
/// of `aspect`.
fn card_room(aspect: AspectRatio) -> (usize, usize) {
    // Sizes as shares of the short side, so any resolution pages alike.
    let (width, height) = match aspect {
        AspectRatio::Vertical => (1.0, 16.0 / 9.0),
        AspectRatio::Landscape => (16.0 / 9.0, 1.0),
    };
    let letter = CARD_TEXT * CARD_ADVANCE;
    let across = ((width * (1.0 - 2.0 * CARD_SIDE)) / letter).floor() as usize;
    let down =
        ((height * (1.0 - 2.0 * CARD_TOP)) / (CARD_TEXT * CARD_LINE_HEIGHT)).floor() as usize;
    (across.max(1), down.max(1))
}

/// How long a page of `lines` wrapped lines shows: at least 3 seconds, and
/// a second for every two lines.
fn page_length(lines: usize) -> Duration {
    CARD_PAGE_LEAST.max(Duration::from_secs(lines.div_ceil(2) as u64))
}

/// The card's pages for `lines` in frames of `aspect`, each line broken
/// into the rows it takes: a line kept whole on one page where it fits,
/// as many rows on a page as it holds.
pub fn card_pages(lines: &[String], aspect: AspectRatio) -> Vec<CardPage> {
    let (across, down) = card_room(aspect);
    let mut pages: Vec<CardPage> = Vec::new();
    let mut page: Vec<String> = Vec::new();
    let close = |pages: &mut Vec<CardPage>, page: &mut Vec<String>| {
        if !page.is_empty() {
            let length = page_length(page.len());
            pages.push(CardPage {
                lines: std::mem::take(page),
                length,
            });
        }
    };
    for line in lines {
        let broken = rows(line, across);
        // A line starts a new page rather than break across two, unless
        // it is taller than a page itself.
        if !page.is_empty() && page.len() + broken.len() > down {
            close(&mut pages, &mut page);
        }
        for row in broken {
            if page.len() == down {
                close(&mut pages, &mut page);
            }
            page.push(row);
        }
    }
    close(&mut pages, &mut page);
    pages
}

/// How long the card of `pages` runs.
pub fn card_length(pages: &[CardPage]) -> Duration {
    pages.iter().map(|page| page.length).sum()
}

// ---------------------------------------------------------------------
// Before publishing

/// What changed about a found asset's page since it was downloaded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageChange {
    /// The bank no longer has it.
    Gone,
    /// The bank no longer states the licence it was downloaded under; what
    /// it states now.
    Relicensed { now: Vec<LicenceReading> },
}

/// What changed for `record` given what its bank answers now for its id
/// (`None`: it is gone). `None` when it still states the record's
/// licence.
pub fn page_change(record: &LicenceRecord, now: Option<&BankResult>) -> Option<PageChange> {
    let Some(now) = now else {
        return Some(PageChange::Gone);
    };
    let still = now.stated.contains(&LicenceReading::Known(record.licence));
    (!still).then(|| PageChange::Relicensed {
        now: now.stated.clone(),
    })
}

#[cfg(test)]
mod tests;
