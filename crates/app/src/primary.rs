//! One primary action per screen (issue #397, docs/spec/interface-styles.md,
//! "The primary action").
//!
//! A screen gives every button a [`Rank`]. The accent fill, the primary
//! rank, is for one action at a time, and which one is decided by where
//! the action comes from, its [`Lead`], strongest first: an open dialog's,
//! then the pending decision of the picked item, then the stage's next
//! step, then the screen's create action. A button that may lead says
//! which of the four it is and asks [`Leads`], which answers primary to
//! one button of the strongest lead on screen and secondary to every
//! other.
//!
//! Screens are drawn part by part, and a dialog after the screen under it,
//! so no button knows what else is on screen while it is built. [`Leads`]
//! therefore decides from the frame before: a frame collects the leads
//! that asked, and the next one grants the strongest of them. Within a
//! frame the first button of the granted lead takes it, so no frame ever
//! shows two primary buttons; the frame in which the strongest lead
//! changes (a dialog opens) draws its newcomer as secondary and asks to be
//! drawn again.

use bardo_domain::{Niche, NicheSeeds};

use crate::{ExportBlock, ExportTarget, NicheRow, Text, UploadBlock, UploadReview, UploadState};

/// What a button is for. The screen says it and a style only draws it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Rank {
    /// The screen's one primary action: the accent fill.
    Primary,
    /// An ordinary action.
    Secondary,
    /// An action that stays out of the way: text only.
    Quiet,
    /// An action that destroys something.
    Danger,
}

/// Where a screen's primary action may come from, strongest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Lead {
    /// The screen's create action, in its header (*New video*).
    Create,
    /// The stage's next step, in its toolbar (*Draw the scenes*), or the
    /// featured video's on the Overview.
    NextStep,
    /// The pending decision of the picked item (*Use new*), and a form's
    /// *Save* while the form has changes.
    Decision,
    /// The action of an open dialog. Nothing behind a dialog is primary.
    Dialog,
}

impl Lead {
    /// Every lead, weakest first.
    pub const ALL: [Lead; 4] = [Lead::Create, Lead::NextStep, Lead::Decision, Lead::Dialog];

    /// A stable name for reports (the showcase walk's).
    pub fn code(self) -> &'static str {
        match self {
            Lead::Create => "create",
            Lead::NextStep => "next-step",
            Lead::Decision => "decision",
            Lead::Dialog => "dialog",
        }
    }
}

/// Who leads a window, frame by frame. `K` names a button (its element
/// id), so a button built twice in a frame (measured, then drawn) gets
/// the same answer both times.
#[derive(Debug, Clone, Default)]
pub struct Leads<K> {
    /// The lead that may be primary in this frame: the strongest of the
    /// frame before.
    granted: Option<Lead>,
    /// The button that took the granted lead in this frame.
    holder: Option<K>,
    /// The strongest lead that asked in this frame.
    strongest: Option<Lead>,
    /// Buttons of the granted lead that asked after its holder.
    contested: usize,
}

impl<K: PartialEq> Leads<K> {
    pub fn new() -> Self {
        Self {
            granted: None,
            holder: None,
            strongest: None,
            contested: 0,
        }
    }

    /// Starts a frame: the strongest lead of the frame that ended is the
    /// one this frame grants.
    pub fn begin_frame(&mut self) {
        self.granted = self.strongest.take();
        self.holder = None;
        self.contested = 0;
    }

    /// The rank of the button `key`, which may lead as `lead`: primary for
    /// the first button of the granted lead, secondary otherwise.
    pub fn claim(&mut self, lead: Lead, key: K) -> Rank {
        self.strongest = self.strongest.max(Some(lead));
        if self.granted != Some(lead) {
            return Rank::Secondary;
        }
        match &self.holder {
            None => {
                self.holder = Some(key);
                Rank::Primary
            }
            Some(holder) if *holder == key => Rank::Primary,
            Some(_) => {
                self.contested += 1;
                Rank::Secondary
            }
        }
    }

    /// Whether the frame just drawn has to be drawn again: its strongest
    /// lead is not the one it granted.
    pub fn unsettled(&self) -> bool {
        self.strongest != self.granted
    }

    /// The lead granted in this frame, once a button took it.
    pub fn leading(&self) -> Option<Lead> {
        self.holder.as_ref().and(self.granted)
    }

    /// The button that took the granted lead in this frame.
    pub fn holder(&self) -> Option<&K> {
        self.holder.as_ref()
    }

    /// How many buttons asked for the granted lead after it was taken: a
    /// screen that names two actions of the same lead. They are drawn
    /// secondary; the showcase walk reports them.
    pub fn contested(&self) -> usize {
        self.contested
    }
}

/// What leads *Research* once something was researched (#968).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResearchLead {
    /// *Run research*.
    Run,
    /// *Suggest ideas* on the niche of the row at this place.
    Ideas(usize),
}

impl ResearchLead {
    /// With the numbers of every niche of `typed` on screen and recent,
    /// running the research again would bring nothing: the best niche's
    /// ideas come next. A niche typed since, numbers that are old or of
    /// any length (a run never reuses those), or no niche with a score to
    /// go by leave the run in the lead.
    pub fn of<S: AsRef<str>>(rows: &[NicheRow], typed: &[S]) -> Self {
        let recent = |niche: &Niche| {
            rows.iter().any(|row| {
                row.niche == *niche
                    && (row.result.as_ref())
                        .is_some_and(|result| result.fresh && result.format.is_some())
            })
        };
        let measured =
            NicheSeeds::parse(typed).is_ok_and(|seeds| seeds.niches().iter().all(recent));
        // The rows are ranked: the first with a score is the best.
        let scored =
            |row: &NicheRow| (row.result.as_ref()).is_some_and(|result| result.scores.is_some());
        match rows.iter().position(scored) {
            Some(best) if measured => Self::Ideas(best),
            _ => Self::Run,
        }
    }
}

/// What leads the bar over a dossier's entries (#969).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntriesLead {
    /// *Confirm all waiting*: nothing reads an entry that waits.
    ConfirmAll,
    /// *Add an entry*.
    Add,
}

impl EntriesLead {
    /// With `waiting` entries to confirm, those come first; when none of
    /// them is `ready` to be confirmed with the others (a number or a
    /// serious note to look at), each is decided on its row and nothing
    /// leads here. With the form of an entry open, its *Save* leads; a
    /// `full` dossier takes no other entry.
    pub fn of(waiting: usize, ready: usize, form_open: bool, full: bool) -> Option<Self> {
        if form_open {
            None
        } else if waiting > 0 {
            (ready > 0).then_some(Self::ConfirmAll)
        } else {
            (!full).then_some(Self::Add)
        }
    }
}

/// The next step of one network's post, which leads *Publish* (#984).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PostStep {
    /// *Open Render*: there is no file to post, or not of the video as it is.
    Render(NoFile),
    /// A render has the file to write, or holds every export of the video.
    Wait,
    /// Its texts keep it, for this reason: they are written or put right.
    Texts(ExportBlock),
    /// *Review upload*.
    Review,
    /// *Export*, for the user to post by hand.
    Export(ByHand),
    /// The field for the link of the post made of the export.
    Link,
    /// *Show in folder*: exported, with no account to link a post to.
    Folder,
    /// What the state of the upload offers.
    Upload,
    /// *Open*: it is posted.
    Open,
}

/// Why a network has no file to post.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoFile {
    Never,
    Gone,
    Outdated,
}

/// Why a network's file is posted by hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ByHand {
    /// Bardo does not upload to it.
    NoUpload,
    /// No account stands behind the network.
    NoAccount,
    /// Its account is not connected.
    NotConnected,
    /// The network refused its account's sign-in.
    ReconnectNeeded,
    /// Something else keeps the upload.
    Held(UploadBlock),
}

impl PostStep {
    /// The step of `target`, with its upload's review where Bardo uploads
    /// to the network, and the state of the upload it was posted with.
    /// `rendering`: a render of the video runs, which every export waits
    /// for.
    ///
    /// An export as things are now comes before the file: it was made to be
    /// posted, whatever became of the file since.
    pub fn of(
        target: &ExportTarget,
        review: Option<&UploadReview>,
        state: Option<&UploadState>,
        rendering: bool,
    ) -> Self {
        match (state, &target.posted) {
            // Nothing brings this one back: the post starts over.
            (
                Some(UploadState::Failed {
                    retryable: false, ..
                }),
                _,
            ) => {}
            (Some(UploadState::Published | UploadState::Restricted), _) | (None, Some(_)) => {
                return Self::Open;
            }
            (Some(_), _) => return Self::Upload,
            (None, None) if target.last_current => {
                return if target.file_only {
                    Self::Folder
                } else {
                    Self::Link
                };
            }
            (None, None) => {}
        }
        if target.rendering {
            return Self::Wait;
        }
        match target.block() {
            Some(ExportBlock::NoRender) => return Self::Render(NoFile::Never),
            Some(ExportBlock::FileGone) => return Self::Render(NoFile::Gone),
            _ if target.render_outdated() => return Self::Render(NoFile::Outdated),
            Some(ExportBlock::Rendering) => return Self::Wait,
            Some(block) => return Self::Texts(block),
            None if rendering => return Self::Wait,
            None => {}
        }
        // An account on a network Bardo does not upload to changes nothing.
        if target.file_only && target.network.signs_in() {
            return Self::Export(ByHand::NoAccount);
        }
        match review.map(UploadReview::block) {
            None | Some(Some(UploadBlock::NotOffered)) => Self::Export(ByHand::NoUpload),
            Some(None) => Self::Review,
            Some(Some(UploadBlock::NotConnected)) => Self::Export(ByHand::NotConnected),
            Some(Some(UploadBlock::ReconnectNeeded)) => Self::Export(ByHand::ReconnectNeeded),
            Some(Some(block)) => Self::Export(ByHand::Held(block)),
        }
    }

    /// Where the post stands, in one line; it may name the `{network}` and
    /// `{when}` the file was exported. `None` where the post's own state
    /// says it.
    pub fn says(self) -> Option<Text> {
        Some(match self {
            Self::Render(NoFile::Never) => Text::PostNextRender,
            Self::Render(NoFile::Gone) => Text::ExportFileGoneHint,
            Self::Render(NoFile::Outdated) => Text::PostNextRenderAgain,
            Self::Wait => Text::PostNextWait,
            Self::Texts(ExportBlock::Problems) => Text::PostNextFix,
            Self::Texts(ExportBlock::Credits) => Text::UploadBlocked(UploadBlock::Credits),
            Self::Texts(_) => Text::PostNextWrite,
            Self::Review => Text::PostNextReview,
            Self::Export(ByHand::NoUpload) => Text::PostNextExport,
            Self::Export(ByHand::NoAccount) => Text::PostNextExportFile,
            Self::Export(ByHand::NotConnected) => Text::PostNextExportOrConnect,
            Self::Export(ByHand::ReconnectNeeded) => Text::PostNextExportOrReconnect,
            Self::Export(ByHand::Held(block)) => Text::UploadBlocked(block),
            Self::Link => Text::PostNextLink,
            Self::Folder => Text::PostNextFolder,
            Self::Upload | Self::Open => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use bardo_domain::{NicheScores, NicheStatistics, Score, VideoFormat};

    use super::*;
    use crate::NicheResult;

    #[test]
    fn ideas_lead_once_every_niche_typed_has_recent_numbers() {
        let score = Score::new;
        let row = |niche: &str, fresh: Option<bool>, scored: bool| NicheRow {
            niche: Niche::new(niche).unwrap(),
            result: fresh.map(|fresh| NicheResult {
                format: Some(VideoFormat::Short),
                fetched_at: SystemTime::UNIX_EPOCH,
                statistics: NicheStatistics::default(),
                scores: scored.then(|| NicheScores {
                    competition: score(40),
                    trend: score(60),
                }),
                fresh,
            }),
        };
        let recent = [
            row("space", Some(true), true),
            row("deep sea", Some(true), true),
        ];
        assert_eq!(
            ResearchLead::of(&recent, &["space", "deep sea"]),
            ResearchLead::Ideas(0)
        );
        // One taken off the list leaves nothing to run.
        assert_eq!(
            ResearchLead::of(&recent, &["deep sea", ""]),
            ResearchLead::Ideas(0)
        );
        assert_eq!(
            ResearchLead::of(&recent, &["space", "caves"]),
            ResearchLead::Run
        );
        assert_eq!(ResearchLead::of(&recent, &[""]), ResearchLead::Run);
        let old = [recent[0].clone(), row("deep sea", Some(false), true)];
        assert_eq!(
            ResearchLead::of(&old, &["space", "deep sea"]),
            ResearchLead::Run
        );
        let new = [recent[0].clone(), row("deep sea", None, false)];
        assert_eq!(
            ResearchLead::of(&new, &["space", "deep sea"]),
            ResearchLead::Run
        );
        // Numbers of any length are never reused: a run would fetch.
        let mut any_length = recent.clone();
        for row in &mut any_length {
            row.result.as_mut().unwrap().format = None;
        }
        assert_eq!(
            ResearchLead::of(&any_length, &["space", "deep sea"]),
            ResearchLead::Run
        );
        let nothing_found = [row("space", Some(true), false)];
        assert_eq!(
            ResearchLead::of(&nothing_found, &["space"]),
            ResearchLead::Run
        );
    }

    #[test]
    fn what_waits_leads_a_dossiers_entries() {
        assert_eq!(
            EntriesLead::of(2, 1, false, false),
            Some(EntriesLead::ConfirmAll)
        );
        assert_eq!(
            EntriesLead::of(1, 1, false, true),
            Some(EntriesLead::ConfirmAll)
        );
        assert_eq!(EntriesLead::of(2, 0, false, false), None);
        assert_eq!(EntriesLead::of(0, 0, false, false), Some(EntriesLead::Add));
        assert_eq!(EntriesLead::of(0, 0, false, true), None);
        assert_eq!(EntriesLead::of(2, 2, true, false), None);
        assert_eq!(EntriesLead::of(0, 0, true, false), None);
    }

    /// Draws `frame` (the buttons that ask, in drawing order) and gives
    /// each one's rank.
    fn draw(leads: &mut Leads<&'static str>, frame: &[(Lead, &'static str)]) -> Vec<Rank> {
        leads.begin_frame();
        frame
            .iter()
            .map(|(lead, key)| leads.claim(*lead, key))
            .collect()
    }

    /// Draws `frame` until it settles, and gives the ranks it settled on.
    fn settle(leads: &mut Leads<&'static str>, frame: &[(Lead, &'static str)]) -> Vec<Rank> {
        let mut ranks = draw(leads, frame);
        let mut frames = 1;
        while leads.unsettled() {
            ranks = draw(leads, frame);
            frames += 1;
            assert!(frames <= 3, "a frame settles in two draws");
        }
        ranks
    }

    fn primaries(ranks: &[Rank]) -> usize {
        ranks.iter().filter(|rank| **rank == Rank::Primary).count()
    }

    #[test]
    fn the_strongest_lead_on_screen_is_the_primary_action() {
        let mut leads = Leads::new();
        let screen = [
            (Lead::Create, "new-video"),
            (Lead::NextStep, "draw-scenes"),
            (Lead::Decision, "use-new"),
        ];
        assert_eq!(
            settle(&mut leads, &screen),
            [Rank::Secondary, Rank::Secondary, Rank::Primary]
        );
        assert_eq!(leads.leading(), Some(Lead::Decision));

        // Without a pending decision the stage's next step leads, and
        // without one the create action.
        assert_eq!(
            settle(&mut leads, &screen[..2]),
            [Rank::Secondary, Rank::Primary]
        );
        assert_eq!(settle(&mut leads, &screen[..1]), [Rank::Primary]);
        assert_eq!(settle(&mut leads, &[]), []);
        assert_eq!(leads.leading(), None);
    }

    #[test]
    fn nothing_behind_a_dialog_is_primary() {
        let mut leads = Leads::new();
        let screen = [(Lead::NextStep, "render"), (Lead::Decision, "save")];
        settle(&mut leads, &screen);
        let with_dialog = [screen[0], screen[1], (Lead::Dialog, "confirm")];
        assert_eq!(
            settle(&mut leads, &with_dialog),
            [Rank::Secondary, Rank::Secondary, Rank::Primary]
        );
    }

    #[test]
    fn no_frame_shows_two_primary_actions_while_the_lead_changes() {
        let mut leads = Leads::new();
        let screen = [(Lead::NextStep, "render")];
        settle(&mut leads, &screen);
        // The frame the dialog opens in still grants the next step.
        let with_dialog = [screen[0], (Lead::Dialog, "confirm")];
        let opening = draw(&mut leads, &with_dialog);
        assert_eq!(opening, [Rank::Primary, Rank::Secondary]);
        assert!(leads.unsettled());
        assert_eq!(
            draw(&mut leads, &with_dialog),
            [Rank::Secondary, Rank::Primary]
        );
        assert!(!leads.unsettled());
        // And the frame it closes in grants nothing behind it yet.
        let closing = draw(&mut leads, &screen);
        assert_eq!(primaries(&closing), 0);
        assert!(leads.unsettled());
        assert_eq!(draw(&mut leads, &screen), [Rank::Primary]);
    }

    #[test]
    fn two_actions_of_one_lead_give_one_primary_and_are_counted() {
        let mut leads = Leads::new();
        let cards = [
            (Lead::Decision, "approve-0"),
            (Lead::Decision, "approve-1"),
            (Lead::Decision, "approve-2"),
        ];
        assert_eq!(
            settle(&mut leads, &cards),
            [Rank::Primary, Rank::Secondary, Rank::Secondary]
        );
        assert_eq!(leads.contested(), 2);
    }

    #[test]
    fn a_button_built_twice_in_a_frame_keeps_its_rank() {
        let mut leads = Leads::new();
        let measured_then_drawn = [(Lead::Create, "new"), (Lead::Create, "new")];
        assert_eq!(
            settle(&mut leads, &measured_then_drawn),
            [Rank::Primary, Rank::Primary]
        );
        assert_eq!(leads.contested(), 0);
    }

    #[test]
    fn leads_order_from_the_create_action_up_to_the_dialog() {
        let mut sorted = Lead::ALL;
        sorted.sort();
        assert_eq!(sorted, Lead::ALL);
        assert!(Lead::Dialog > Lead::Decision);
        assert!(Lead::Decision > Lead::NextStep);
        assert!(Lead::NextStep > Lead::Create);
    }
}
