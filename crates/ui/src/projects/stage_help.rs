//! What a stage tells the help button's menu (issue #558): the parts a
//! stage draws note themselves as they are drawn, the pure rule in
//! `bardo_app` says which sentences that makes, and each sentence gets
//! the guide section its info mark opened. Also which of the stages'
//! fields holds the focus, for the hints that show only then.

use std::cell::Cell;

use bardo_app::{CaptureShown, GuideRef, PublishShown, RenderShown, Stage, StageHelp, StagePage};
use gpui_kit::{App, SharedString, Window};

use super::ProjectsScreen;
use crate::{guide, kit};

/// What the stage on screen drew in this frame that its help explains.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Drawn {
    /// The Brief's cards.
    pub brief: bool,
    /// *Confirm the brief*.
    pub brief_confirm: bool,
    /// The Script stage's line about the video this one is a version of.
    pub version_of: bool,
    /// The Script stage's versions in other languages.
    pub versions: bool,
    /// The Narration stage's delivery notes.
    pub delivery: bool,
    /// The narration's player.
    pub player: bool,
    pub capture: Option<CaptureShown>,
    /// The end card's editor in the Scenes inspector.
    pub end_card: bool,
    pub render: Option<RenderShown>,
    pub publish: Option<PublishShown>,
}

/// The frame's notes, written while `&self` draws.
#[derive(Default)]
pub(super) struct DrawnCell(Cell<Drawn>);

impl DrawnCell {
    pub fn clear(&self) {
        self.0.set(Drawn::default());
    }

    pub fn get(&self) -> Drawn {
        self.0.get()
    }

    /// Notes one more part as drawn.
    pub fn note(&self, change: impl FnOnce(&mut Drawn)) {
        let mut drawn = self.0.get();
        change(&mut drawn);
        self.0.set(drawn);
    }

    /// Notes a part of the Capture stage.
    pub fn capture(&self, change: impl FnOnce(&mut CaptureShown)) {
        self.note(|drawn| change(drawn.capture.get_or_insert_default()));
    }

    /// Notes a part of the Publish stage.
    pub fn publish(&self, change: impl FnOnce(&mut PublishShown)) {
        self.note(|drawn| change(drawn.publish.get_or_insert_default()));
    }
}

/// Which of the stages' fields holds the keyboard's focus: a hint that
/// took an info mark's place shows while its field does (#558).
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct FieldFocus {
    /// The video settings' narrator, format, length and visual style.
    pub narrator: bool,
    pub format: bool,
    pub length: bool,
    pub style: bool,
    /// A Reel's cover time, in the upload review.
    pub cover: bool,
    /// An ad's brand accounts, in the upload review.
    pub sponsors: bool,
    /// The end card's second line.
    pub second_line: bool,
}

/// The guide section a sentence's info mark opened.
fn section(help: StageHelp) -> GuideRef {
    match help {
        StageHelp::Brief => guide::refs::BRIEF_ANGLE,
        StageHelp::HighlightCredit => guide::refs::HIGHLIGHT_VIDEO_CREDIT,
        StageHelp::BriefClaims => guide::refs::BRIEF_CLAIMS,
        StageHelp::BriefWords => guide::refs::BRIEF_WORDS,
        StageHelp::BriefConfirm => guide::refs::BRIEF_CONFIRM,
        StageHelp::VersionOf | StageHelp::Versions => guide::refs::SCRIPT_VERSIONS,
        StageHelp::Delivery => guide::refs::NARRATION_DELIVERY,
        StageHelp::NarrationWords => guide::refs::NARRATION_PLAY,
        StageHelp::TakeSpend => guide::refs::CAPTURE_SPEND,
        StageHelp::Takes => guide::refs::CAPTURE_TAKES,
        StageHelp::TakeMode => guide::refs::CAPTURE_MODE,
        StageHelp::TakeAnalysis => guide::refs::CAPTURE_ANALYSIS,
        StageHelp::ControlVideo => guide::refs::CAPTURE_CONTROL,
        StageHelp::TakeSet => guide::refs::CAPTURE_SET,
        StageHelp::ControlReview => guide::refs::CAPTURE_REVIEW,
        StageHelp::Performed => guide::refs::CAPTURE_PERFORMED,
        StageHelp::Preflight => guide::refs::CAPTURE_PREFLIGHT,
        StageHelp::EndCard => guide::refs::SCENES_END_CARD,
        StageHelp::Render => guide::refs::RENDER_TARGETS,
        StageHelp::RenderSettings => guide::refs::RENDER_SETTINGS,
        StageHelp::Publish => guide::refs::UPLOADING_NETWORKS,
        StageHelp::Chapters => guide::refs::UPLOADING_CHAPTERS,
        StageHelp::Thumbnail => guide::refs::UPLOADING_THUMBNAIL,
        StageHelp::Credits => guide::refs::UPLOADING_CREDITS,
        StageHelp::CreditsRecheck => guide::refs::UPLOADING_PAGE_RECHECK,
        StageHelp::Post => guide::refs::UPLOADING_POST,
        StageHelp::Sync => guide::refs::PERFORMANCE_SYNC,
        StageHelp::AdReview => guide::refs::UPLOADING_AD_REVIEW,
        StageHelp::Placements | StageHelp::PlacementTexts | StageHelp::PlacementWindows => {
            guide::refs::EXPORTING_ADS
        }
    }
}

impl ProjectsScreen {
    /// Reads which field holds the focus, before the frame is drawn.
    pub(super) fn read_field_focus(&mut self, window: &Window, cx: &App) {
        self.on_field = FieldFocus {
            narrator: kit::holds_focus(&self.narrator_select, window, cx),
            format: kit::holds_focus(&self.format_select, window, cx),
            length: kit::holds_focus(&self.length_select, window, cx),
            style: kit::holds_focus(&self.style_select, window, cx),
            cover: kit::holds_focus(&self.upload_cover, window, cx),
            sponsors: kit::holds_focus(&self.ad_sponsors, window, cx),
            second_line: kit::holds_focus(&self.card_second_line, window, cx),
        };
    }

    /// The help menu's sentences for `stage` as this frame drew it,
    /// each with the guide section that says more. The dossier says its
    /// own; Clips and Edit have none.
    pub(super) fn stage_help(&self, stage: Stage, cx: &App) -> Vec<(SharedString, GuideRef)> {
        let drawn = self.drawn.get();
        let page = match stage {
            Stage::Brief => StagePage::Brief {
                loaded: drawn.brief,
                confirm: drawn.brief_confirm,
            },
            Stage::Highlight => StagePage::Highlight,
            Stage::Script => StagePage::Script {
                version_of: drawn.version_of,
                versions: drawn.versions,
            },
            Stage::Narration => StagePage::Narration {
                delivery: drawn.delivery,
                player: drawn.player,
            },
            Stage::Capture => StagePage::Capture(drawn.capture),
            Stage::Scenes => StagePage::Scenes {
                end_card: drawn.end_card,
            },
            Stage::Render => StagePage::Render(drawn.render),
            Stage::Publish => StagePage::Publish(drawn.publish),
            Stage::Dossier | Stage::Clips | Stage::Edit => return Vec::new(),
        };
        let bardo = self.bardo.read(cx);
        StageHelp::of(page)
            .into_iter()
            .map(|help| (SharedString::from(bardo.stage_help(help)), section(help)))
            .collect()
    }
}
