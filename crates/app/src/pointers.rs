//! Pointers (issue #419, docs/spec/ask-bardo.md, "Pointers"): a
//! `bardo:show/<place>#<anchor>` link, or later a help answer's *Show me*,
//! opens a place and lights one of its anchors with the tours' spotlight
//! and ring, beside a card with a text and *Got it*.
//!
//! Unlike a tour, a pointer does not hold the screen: the first click
//! anywhere in the window, or Esc, closes it, and a click on the lit
//! control does what the control does. It is kept here, beside the tour
//! run, so a screen that shows a tab for a tour step does the same for a
//! pointer ([`Bardo::lit_anchor`]). An anchor not on screen falls back as
//! the tour step that lights it does, and a pointer never starts while a
//! tour runs; starting a tour closes it.
//!
//! A place that cannot be used now (no project open, no video open) is
//! not opened: the card says why, from the place catalog, and offers a
//! pointer to where that is fixed (the project switcher, Videos) and, for
//! a project's entry, the same control on the Global library's tab.
//!
//! A help answer's *Show me* (#422) starts a pointer too: its card holds
//! the step's text and *Back to the answer*. A step whose pointer names a
//! place and no anchor opens the place and lights nothing.

use bardo_domain::HelpConversationId;

use crate::help::HelpPointer;
use crate::place_catalog::CatalogPlace;
use crate::{
    Bardo, Destination, GuidePlace, PlaceBlock, PlaceState, Side, Spot, Text, TourAnchor,
    WhenMissing,
};

/// Where a pointer goes and what it lights.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PointerTarget {
    pub place: CatalogPlace,
    pub anchor: TourAnchor,
}

impl PointerTarget {
    /// `place` and `anchor`, when the anchor is one of the place's in the
    /// catalog.
    pub fn new(place: CatalogPlace, anchor: TourAnchor) -> Option<Self> {
        place
            .anchors()
            .iter()
            .any(|known| known.anchor == anchor)
            .then_some(Self { place, anchor })
    }

    /// The target `place#anchor` names (as `bardo:show/` writes it), when
    /// both exist and the anchor is the place's. A control that moved to
    /// Settings › Checks (#878) is found there from its old place too.
    pub fn parse(target: &str) -> Option<Self> {
        let (place, anchor) = target.split_once('#')?;
        let place = match (place, anchor) {
            ("settings/dossier", "settings-excerpts" | "settings-variety" | "settings-pacing") => {
                "settings/checks"
            }
            // Who does the work, and the language with the help, became
            // places of their own (#906).
            (
                "settings/keys",
                "decision-engine"
                | "analysis-limit"
                | "claude-route"
                | "google-route"
                | "openai-route"
                | "text-provider"
                | "ai-checks"
                | "scene-writing"
                | "picture-check-model"
                | "research-provider"
                | "picture-model"
                | "models-per-video"
                | "transcription-provider"
                | "narration-model"
                | "video-analysis-provider",
            ) => "settings/work",
            (
                "settings/appearance",
                "appearance-language" | "appearance-help-model" | "appearance-tours",
            ) => "settings/language",
            _ => place,
        };
        let place = CatalogPlace::parse(place)?;
        let anchor = place.anchor(anchor)?.anchor;
        Some(Self { place, anchor })
    }

    /// `place#anchor`, as `bardo:show/` writes it.
    pub fn code(self) -> String {
        format!("{}#{}", self.place.code(), self.anchor.code())
    }

    /// The project switcher in the title bar.
    pub fn switcher() -> Self {
        Self {
            place: CatalogPlace::EveryScreen,
            anchor: TourAnchor::Control(crate::Control::OpenProject),
        }
    }
}

/// What a blocked pointer's card offers instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PointerOffer {
    /// The button's label: *Show the project switcher*, *Show where to open a video*,
    /// *Show it in Global library › …*.
    pub kind: OfferKind,
    pub target: PointerTarget,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OfferKind {
    /// Open or create a project.
    Switcher,
    /// Open a video.
    Videos,
    /// The same control where the item lives with no project open.
    Instead,
}

/// The pointer's card, as the window shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PointerView {
    pub place: CatalogPlace,
    /// What it lights; `None` for an answer's step that names only a
    /// place.
    pub anchor: Option<TourAnchor>,
    /// The anchor's name: the title of the tour step that lights it, or a
    /// pointer-only anchor's own. `None` when there is no anchor: the
    /// card is titled with the place's name.
    pub title: Option<Text>,
    /// What the control does, or why the place cannot be used now. An
    /// answer's step shows its own text instead
    /// ([`Bardo::pointer_step`]) unless the place cannot be used.
    pub body: Text,
    pub side: Side,
    /// Why the place was not opened; the anchor is not lit then.
    pub blocked: Option<PlaceBlock>,
    pub offers: [Option<PointerOffer>; 2],
    /// The conversation the step came from: the card offers *Back to the
    /// answer*.
    pub answer: Option<HelpConversationId>,
}

/// What the window does after [`Bardo::show_pointer`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerMove {
    /// Open the place, then light the anchor.
    Open(GuidePlace),
    /// Nothing to open: the anchor is on every screen, or the place cannot
    /// be used now and the card says why.
    Stay,
}

/// Why a pointer cannot start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PointerError {
    /// A tour holds the screen: a pointer never starts over one.
    #[error("a tour is running")]
    TourRunning,
    /// The missed posts list comes first, as it does for tours.
    #[error("the missed posts list is open")]
    MissedPostsOpen,
}

/// An answer's step a pointer came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PointerStep {
    conversation: HelpConversationId,
    /// Plain text with `**bold**` names.
    text: String,
}

/// A pointer on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PointerRun {
    place: CatalogPlace,
    anchor: Option<TourAnchor>,
    blocked: Option<PlaceBlock>,
    answer: Option<HelpConversationId>,
}

impl PointerRun {
    fn view(self) -> PointerView {
        let step = self
            .anchor
            .and_then(|anchor| self.place.step_lighting(anchor));
        let title = self.anchor.map(|anchor| {
            self.place
                .anchor(&anchor.code())
                .map_or(Text::PlaceEveryScreen, |anchor| anchor.name)
        });
        let body = match (self.blocked, step) {
            (Some(block), _) => block.message(),
            (None, Some((tour, step))) => Text::TourStepBody(tour.id, step.key),
            (None, None) => match self.anchor {
                Some(TourAnchor::Control(control)) => Text::PointerAnchorBody(control),
                _ => Text::PlaceEveryScreen,
            },
        };
        PointerView {
            place: self.place,
            anchor: self.anchor,
            title,
            body,
            side: step.map_or(Side::Open, |(_, step)| step.side),
            blocked: self.blocked,
            offers: self
                .blocked
                .map_or([None, None], |block| offers(self.place, self.anchor, block)),
            answer: self.answer,
        }
    }

    /// What lights up, given the anchors on screen. A blocked pointer lights
    /// nothing; a missing anchor falls back as its tour step does, and a
    /// step that would be passed over shows the card in the middle.
    fn spot(self, on_screen: impl Fn(TourAnchor) -> bool) -> Spot {
        let Some(anchor) = self.anchor.filter(|_| self.blocked.is_none()) else {
            return Spot::Center;
        };
        if on_screen(anchor) {
            return Spot::Lit(anchor);
        }
        let when_missing = self
            .place
            .step_lighting(anchor)
            .map_or(WhenMissing::Center, |(_, step)| step.when_missing);
        match when_missing {
            WhenMissing::LightPart(part) | WhenMissing::LightOrSkip(part) if on_screen(part) => {
                Spot::Lit(part)
            }
            WhenMissing::LightPart(_)
            | WhenMissing::LightOrSkip(_)
            | WhenMissing::Center
            | WhenMissing::Skip => Spot::Center,
        }
    }
}

/// Where a blocked pointer sends the user instead.
fn offers(
    place: CatalogPlace,
    anchor: Option<TourAnchor>,
    block: PlaceBlock,
) -> [Option<PointerOffer>; 2] {
    let fix = match block {
        PlaceBlock::NoProject => Some(PointerOffer {
            kind: OfferKind::Switcher,
            target: PointerTarget::switcher(),
        }),
        PlaceBlock::NoVideo => {
            let videos = CatalogPlace::At(GuidePlace::Screen(Destination::Videos));
            // The menu that opens a video, on Videos.
            let switcher = TourAnchor::Control(crate::Control::ProjectSwitcher);
            PointerTarget::new(videos, switcher).map(|target| PointerOffer {
                kind: OfferKind::Videos,
                target,
            })
        }
    };
    let instead = place
        .instead()
        .zip(anchor)
        .and_then(|(place, anchor)| PointerTarget::new(place, anchor))
        .map(|target| PointerOffer {
            kind: OfferKind::Instead,
            target,
        });
    [fix, instead]
}

impl Bardo {
    /// Starts a pointer at `target`, checked against `state`: the window
    /// opens the place it returns, and the card shows. A place that cannot
    /// be used now is not opened; the card says why and what to do.
    /// A pointer already on screen is replaced; the cards over the screen
    /// (the new release's notes, a video's settings popup) close, as they
    /// do for a tour.
    pub fn show_pointer(
        &mut self,
        target: PointerTarget,
        state: PlaceState,
        missed_posts_open: bool,
    ) -> Result<PointerMove, PointerError> {
        if self.tours.running() {
            return Err(PointerError::TourRunning);
        }
        if missed_posts_open {
            return Err(PointerError::MissedPostsOpen);
        }
        Ok(self.start_pointer(target.place, Some(target.anchor), None, state))
    }

    /// An answer's *Show me* (#422): the pointer of `step`, its card
    /// holding the step's text and *Back to the answer*. A step that names
    /// a place and no anchor opens the place and lights nothing.
    pub fn show_help_step(
        &mut self,
        pointer: HelpPointer,
        text: &str,
        conversation: HelpConversationId,
        state: PlaceState,
        missed_posts_open: bool,
    ) -> Result<PointerMove, PointerError> {
        if self.tours.running() {
            return Err(PointerError::TourRunning);
        }
        if missed_posts_open {
            return Err(PointerError::MissedPostsOpen);
        }
        let moved = self.start_pointer(pointer.place, pointer.anchor, Some(conversation), state);
        self.tours.pointer_step = Some(PointerStep {
            conversation,
            text: text.to_owned(),
        });
        Ok(moved)
    }

    fn start_pointer(
        &mut self,
        place: CatalogPlace,
        anchor: Option<TourAnchor>,
        answer: Option<HelpConversationId>,
        state: PlaceState,
    ) -> PointerMove {
        let mut blocked = place.availability(state).err();
        self.close_update_notes();
        self.close_video_settings();
        // Showing the steps of the first use brings back the ones skipped.
        // They need no project: the first channel starts it.
        if anchor == Some(TourAnchor::Control(crate::Control::OverviewFirstSteps)) {
            if let Err(error) = self.skip_first_steps(false) {
                tracing::warn!(%error, "the first steps could not be brought back");
            }
            if matches!(self.first_steps(), Ok(Some(_))) {
                blocked = None;
            }
        }
        self.tours.pointer = Some(PointerRun {
            place,
            anchor,
            blocked,
            answer,
        });
        self.tours.pointer_step = None;
        match (blocked, place) {
            (None, CatalogPlace::At(place)) => PointerMove::Open(place),
            (Some(_), _) | (None, CatalogPlace::EveryScreen) => PointerMove::Stay,
        }
    }

    /// The text of the answer's step the pointer on screen came from.
    pub fn pointer_step(&self) -> Option<&str> {
        let run = self.tours.pointer?;
        self.tours
            .pointer_step
            .as_ref()
            .filter(|step| run.answer == Some(step.conversation))
            .map(|step| step.text.as_str())
    }

    /// The pointer's card, while one shows.
    pub fn pointer(&self) -> Option<PointerView> {
        self.tours.pointer.map(PointerRun::view)
    }

    /// What the pointer lights, given the anchors on screen.
    pub fn pointer_spot(&self, on_screen: impl Fn(TourAnchor) -> bool) -> Option<Spot> {
        self.tours.pointer.map(|run| run.spot(on_screen))
    }

    /// *Got it*, Esc or a click anywhere: the pointer goes. Nothing else
    /// changes.
    pub fn close_pointer(&mut self) {
        self.tours.pointer = None;
        self.tours.pointer_step = None;
    }

    /// The anchor lit for the user now, by the tour's step or the pointer:
    /// a screen showing a tab or a part for it shows it for either.
    pub fn lit_anchor(&self) -> Option<TourAnchor> {
        match self.tour_step(false) {
            Some(step) => step.anchor,
            None => self
                .tours
                .pointer
                .filter(|run| run.blocked.is_none())
                .and_then(|run| run.anchor),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use bardo_domain::TourId;
    use bardo_storage::Database;

    use super::*;
    use crate::{Control, LibraryTab, Repositories, Stage, testing};

    const NOTHING_OPEN: PlaceState = PlaceState {
        project_open: false,
        video_open: false,
    };
    const PROJECT_OPEN: PlaceState = PlaceState {
        project_open: true,
        video_open: false,
    };

    fn start() -> Bardo {
        let db = Arc::new(Database::open_in_memory().unwrap());
        let repositories =
            Repositories::shared(db, Arc::new(bardo_storage::MemorySecretStore::default()));
        Bardo::start(repositories, testing::providers(), Some("en-US")).unwrap()
    }

    fn target(code: &str) -> PointerTarget {
        PointerTarget::parse(code).unwrap_or_else(|| panic!("no target {code}"))
    }

    fn new_product() -> PointerTarget {
        target("products#new-product")
    }

    #[test]
    fn a_target_names_a_place_and_one_of_its_anchors() {
        let pointer = new_product();
        assert_eq!(
            pointer.place,
            CatalogPlace::At(GuidePlace::Screen(Destination::Products))
        );
        assert_eq!(pointer.anchor, TourAnchor::Control(Control::NewProduct));
        assert_eq!(pointer.code(), "products#new-product");
        assert_eq!(target("app#open-project"), PointerTarget::switcher());
        for broken in [
            "products",
            "products#",
            "#new-product",
            "kitchen#new-product",
            "products#nowhere",
            // An anchor of another place.
            "costs#new-product",
            "guide#header",
        ] {
            assert_eq!(PointerTarget::parse(broken), None, "{broken}");
        }
    }

    /// Help answers keep the pointers they were written with.
    #[test]
    fn a_pointer_to_a_check_that_was_in_the_dossier_tab_lands_on_checks() {
        for anchor in ["settings-excerpts", "settings-variety", "settings-pacing"] {
            let moved = target(&format!("settings/dossier#{anchor}"));
            assert_eq!(moved.code(), format!("settings/checks#{anchor}"));
        }
        assert_eq!(
            target("settings/checks#settings-reuse").anchor,
            TourAnchor::Control(Control::SettingsReuse)
        );
        // What stayed is where it was.
        assert_eq!(
            target("settings/dossier#settings-licences").code(),
            "settings/dossier#settings-licences"
        );
    }

    #[test]
    fn a_pointer_opens_its_place_and_lights_its_anchor() {
        let mut app = start();
        let moved = app.show_pointer(new_product(), PROJECT_OPEN, false);
        assert_eq!(
            moved,
            Ok(PointerMove::Open(GuidePlace::Screen(Destination::Products)))
        );
        let view = app.pointer().unwrap();
        assert_eq!(
            view.title,
            Some(Text::PointerAnchorName(Control::NewProduct))
        );
        assert_eq!(view.body, Text::PointerAnchorBody(Control::NewProduct));
        assert_eq!(view.blocked, None);
        assert_eq!(view.offers, [None, None]);
        let anchor = TourAnchor::Control(Control::NewProduct);
        assert_eq!(app.pointer_spot(|_| true), Some(Spot::Lit(anchor)));
        assert_eq!(app.lit_anchor(), Some(anchor));
    }

    #[test]
    fn a_pointer_to_every_screen_opens_nothing() {
        let mut app = start();
        let moved = app.show_pointer(PointerTarget::switcher(), NOTHING_OPEN, false);
        assert_eq!(moved, Ok(PointerMove::Stay));
        let view = app.pointer().unwrap();
        assert_eq!(view.blocked, None);
        // Named and explained by the welcome tour's step.
        assert_eq!(
            view.title,
            Some(Text::TourStepTitle(TourId::Welcome, "projects"))
        );
        assert_eq!(view.body, Text::TourStepBody(TourId::Welcome, "projects"));
    }

    #[test]
    fn a_pointer_does_not_hold_the_screen_and_closes_on_the_next_click() {
        let mut app = start();
        app.show_pointer(new_product(), PROJECT_OPEN, false)
            .unwrap();
        // Not a tour: nothing waits for Next, nothing is recorded, and
        // Shift+F1 or a screen's tour may start over it.
        assert_eq!(app.tour_step(false), None);
        assert_eq!(app.resumable_tour(), None);
        app.close_pointer();
        assert_eq!(app.pointer(), None);
        assert_eq!(app.pointer_spot(|_| true), None);
        assert_eq!(app.lit_anchor(), None);
    }

    #[test]
    fn a_missing_anchor_falls_back_as_its_tour_step_does() {
        let mut app = start();
        // The Costs tour lights a tab's figure, else the page.
        let costs = CatalogPlace::At(GuidePlace::Screen(Destination::Costs));
        let (anchor, part) = costs
            .anchors()
            .into_iter()
            .find_map(|anchor| match costs.step_lighting(anchor.anchor) {
                Some((_, step)) => match step.when_missing {
                    WhenMissing::LightPart(part) => Some((anchor.anchor, part)),
                    _ => None,
                },
                None => None,
            })
            .expect("a Costs step that lights its part when missing");
        let pointer = PointerTarget::new(costs, anchor).unwrap();
        app.show_pointer(pointer, NOTHING_OPEN, false).unwrap();
        assert_eq!(
            app.pointer_spot(|drawn| drawn == part),
            Some(Spot::Lit(part))
        );
        assert_eq!(app.pointer_spot(|_| false), Some(Spot::Center));
        // A pointer-only anchor has no step: the card shows in the middle.
        app.show_pointer(new_product(), PROJECT_OPEN, false)
            .unwrap();
        assert_eq!(app.pointer_spot(|_| false), Some(Spot::Center));
    }

    #[test]
    fn a_step_that_a_tour_passes_over_shows_the_pointer_in_the_middle() {
        let mut app = start();
        let place = CatalogPlace::all()
            .into_iter()
            .find_map(|place| {
                place.anchors().into_iter().find_map(|anchor| {
                    let (_, step) = place.step_lighting(anchor.anchor)?;
                    (step.when_missing == WhenMissing::Skip)
                        .then(|| PointerTarget::new(place, anchor.anchor).unwrap())
                })
            })
            .expect("a step that is passed over when missing");
        let state = PlaceState {
            project_open: true,
            video_open: true,
        };
        app.show_pointer(place, state, false).unwrap();
        assert_eq!(app.pointer_spot(|_| false), Some(Spot::Center));
    }

    #[test]
    fn a_pointer_never_starts_during_a_tour_and_a_tour_closes_it() {
        let mut app = start();
        app.start_tour(TourId::Welcome, Destination::Overview, false)
            .unwrap();
        assert_eq!(
            app.show_pointer(new_product(), PROJECT_OPEN, false),
            Err(PointerError::TourRunning)
        );
        assert_eq!(app.pointer(), None);
        app.tour_close();
        app.show_pointer(new_product(), PROJECT_OPEN, false)
            .unwrap();
        app.start_tour(TourId::Welcome, Destination::Overview, false)
            .unwrap();
        assert_eq!(app.pointer(), None, "the tour took over");
        // The tour's step is what is lit.
        assert_eq!(
            app.lit_anchor(),
            app.tour_step(false).and_then(|step| step.anchor)
        );
    }

    #[test]
    fn the_missed_posts_list_comes_first() {
        let mut app = start();
        assert_eq!(
            app.show_pointer(new_product(), PROJECT_OPEN, true),
            Err(PointerError::MissedPostsOpen)
        );
        assert_eq!(app.pointer(), None);
    }

    #[test]
    fn with_no_project_open_new_product_says_why_and_offers_the_switcher() {
        let mut app = start();
        let moved = app.show_pointer(new_product(), NOTHING_OPEN, false);
        assert_eq!(moved, Ok(PointerMove::Stay), "no empty screen opens");
        let view = app.pointer().unwrap();
        assert_eq!(view.blocked, Some(PlaceBlock::NoProject));
        assert_eq!(view.body, Text::PlaceNeedsProject);
        assert_eq!(app.pointer_spot(|_| true), Some(Spot::Center));
        assert_eq!(app.lit_anchor(), None, "no screen shows a tab for it");
        let [fix, instead] = view.offers;
        assert_eq!(
            fix,
            Some(PointerOffer {
                kind: OfferKind::Switcher,
                target: PointerTarget::switcher(),
            })
        );
        let library = CatalogPlace::At(GuidePlace::Library(LibraryTab::Products));
        assert_eq!(
            instead.map(|offer| offer.target),
            PointerTarget::new(library, TourAnchor::Control(Control::NewProduct))
        );
        // Following the offer lights the switcher, wherever the user is.
        let moved = app.show_pointer(fix.unwrap().target, NOTHING_OPEN, false);
        assert_eq!(moved, Ok(PointerMove::Stay));
        let switcher = TourAnchor::Control(Control::OpenProject);
        assert_eq!(app.pointer_spot(|_| true), Some(Spot::Lit(switcher)));
        // The global library's tab needs no project.
        let moved = app.show_pointer(instead.unwrap().target, NOTHING_OPEN, false);
        assert_eq!(
            moved,
            Ok(PointerMove::Open(GuidePlace::Library(LibraryTab::Products)))
        );
    }

    #[test]
    fn with_no_video_open_a_stage_says_why_and_offers_videos() {
        let mut app = start();
        let script = CatalogPlace::At(GuidePlace::Stage(Stage::Script));
        let anchor = script.anchors()[0].anchor;
        let pointer = PointerTarget::new(script, anchor).unwrap();
        assert_eq!(
            app.show_pointer(pointer, PROJECT_OPEN, false),
            Ok(PointerMove::Stay)
        );
        let view = app.pointer().unwrap();
        assert_eq!(view.blocked, Some(PlaceBlock::NoVideo));
        assert_eq!(view.body, Text::PlaceNeedsVideo);
        let [fix, instead] = view.offers;
        assert_eq!(fix.map(|offer| offer.kind), Some(OfferKind::Videos));
        assert_eq!(fix.unwrap().target, target("videos#video-switcher"));
        assert_eq!(instead, None);
    }

    #[test]
    fn a_pointer_closes_the_cards_a_tour_closes() {
        let mut app = start();
        app.show_pointer(new_product(), PROJECT_OPEN, false)
            .unwrap();
        assert!(!app.update_notes_open());
    }
}
