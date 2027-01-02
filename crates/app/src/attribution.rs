//! Attribution in every post (#442, docs/spec/dossier.md *Originality and
//! disclosure*, ADR-0056 point 7): what a render shows that is not the
//! user's own is credited in each network's text or on the attribution
//! card the render ends on, and the upload and export reviews refuse a
//! render that has neither.
//!
//! The block is read from what the render shows (`RenderedCredits::files`,
//! kept with the file) and the project's licence records and declarations
//! as they are, in the video's language. The card is composed by Bardo:
//! black pages of white text drawn by libass, appended to the network's
//! render after the last word. A clip may also carry its credit in its
//! corner while it plays (*Credit on screen while it plays*).
//!
//! A highlight's video credits its source too (#709, docs/spec/highlights.md
//! *Credit*), wherever the user left it on: that one is never asked for.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use bardo_domain::{
    AspectRatio, BankCode, BankError, BankKeys, CardPage, ContentLanguage, Credit, FoundKind,
    HighlightVideo, KeyNeed, LicenceRecord, MediaAsset, MediaAssetId, MediaBank, MediaKind,
    MediaRights, ON_SCREEN_START, OnScreenCredit, PageChange, PostCredits, ProfileId,
    RenderAttribution, RepositoryError, ThreeDShown, Touches, VideoProject, VideoProjectId,
    block_fingerprint, card_length, card_pages, first_appearances, page_change, source_on_screen,
};
use bardo_media::ffmpeg::{ClipSource, CreditPlace, CreditText, Framing, RenderPlan, VideoClip};
use serde::{Deserialize, Serialize};

use crate::Bardo;

/// The files a plan shows, each once, in the order they first appear: the
/// names of its clips' sources in the project folder.
pub(crate) fn plan_files(plan: &RenderPlan) -> Vec<String> {
    let names: Vec<String> = plan
        .video
        .iter()
        .filter_map(|clip| match &clip.source {
            ClipSource::Video(path)
            | ClipSource::Piece(path)
            | ClipSource::Held { path, .. }
            | ClipSource::Still(path) => Path::new(path)
                .file_name()
                .map(|name| name.to_string_lossy().into_owned()),
            ClipSource::Black => None,
        })
        .collect();
    first_appearances(names.iter().map(String::as_str))
}

/// What a video's attribution is read from: its media, their rights, its
/// dossier's marks and its language.
#[derive(Debug, Clone)]
pub(crate) struct AttributionSource {
    pub(crate) assets: Vec<MediaAsset>,
    pub(crate) rights: MediaRights,
    /// Its 3D scenes with a clip, each with whose work it shows (#735).
    pub(crate) three_d: Vec<ThreeDShown>,
    pub(crate) dramatized: bool,
    pub(crate) language: ContentLanguage,
    /// The highlight the video is, whose source it credits.
    pub(crate) highlight: Option<HighlightVideo>,
}

impl AttributionSource {
    /// The attribution of a render that shows `files`.
    pub(crate) fn of(&self, files: &[String]) -> RenderAttribution {
        RenderAttribution::of_video(
            files,
            &self.assets,
            &self.rights,
            &self.three_d,
            self.dramatized,
        )
    }

    /// The files among `files` that carry a credit now: what a render
    /// keeps as credited, so a file that later loses its credit (its
    /// declared import removed) is noticed.
    pub(crate) fn credited(&self, files: &[String]) -> Vec<String> {
        files
            .iter()
            .filter(|file| !self.of(std::slice::from_ref(*file)).credits.is_empty())
            .cloned()
            .collect()
    }

    /// Whether a file among `files`, credited when rendered, has no credit
    /// now: the render shows it, and no post could say whose it is.
    pub(crate) fn lost_credit(&self, files: &[String]) -> bool {
        files
            .iter()
            .any(|file| self.of(std::slice::from_ref(file)).credits.is_empty())
    }

    /// What a render that shows `files` credits and where it goes, in the
    /// video's language.
    pub(crate) fn credits(&self, files: &[String]) -> PostCredits {
        let others = self.of(files);
        let block = others.block(self.language);
        let Some(video) = self.credited_highlight() else {
            return PostCredits::all_required(block);
        };
        let with_source = others.with_source(&video.credit).block(self.language);
        let places = video.places;
        let on_screen = (places.on_screen != OnScreenCredit::Off)
            .then(|| source_on_screen(&video.credit, self.language))
            .flatten();
        let source_alone = block.is_empty();
        PostCredits {
            text: if places.in_text {
                with_source.clone()
            } else {
                block.clone()
            },
            card: if self.card_has_source(video) {
                with_source.clone()
            } else {
                block.clone()
            },
            // Where the text has no room for the source, it is on the card
            // unless it is on screen already.
            required: if places.in_text && on_screen.is_none() {
                with_source
            } else {
                block
            },
            card_asked: places.card,
            on_screen,
            source_alone,
        }
    }

    /// The highlight, when there is something to credit of its source.
    fn credited_highlight(&self) -> Option<&HighlightVideo> {
        self.highlight
            .as_ref()
            .filter(|video| !video.credit.is_empty())
    }

    /// Whether a card of the highlight names its source: when it was asked
    /// for, or stands in for a text with no room.
    fn card_has_source(&self, video: &HighlightVideo) -> bool {
        video.places.card || (video.places.in_text && video.places.on_screen == OnScreenCredit::Off)
    }

    /// The card of a render that shows `files`, in frames of `aspect`.
    pub(crate) fn card(&self, files: &[String], aspect: AspectRatio) -> CardOrder {
        let mut attribution = self.of(files);
        if let Some(video) = self
            .credited_highlight()
            .filter(|video| self.card_has_source(video))
        {
            attribution = attribution.with_source(&video.credit);
        }
        let block = attribution.block(self.language);
        let pages = card_pages(&attribution.card_lines(self.language), aspect);
        CardOrder::new(&block, &pages)
    }

    /// `plan` with each clip's credit in its corner while it plays, for
    /// the assets whose *Credit on screen while it plays* is on, and a
    /// highlight's source over the picture for as long as the user chose.
    pub(crate) fn with_on_screen(&self, mut plan: RenderPlan) -> RenderPlan {
        plan.credits.extend(
            self.highlight
                .as_ref()
                .and_then(|video| source_over(video, self.language, &plan)),
        );
        if self.rights.on_screen.is_empty() {
            return plan;
        }
        let shown = |asset: MediaAssetId| self.rights.on_screen.contains(&asset);
        let mut at = Duration::ZERO;
        let mut credits = Vec::new();
        for clip in &plan.video {
            let start = at;
            at += clip.duration;
            let (ClipSource::Video(path)
            | ClipSource::Piece(path)
            | ClipSource::Held { path, .. }
            | ClipSource::Still(path)) = &clip.source
            else {
                continue;
            };
            let Some(file) = Path::new(path)
                .file_name()
                .map(|name| name.to_string_lossy())
            else {
                continue;
            };
            let attribution = self.of(&[file.into_owned()]);
            let lines: Vec<String> = attribution
                .credits
                .iter()
                .filter(|credit| match credit {
                    Credit::Found(record) | Credit::Adapted(record) => shown(record.asset),
                    Credit::Declared { asset, .. } => shown(*asset),
                    // Drawn once over the whole cut, not clip by clip.
                    Credit::Source(_) => false,
                    // In the description alone (#735).
                    Credit::Survey(_) | Credit::Model(_) => false,
                })
                .map(|credit| RenderAttribution::on_screen_line(credit, self.language))
                .collect();
            if lines.is_empty() {
                continue;
            }
            credits.push(CreditText {
                lines,
                at: start,
                duration: clip.duration,
                place: CreditPlace::Corner,
            });
        }
        plan.credits.extend(credits);
        plan
    }
}

/// `video` with its source's title and author as `touches` let them be
/// read: masked words are masked in its credit too. The address stays, or
/// it would lead nowhere.
pub(crate) fn masked_source(mut video: HighlightVideo, touches: &Touches) -> HighlightVideo {
    if touches.masked.is_some() {
        video.credit.title = touches.masked_text(&video.credit.title);
        video.credit.author = touches.masked_text(&video.credit.author);
    }
    video
}

/// Whether a highlight says on screen, at any time, whose video it is of.
pub(crate) fn names_source(video: &HighlightVideo, language: ContentLanguage) -> bool {
    video.places.on_screen != OnScreenCredit::Off
        && source_on_screen(&video.credit, language).is_some()
}

/// A highlight's source over `plan`, for as long as the user chose, and
/// never over its end card, which names it: renders and the editor's
/// preview draw it the same.
pub(crate) fn source_over(
    video: &HighlightVideo,
    language: ContentLanguage,
    plan: &RenderPlan,
) -> Option<CreditText> {
    let length = match &plan.extras.end_card {
        Some(card) => card.at,
        None => plan.duration(),
    };
    let duration = match video.places.on_screen {
        OnScreenCredit::Off => return None,
        OnScreenCredit::Start => ON_SCREEN_START.min(length),
        OnScreenCredit::Throughout => length,
    };
    Some(CreditText {
        lines: vec![source_on_screen(&video.credit, language)?],
        at: Duration::ZERO,
        duration,
        place: CreditPlace::Source,
    })
}

/// The attribution card a render ends on: its pages, and the fingerprint
/// of the block it shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct CardOrder {
    pub(crate) block: String,
    pub(crate) pages: Vec<CardPageOrder>,
}

/// One page of the card, as a render job keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct CardPageOrder {
    pub(crate) lines: Vec<String>,
    pub(crate) millis: u64,
}

impl CardOrder {
    fn new(block: &str, pages: &[CardPage]) -> CardOrder {
        CardOrder {
            block: block_fingerprint(block),
            pages: pages
                .iter()
                .map(|page| CardPageOrder {
                    lines: page.lines.clone(),
                    millis: u64::try_from(page.length.as_millis()).unwrap_or(u64::MAX),
                })
                .collect(),
        }
    }

    /// How long the card runs.
    pub(crate) fn length(&self) -> Duration {
        self.pages
            .iter()
            .map(|page| Duration::from_millis(page.millis))
            .sum()
    }

    /// Its pages, as the domain counts them.
    pub(crate) fn card_pages(&self) -> Vec<CardPage> {
        self.pages
            .iter()
            .map(|page| CardPage {
                lines: page.lines.clone(),
                length: Duration::from_millis(page.millis),
            })
            .collect()
    }

    /// `plan` ending on this card: black for its length after the last
    /// clip, with each page drawn over it in turn.
    pub(crate) fn appended_to(&self, mut plan: RenderPlan) -> RenderPlan {
        let length = card_length(&self.card_pages());
        if length.is_zero() {
            return plan;
        }
        let mut at = plan.duration();
        plan.video.push(VideoClip {
            source: ClipSource::Black,
            start: Duration::ZERO,
            duration: length,
            framing: Framing::Fit,
            transition: None,
            motion: None,
            depth: None,
            slowed: None,
            offset: std::time::Duration::ZERO,
            last_frame: None,
            finish: bardo_domain::Finish::None,
        });
        for page in &self.pages {
            let length = Duration::from_millis(page.millis);
            plan.credits.push(CreditText {
                lines: page.lines.clone(),
                at,
                duration: length,
                place: CreditPlace::Page,
            });
            at += length;
        }
        plan
    }
}

/// What re-reading a found asset's page found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageCheck {
    /// The bank still offers it under the licence recorded.
    Same,
    /// It is gone from the bank, or the bank states another licence now.
    Changed(PageChange),
    /// The bank could not be asked (no key, its limit, no connection, or
    /// a bank Bardo cannot ask by id): nothing is known.
    NotChecked,
}

/// One found asset's page, re-read before publishing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageCheckItem {
    pub asset: MediaAssetId,
    pub title: String,
    pub page: String,
    pub check: PageCheck,
}

/// Re-reads the pages of the found assets a video's renders show, free,
/// before publishing (#442). It never blocks an upload or an export: the
/// reviews show what changed and the user decides. It holds no UI state,
/// so the Publish stage runs it off the UI thread.
#[derive(Clone)]
pub struct PageRecheck {
    owner: ProfileId,
    wanted: Vec<(LicenceRecord, FoundKind)>,
    banks: Vec<Arc<dyn MediaBank>>,
    keys: Arc<dyn BankKeys>,
}

impl PageRecheck {
    /// How many pages it re-reads.
    pub fn len(&self) -> usize {
        self.wanted.len()
    }

    pub fn is_empty(&self) -> bool {
        self.wanted.is_empty()
    }

    /// Asks each record's bank for its result again until `stop` is set;
    /// a bank that cannot be asked is not asked again in this run. Blocks:
    /// call it off the UI thread.
    pub fn run(&self, stop: &AtomicBool) -> Vec<PageCheckItem> {
        let mut failed: Vec<BankCode> = Vec::new();
        let mut checked = Vec::new();
        for (record, kind) in &self.wanted {
            let check = if stop.load(Ordering::Relaxed) {
                PageCheck::NotChecked
            } else {
                self.check(record, *kind, &mut failed)
            };
            checked.push(PageCheckItem {
                asset: record.asset,
                title: record.title.clone(),
                page: record.page.clone(),
                check,
            });
        }
        checked
    }

    fn check(
        &self,
        record: &LicenceRecord,
        kind: FoundKind,
        failed: &mut Vec<BankCode>,
    ) -> PageCheck {
        let Ok(code) = record.bank.parse::<BankCode>() else {
            return PageCheck::NotChecked;
        };
        if failed.contains(&code) {
            return PageCheck::NotChecked;
        }
        let Some(bank) = self.banks.iter().find(|bank| bank.code() == code) else {
            return PageCheck::NotChecked;
        };
        let key = if code.key() == KeyNeed::None {
            None
        } else {
            match self.keys.bank_key(self.owner, code) {
                Ok(Some(key)) => Some(key),
                _ => {
                    failed.push(code);
                    return PageCheck::NotChecked;
                }
            }
        };
        match bank.look_up(&record.result_id, kind, key.as_ref()) {
            Ok(now) => {
                page_change(record, now.as_ref()).map_or(PageCheck::Same, PageCheck::Changed)
            }
            Err(BankError::Gone) => PageCheck::Changed(PageChange::Gone),
            Err(error) => {
                tracing::info!("a found asset's page was not re-read: {error}");
                failed.push(code);
                PageCheck::NotChecked
            }
        }
    }
}

impl Bardo {
    /// What re-reads the pages of the found assets `video`'s renders show,
    /// or `None` when they show none. Nothing is paid.
    pub fn page_recheck(
        &self,
        video: VideoProjectId,
    ) -> Result<Option<PageRecheck>, RepositoryError> {
        let assets = self.media_assets.media_assets(video)?;
        let rights = self.media_rights.media_rights(video)?;
        let shown: Vec<String> = first_appearances(
            self.renders
                .renders(video)?
                .iter()
                .flat_map(|render| render.credits.files.iter().map(String::as_str)),
        );
        // The records the renders credit, adapted clips' sources included.
        // A custom bank's (its licence mapped by a description) is left
        // out: a description has no look-up (#443).
        let wanted: Vec<(LicenceRecord, FoundKind)> =
            RenderAttribution::of(&shown, &assets, &rights, false)
                .credits
                .iter()
                .filter_map(Credit::record)
                .filter(|record| record.mapping.is_none())
                .map(|record| {
                    let picture = assets
                        .iter()
                        .any(|asset| asset.id == record.asset && asset.kind == MediaKind::Picture);
                    let kind = if picture {
                        FoundKind::Picture
                    } else {
                        FoundKind::Footage
                    };
                    (record.clone(), kind)
                })
                .collect();
        // Only the banks switched on are asked, as for a search.
        let on: Vec<BankCode> = self
            .media_banks()?
            .into_iter()
            .filter(|setting| setting.on)
            .map(|setting| setting.bank)
            .collect();
        Ok((!wanted.is_empty()).then(|| PageRecheck {
            owner: self.profile.id,
            wanted,
            // A custom bank's description has no look-up: its results are
            // not checked (#443).
            banks: self
                .banks
                .built_in()
                .iter()
                .filter(|bank| on.contains(&bank.code()))
                .cloned()
                .collect(),
            keys: Arc::clone(&self.bank_keys),
        }))
    }

    /// What `project`'s attribution is read from, as stored now.
    pub(crate) fn attribution_source(
        &self,
        project: &VideoProject,
    ) -> Result<AttributionSource, RepositoryError> {
        let assets = self.media_assets.media_assets(project.id)?;
        let rights = self.media_rights.media_rights(project.id)?;
        let dramatized = self
            .dossiers
            .dossier(project.id)?
            .is_some_and(|dossier| dossier.marks().is_dramatized());
        let language = self
            .video_details(project)?
            .map(|details| details.language())
            .unwrap_or_default();
        let language = match project.is_highlight() {
            true => self.published_language(project.id, language)?,
            false => language,
        };
        Ok(AttributionSource {
            assets,
            rights,
            three_d: (self.scene_plans.scene_plan(project.id)?)
                .map(|plan| ThreeDShown::of_plan(&plan))
                .unwrap_or_default(),
            dramatized,
            language,
            highlight: if project.is_highlight() {
                let touches = self.highlight_touches(project.id)?;
                self.highlight_videos
                    .highlight_video(project.id)?
                    .map(|video| masked_source(video, &touches))
            } else {
                None
            },
        })
    }
}

#[cfg(test)]
mod tests;
