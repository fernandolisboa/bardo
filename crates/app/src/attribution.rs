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

use std::path::Path;
use std::time::Duration;

use bardo_domain::{
    AspectRatio, CardPage, ContentLanguage, Credit, MediaAsset, MediaAssetId, MediaRights,
    RepositoryError, VideoProject, RenderAttribution, block_fingerprint, card_length, card_pages,
    creditable, first_appearances,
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
            ClipSource::Video(path) | ClipSource::Still(path) => {
                Path::new(path).file_name().map(|name| name.to_string_lossy().into_owned())
            }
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
    pub(crate) dramatized: bool,
    pub(crate) language: ContentLanguage,
}

impl AttributionSource {
    /// The attribution of a render that shows `files`.
    pub(crate) fn of(&self, files: &[String]) -> RenderAttribution {
        RenderAttribution::of(files, &self.assets, &self.rights, self.dramatized)
    }

    /// The block of a render that shows `files`, in the video's language.
    pub(crate) fn block(&self, files: &[String]) -> String {
        self.of(files).block(self.language)
    }

    /// The card of a render that shows `files`, in frames of `aspect`.
    pub(crate) fn card(&self, files: &[String], aspect: AspectRatio) -> CardOrder {
        let attribution = self.of(files);
        let block = attribution.block(self.language);
        let pages = card_pages(&attribution.card_lines(self.language), aspect);
        CardOrder::new(&block, &pages)
    }

    /// `plan` with each clip's credit in its corner while it plays, for
    /// the assets whose *Credit on screen while it plays* is on.
    pub(crate) fn with_on_screen(&self, mut plan: RenderPlan) -> RenderPlan {
        if self.rights.on_screen.is_empty() {
            return plan;
        }
        let shown = |asset: MediaAssetId| self.rights.on_screen.contains(&asset);
        let mut at = Duration::ZERO;
        let mut credits = Vec::new();
        for clip in &plan.video {
            let start = at;
            at += clip.duration;
            let (ClipSource::Video(path) | ClipSource::Still(path)) = &clip.source else {
                continue;
            };
            let Some(file) = Path::new(path).file_name().map(|name| name.to_string_lossy())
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

    /// Whether `asset` has a credit it could show on screen.
    pub(crate) fn creditable(&self, asset: &MediaAsset) -> bool {
        creditable(asset, &self.rights)
    }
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
            slowed: None,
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

impl Bardo {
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
        Ok(AttributionSource {
            assets,
            rights,
            dramatized,
            language,
        })
    }
}

#[cfg(test)]
mod tests;
