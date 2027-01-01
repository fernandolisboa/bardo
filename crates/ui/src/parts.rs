//! The parts every screen is made of, apart from where they go (issue
//! #60). A screen builds its parts (they hold its behavior: the clicks,
//! the state shown, the explanations) and hands them to the interface
//! style's arrangement in [`crate::layout`], which only places them.
//! Another style reuses the parts as they are and places them its own way.
//! The ready forms of a part that styles choose between live beside it
//! ([`scenes`]).
//!
//! What a part shows comes from `bardo_app` (the navigation, the project
//! stages, the month's spend); nothing here decides anything.

pub mod forms;
pub mod scenes;

use std::cell::Cell;
use std::rc::Rc;

use bardo_app::bardo_domain::JobFailure;
use bardo_app::{
    Bardo, Control, Destination, FirstStepState, GuidePlace, GuideRef, LibraryTab, NavEntry,
    NavSection, NoticeWeight, Stage, StageStatus, Step, Text, TourAnchor, step_selection,
};
use gpui_kit::component::{Icon, IconName};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Bounds, ClickEvent, Div, ElementId, FocusHandle, KeyDownEvent, Pixels,
    ScrollHandle, SharedString, Stateful, Window,
};

pub use forms::{FieldHint, Fold, Form, FormField, FormGroup, FormHeading};

use crate::kit::Asked;
use crate::shell::tr;

/// What a click runs.
pub type OnClick = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// What picking one of `T` (a place, a stage) runs.
pub type OnPick<T> = Rc<dyn Fn(T, &mut Window, &mut App)>;

/// What a key or a menu's row runs.
pub type OnKey = Rc<dyn Fn(&mut Window, &mut App)>;

/// What pressing a paid button costs, as data (#875): the kit puts the
/// amount in the button's label and the rest beside it, so no price is
/// read apart from the button that spends it.
#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub struct Price {
    /// "about $0.21", in the label; `None` while no rate says it, and for
    /// a step that costs nothing.
    pub amount: Option<SharedString>,
    /// The amount in fewer letters ("~$0.21"), for a bar whose words have
    /// no room.
    pub brief: Option<SharedString>,
    /// The most it can cost, what is in the price and that pressing asks,
    /// beside the button.
    pub rest: Option<SharedString>,
    /// The budgets pressing passes for the first time, a line each under
    /// the button.
    pub crossings: Vec<SharedString>,
    /// Pressing spends nothing: the rest is all there is to say ("Free",
    /// what the place it opens will cost).
    pub words: bool,
}

impl Price {
    /// Words that stand beside a button: no amount for its label.
    pub fn said(text: impl Into<SharedString>) -> Self {
        Self {
            rest: Some(text.into()),
            words: true,
            ..Self::default()
        }
    }

    /// Whether pressing may spend, its amount known or not.
    pub fn spends(&self) -> bool {
        !self.words
    }

    /// The price with one more thing said beside the button.
    pub fn with(mut self, text: impl AsRef<str>) -> Self {
        let text = text.as_ref();
        self.rest = Some(match self.rest {
            Some(rest) => format!("{rest} · {text}").into(),
            None => text.to_owned().into(),
        });
        self
    }

    /// The amount and the rest in one line, for a tooltip or a list.
    pub fn whole(&self) -> SharedString {
        let parts: Vec<&str> = [&self.amount, &self.rest]
            .into_iter()
            .flatten()
            .map(AsRef::as_ref)
            .collect();
        parts.join(" · ").into()
    }
}

/// Something the user can run, as data: the kit draws it
/// ([`crate::kit::action`]), so every action reads as a button of its
/// rank wherever a style puts it (issue #397).
#[derive(Clone)]
pub struct Action {
    pub id: ElementId,
    pub label: SharedString,
    pub icon: Option<Icon>,
    /// Its rank, or the lead it claims: a screen has one primary action,
    /// so an action never names the primary rank itself.
    pub asked: Asked,
    /// What running it costs, in its label and beside it.
    pub price: Option<Price>,
    /// Why it cannot run now; `None` while it can. Shown as its tooltip.
    pub disabled: Option<SharedString>,
    /// What it does beyond its name, as its tooltip while it can run.
    pub tip: Option<SharedString>,
    /// It cannot run now and what is on screen already says why (a
    /// dialog is open).
    pub held: bool,
    /// What it started is at work.
    pub loading: bool,
    /// What a tour or a pointer lights it as.
    pub anchor: Option<TourAnchor>,
    pub on_click: OnClick,
}

impl Action {
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        asked: impl Into<Asked>,
        on_click: OnClick,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            asked: asked.into(),
            price: None,
            disabled: None,
            tip: None,
            held: false,
            loading: false,
            anchor: None,
            on_click,
        }
    }

    /// An action from what a click runs, as a screen's listener gives it.
    pub fn on(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        asked: impl Into<Asked>,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self::new(id, label, asked, Rc::new(on_click))
    }

    pub fn held(mut self, held: bool) -> Self {
        self.held = held;
        self
    }

    pub fn tip(mut self, tip: impl Into<SharedString>) -> Self {
        self.tip = Some(tip.into());
        self
    }

    pub fn anchor(mut self, anchor: TourAnchor) -> Self {
        self.anchor = Some(anchor);
        self
    }

    pub fn icon(mut self, icon: impl Into<Icon>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn price(mut self, price: Option<Price>) -> Self {
        self.price = price;
        self
    }

    /// Words beside the button that are no price of pressing it (what the
    /// place it opens will cost, "Free").
    pub fn estimate(self, estimate: Option<SharedString>) -> Self {
        self.price(estimate.map(Price::said))
    }

    pub fn disabled(mut self, reason: Option<SharedString>) -> Self {
        self.disabled = reason;
        self
    }
}

/// Something true of an item, as data: a value, with the label or the
/// icon that says what it is when the value alone does not ("Narrator:
/// Archivist"). The kit draws it as plain text ([`crate::kit::fact`]),
/// never as a chip or a button.
#[derive(Clone)]
pub struct Fact {
    pub label: Option<SharedString>,
    pub icon: Option<IconName>,
    pub value: SharedString,
    /// A figure (a price, a time, a count): drawn in the style's family
    /// for figures.
    pub figure: bool,
    /// What the value is, where no label shows: its tooltip ("Narrator").
    pub tip: Option<SharedString>,
    /// The value whole, where the line has it short ("Ana +2").
    pub in_full: Option<SharedString>,
    /// It needs the user (spending over the video's cap): drawn in the
    /// warning tone, with the warning's mark before it.
    pub warns: bool,
    /// What a tour or a pointer lights it as.
    pub anchor: Option<TourAnchor>,
}

impl Fact {
    /// A fact that needs no label: a channel's name, a format.
    pub fn new(value: impl Into<SharedString>) -> Self {
        Self {
            label: None,
            icon: None,
            value: value.into(),
            figure: false,
            tip: None,
            in_full: None,
            warns: false,
            anchor: None,
        }
    }

    pub fn tip(mut self, tip: impl Into<SharedString>) -> Self {
        self.tip = Some(tip.into());
        self
    }

    pub fn in_full(mut self, whole: Option<impl Into<SharedString>>) -> Self {
        self.in_full = whole.map(Into::into);
        self
    }

    /// All the fact says.
    pub fn whole(&self) -> &SharedString {
        self.in_full.as_ref().unwrap_or(&self.value)
    }

    pub fn warns(mut self, warns: bool) -> Self {
        self.warns = warns;
        self
    }

    pub fn anchor(mut self, anchor: TourAnchor) -> Self {
        self.anchor = Some(anchor);
        self
    }

    /// A fact under its label: "Narrator: Archivist".
    pub fn labeled(label: impl Into<SharedString>, value: impl Into<SharedString>) -> Self {
        Self {
            label: Some(label.into()),
            ..Self::new(value)
        }
    }

    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "screens move onto actions and facts slice by slice (#398 on)"
        )
    )]
    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn figure(mut self) -> Self {
        self.figure = true;
        self
    }
}

/// A screen, in parts. Every part but the header is optional.
pub struct ScreenParts {
    pub header: Header,
    /// What the page does with the room of a wide window (#901, #985).
    pub room: PageRoom,
    /// The project stages, on the projects screen.
    pub stages: Option<Stages>,
    /// What the screen warns of, as one line under the stages (under the
    /// header where there are none) that opens the full texts (#899).
    pub attention: Attention,
    /// Actions over the collection or the page: filters, the primary action.
    pub toolbar: Option<AnyElement>,
    /// The toolbar as data (#401), in place of `toolbar`: a style shapes
    /// it and decides what yields in a short bar.
    pub tools: Option<Toolbar>,
    /// What stands over the collection until it is dealt with: a question
    /// that waits for an answer, the error of what the user just did, why
    /// a button is off. What only warns goes in `attention`.
    pub notices: Vec<AnyElement>,
    pub collection: Option<Collection>,
    /// The selected item's properties, or the form that drives the
    /// collection.
    pub inspector: Option<Inspector>,
    /// What the screen shows when it is a page rather than a collection
    /// (a script, settings), or below the collection.
    pub content: Vec<AnyElement>,
    /// What takes the height the content leaves under the toolbar and
    /// scrolls inside it (#903): a text written on the page. Over an
    /// inspector that goes [under](Inspector::under) it, as high as it
    /// says itself. With an inspector or a toolbar.
    pub fill: Option<AnyElement>,
    /// What stays in sight under a page as it scrolls (#968): its leading
    /// button and what holds it, as [`Inspector::footer`] keeps a form's
    /// *Save*. A page's only: with no collection, inspector nor `fill`.
    pub foot: Option<AnyElement>,
    /// Summaries beside the content (spend by channel).
    pub aside: Vec<AnyElement>,
    /// The page's figures (spent, budgets in alert), above its content.
    pub summary: Vec<Figure>,
    /// What goes with the figures (their chart): under them and the
    /// toolbar, over the open item of a list and over any other content.
    pub under_summary: Vec<AnyElement>,
    /// Parts of the content shown one at a time or all together, as the
    /// style prefers; after `content`.
    pub sections: Option<Sections>,
    /// The scroll that holds the content, when the screen moves it itself
    /// (the guide goes to a section); the arrangement tracks it on the scroll
    /// it draws a page's content in, or a list's beside it, or what stands over a grid. Forms
    /// do not take it.
    pub scroll: Option<ScrollHandle>,
    /// A dock under the whole screen, as wide as it: the scene chat at the
    /// bottom (#371). Every style puts it there.
    pub dock: Option<AnyElement>,
    /// What floats over the screen, placed by itself: the floating scene
    /// chat (#371), or the question before a form is left (#988).
    pub overlay: Option<AnyElement>,
}

/// What a page does with the room of a wide window
/// (docs/spec/interface-styles.md, "Wider windows"): one that fills does it
/// from 1200 px, the others from 1600. Under that every page is as wide as
/// the style's measure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PageRoom {
    /// Keeps the measure, at the screen's edge: forms, figures, an empty
    /// place.
    #[default]
    Measured,
    /// Fills the width from 1200 px: cards, tables and figures. Beside a
    /// list of records, what leads the open one fills too, and of the
    /// record only its [`wide`](Inspector::wide) part.
    Filled,
    /// Keeps the measure, in the middle of the screen: what is read.
    Read,
    /// Beside a list of places, two columns of groups, which the place
    /// splits itself ([`crate::layout::place_columns`]).
    Split,
}

impl ScreenParts {
    pub fn new(header: Header) -> Self {
        Self {
            header,
            room: PageRoom::default(),
            stages: None,
            attention: Attention::default(),
            toolbar: None,
            tools: None,
            notices: Vec::new(),
            collection: None,
            inspector: None,
            content: Vec::new(),
            fill: None,
            foot: None,
            aside: Vec::new(),
            summary: Vec::new(),
            under_summary: Vec::new(),
            sections: None,
            scroll: None,
            dock: None,
            overlay: None,
        }
    }
}

/// The toolbar over a collection, as data (#401): what filters and
/// shows the items at its start; at its end the facts about what comes
/// next (the next stage's estimate) and the actions on every item, the
/// one that leads last. One line: in a short bar the facts leave, then
/// the actions that do not lead shrink to their icons, then the leading
/// one's estimate goes to its tooltip.
#[derive(Default)]
pub struct Toolbar {
    /// The filter, the view switch, and marks about the whole collection.
    pub controls: Vec<AnyElement>,
    /// The shorter form of a control, by its index in `controls`: what a
    /// toolbar too short for its controls and its barest end shows in its
    /// place before it takes a second line (#637), such as a view switch
    /// as one button with a menu.
    pub shorter: Vec<(usize, AnyElement)>,
    /// The barest form of a control, by its index too, for where the
    /// shorter ones still take a line more: a filter as one button with a
    /// menu.
    pub barest: Vec<(usize, AnyElement)>,
    pub facts: Vec<Fact>,
    pub actions: Vec<Action>,
    /// What the actions do, behind an info mark after them.
    pub info: Option<AnyElement>,
}

/// The state of an item in a word: "Ready", "Review". A state that
/// waits on the user or failed has a dot in its tone before the word, so
/// it is told by a shape and a word, never by color alone.
#[derive(Debug, Clone, PartialEq)]
pub struct State {
    pub word: SharedString,
    /// The dot's tone; `None` for a state that needs nothing (no dot,
    /// the quieter ink).
    pub tone: Option<crate::kit::Tone>,
    /// Something is still to be made or decided: where room is short (a
    /// gallery's caption) such a state shows and one at rest does not.
    pub pending: bool,
}

impl State {
    /// A state with nothing left to do: "Ready".
    pub fn quiet(word: impl Into<SharedString>) -> Self {
        Self {
            word: word.into(),
            tone: None,
            pending: false,
        }
    }

    /// A state with something left that asks nothing of the user yet:
    /// "To draw".
    pub fn to_do(word: impl Into<SharedString>) -> Self {
        Self {
            word: word.into(),
            tone: None,
            pending: true,
        }
    }

    /// A state with a dot in `tone`.
    pub fn toned(tone: crate::kit::Tone, word: impl Into<SharedString>) -> Self {
        Self {
            word: word.into(),
            tone: Some(tone),
            pending: true,
        }
    }
}

/// A notice as one line (#401). What does not fit is cut with an ellipsis
/// and stays in the line's tooltip.
pub struct NoticeLine {
    pub tone: crate::kit::Tone,
    pub text: SharedString,
}

impl NoticeLine {
    pub fn new(tone: crate::kit::Tone, text: impl Into<SharedString>) -> Self {
        Self {
            tone,
            text: text.into(),
        }
    }
}

/// What a screen warns of, as data (#899): the line counts the notices,
/// names the first two and opens them whole. The order and what the line
/// names are `bardo_app::attention_line`'s.
#[derive(Default)]
pub struct Attention {
    /// What the notices are about (a video on a stage): opened there,
    /// they are folded again anywhere else.
    pub about: SharedString,
    pub notices: Vec<Notice>,
    /// *Unseen: 3*, always whole on the line.
    pub unseen: Option<Action>,
}

/// A notice, as data: a few words for the line, and all it says and
/// offers for the list *See all* opens.
pub struct Notice {
    pub id: SharedString,
    pub tone: crate::kit::Tone,
    pub weight: NoticeWeight,
    /// It says why a button in sight is off: the line names it first.
    pub leads: bool,
    /// It is at work: a spinner in place of its tone's mark.
    pub working: bool,
    pub short: SharedString,
    pub text: SharedString,
    /// An info mark after the text.
    pub info: Option<AnyElement>,
    /// What says more under the text: a failure's reason, a list.
    pub body: Vec<AnyElement>,
    pub actions: Vec<Action>,
    /// An action the line keeps whole even beside other notices: what
    /// stops something at work.
    pub at_hand: Option<Action>,
}

impl Notice {
    pub fn new(
        id: impl Into<SharedString>,
        tone: crate::kit::Tone,
        short: impl Into<SharedString>,
        text: impl Into<SharedString>,
    ) -> Self {
        use crate::kit::Tone;
        Self {
            id: id.into(),
            tone,
            weight: match tone {
                Tone::Danger => NoticeWeight::Danger,
                Tone::Warning => NoticeWeight::Warning,
                Tone::Success | Tone::Info | Tone::Neutral => NoticeWeight::Info,
            },
            leads: false,
            working: false,
            short: short.into(),
            text: text.into(),
            info: None,
            body: Vec::new(),
            actions: Vec::new(),
            at_hand: None,
        }
    }

    /// A notice short enough to be the line as it is.
    pub fn brief(
        id: impl Into<SharedString>,
        tone: crate::kit::Tone,
        text: impl Into<SharedString>,
    ) -> Self {
        let text = text.into();
        Self::new(id, tone, text.clone(), text)
    }

    /// A job that failed, as `text` says it: why under it, with the
    /// technical detail behind *Details*.
    pub fn failed(
        id: &'static str,
        text: SharedString,
        failure: Option<&JobFailure>,
        bardo: &Bardo,
    ) -> Self {
        // A text that leads to its reason ends in a colon, which the line
        // has nothing after.
        let short = SharedString::from(text.trim_end_matches([':', '.']).to_owned());
        let notice = Self::new(id, crate::kit::Tone::Danger, short, text);
        match failure {
            Some(failure) => notice.body(crate::kit::failure(
                (gpui_kit::ElementId::from(id), "details"),
                tr(bardo, Text::JobFailureKindName(failure.kind)),
                tr(bardo, Text::Details),
                failure.detail.clone(),
            )),
            None => notice,
        }
    }

    /// It says why a button in sight is off.
    pub fn leading(mut self) -> Self {
        self.leads = true;
        self
    }

    /// It is news: said, never counted.
    pub fn news(mut self) -> Self {
        self.weight = NoticeWeight::News;
        self
    }

    /// News of something at work.
    pub fn working(mut self) -> Self {
        self.working = true;
        self.news()
    }

    pub fn info(mut self, info: impl IntoElement) -> Self {
        self.info = Some(info.into_any_element());
        self
    }

    pub fn body(mut self, part: impl IntoElement) -> Self {
        self.body.push(part.into_any_element());
        self
    }

    pub fn action(mut self, action: Action) -> Self {
        self.actions.push(action);
        self
    }

    /// [`Self::action`] for one there may not be.
    pub fn actions(mut self, actions: impl IntoIterator<Item = Action>) -> Self {
        self.actions.extend(actions);
        self
    }

    pub fn at_hand(mut self, action: Action) -> Self {
        self.at_hand = Some(action);
        self
    }

    /// Whether the list says or offers more than the line does when this
    /// is the only notice.
    pub fn says_more(&self) -> bool {
        self.short != self.text
            || self.info.is_some()
            || !self.body.is_empty()
            || self.actions.len() > 1
    }
}

/// Where the screen sits and what it shows, as data: one line an
/// interface style draws its own way (issue #399). From its start: the
/// way here, the title, the facts; at its end: the screen's controls, the
/// help button, the *more* menu and the actions, the one that creates
/// last. Nothing wraps: the title shortens, then facts wait behind "+N".
pub struct Header {
    /// The way back to what this was opened from: an arrow, first in the
    /// line. It never yields.
    pub back: Option<AnyElement>,
    /// The way here, before the title: "Settings", a channel's picker, each
    /// followed by a mark. It never yields.
    pub trail: Vec<AnyElement>,
    /// The title; may hold a switcher.
    pub title: AnyElement,
    /// What is true of what the screen shows: a video's format, narrator
    /// and spending. The last ones are the first to leave a short line.
    pub facts: Vec<Fact>,
    /// What a click on a fact runs (a video's settings open from its
    /// facts); with none, facts are plain text.
    pub on_facts: Option<OnClick>,
    /// What the help button's menu says about the screen. Every header
    /// has the button; the shell adds the tours.
    pub help: Help,
    /// Actions that wait in the *more* menu.
    pub more: Option<More>,
    /// Controls that are no button: a filter, a month, a choice of kind.
    /// With a tab row, they stand at its end (#639).
    pub controls: Vec<AnyElement>,
    /// The screen's actions, the one that creates last.
    pub actions: Vec<Action>,
    /// The places shown under the same entry, as a tab row under the
    /// header: Research and Themes, Channels and Accounts, the global
    /// library's, the Settings tabs.
    pub tabs: Option<PlaceTabs>,
}

/// What the help button's menu says first (issue #399): the screen's
/// explaining sentences, each with the guide section that says more.
/// They were the ⓘ beside the title and the line under it.
#[derive(Clone, Default)]
pub struct Help {
    pub lines: Vec<HelpLine>,
}

/// A sentence of the help menu, and where "More in the guide" leads.
#[derive(Clone, Debug, PartialEq)]
pub struct HelpLine {
    pub text: SharedString,
    pub section: Option<GuideRef>,
}

impl Help {
    /// Adds a sentence, with the guide section that says more.
    pub fn explain(&mut self, text: impl Into<SharedString>, section: Option<GuideRef>) {
        self.lines.push(HelpLine {
            text: text.into(),
            section,
        });
    }

    /// Adds sentences about what is on screen (#555), each with the guide
    /// section that says more. Sentences in a row that share a section
    /// share one *More in the guide*, under the last of them.
    pub fn explain_all(&mut self, sentences: impl IntoIterator<Item = (SharedString, GuideRef)>) {
        self.lines
            .extend(shared_links(sentences.into_iter().collect()));
    }
}

/// The lines of `sentences`: one that the next shares its section with
/// leaves the link to it.
fn shared_links(sentences: Vec<(SharedString, GuideRef)>) -> Vec<HelpLine> {
    let sections: Vec<GuideRef> = sentences.iter().map(|(_, section)| *section).collect();
    sentences
        .into_iter()
        .enumerate()
        .map(|(ix, (text, section))| HelpLine {
            text,
            section: (sections.get(ix + 1) != Some(&section)).then_some(section),
        })
        .collect()
}

/// A header's *more* menu: its name (the button shows "⋯") and rows.
pub struct More {
    /// Set for its button to take the keyboard back, as what one of its
    /// rows opened closes: a click on the button never gave it the focus.
    pub back: Option<Rc<Cell<bool>>>,
    pub id: ElementId,
    pub name: SharedString,
    pub items: Vec<MoreItem>,
}

/// A row of a *more* menu.
#[derive(Clone)]
pub struct MoreItem {
    pub label: SharedString,
    pub icon: Option<IconName>,
    /// A choice that is on shows a check.
    pub checked: bool,
    /// A rule above the row: what follows cannot be undone.
    pub separated: bool,
    /// Why it cannot run now, as a second line of the row; `None` while
    /// it can.
    pub disabled: Option<SharedString>,
    /// What a tour or a pointer lights it as: the menu's button, since a
    /// closed menu's rows are not on screen (#698).
    pub anchor: Option<TourAnchor>,
    pub on_click: OnKey,
}

impl MoreItem {
    pub fn new(
        label: impl Into<SharedString>,
        icon: impl Into<Option<IconName>>,
        on_click: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            label: label.into(),
            icon: icon.into(),
            checked: false,
            separated: false,
            disabled: None,
            anchor: None,
            on_click: Rc::new(on_click),
        }
    }

    pub fn anchor(mut self, anchor: Option<TourAnchor>) -> Self {
        self.anchor = anchor;
        self
    }

    pub fn disabled(mut self, reason: Option<SharedString>) -> Self {
        self.disabled = reason;
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    pub fn separated(mut self) -> Self {
        self.separated = true;
        self
    }
}

/// Places under one entry of the navigation, as tabs.
pub struct PlaceTabs {
    pub items: Vec<SharedString>,
    pub selected: usize,
    pub on_pick: OnPick<usize>,
    /// What a tour lights them as.
    pub anchor: Option<TourAnchor>,
    /// Controls at the row's end, at the width they need (#639): the
    /// screen's own controls, which the header gives the tab row, since
    /// its title is the entry's and beside it they cut it.
    pub end: Vec<AnyElement>,
}

/// The place the shell shows, which may be the global library showing
/// one of its tabs' screens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShownPlace(pub Destination);

impl gpui_kit::Global for ShownPlace {}

impl Header {
    pub fn new(title: impl IntoElement) -> Self {
        Self {
            back: None,
            trail: Vec::new(),
            title: title.into_any_element(),
            facts: Vec::new(),
            on_facts: None,
            help: Help::default(),
            more: None,
            controls: Vec::new(),
            actions: Vec::new(),
            tabs: None,
        }
    }

    /// A place's own header: its name, with the entry it sits under and
    /// that entry's places as tabs when it has several. Shown in the global
    /// library, a library screen's header is the library's, with its tabs.
    pub fn place(bardo: &Bardo, place: Destination, cx: &App) -> Self {
        let shown = cx.try_global::<ShownPlace>().map(|shown| shown.0);
        if shown == Some(Destination::Library)
            && let Some(tab) = LibraryTab::of(place)
        {
            let mut header = Self::new(tr(bardo, Text::DestinationName(Destination::Library)));
            header.help.explain(tr(bardo, Text::LibraryHint), None);
            header.tabs = Some(PlaceTabs {
                items: LibraryTab::ALL
                    .iter()
                    .map(|tab| tr(bardo, Text::DestinationName(tab.place())))
                    .collect(),
                selected: LibraryTab::ALL.iter().position(|t| *t == tab).unwrap_or(0),
                on_pick: Rc::new(|ix, window, cx| {
                    if let Some(tab) = LibraryTab::ALL.get(ix) {
                        crate::guide::go(GuidePlace::Library(*tab), window, cx);
                    }
                }),
                anchor: Some(TourAnchor::Control(Control::LibraryTabs)),
                end: Vec::new(),
            });
            return header;
        }
        let Some(entry) = place.entry().filter(|entry| entry.has_tabs()) else {
            return Self::new(tr(bardo, Text::DestinationName(place)));
        };
        // The entry's name is the title, and its places the tab row.
        let mut header = Self::new(tr(bardo, Text::NavEntryName(entry)));
        {
            let places = entry.places();
            header.tabs = Some(PlaceTabs {
                items: places
                    .iter()
                    .map(|place| tr(bardo, Text::DestinationName(*place)))
                    .collect(),
                selected: places.iter().position(|p| *p == place).unwrap_or(0),
                on_pick: Rc::new(move |ix, window, cx| {
                    if let Some(place) = places.get(ix) {
                        crate::guide::go(GuidePlace::Screen(*place), window, cx);
                    }
                }),
                anchor: None,
                end: Vec::new(),
            });
        }
        header
    }
}

/// The project's stages, the one on screen, and what picking one does.
pub struct Stages {
    pub items: Vec<StageItem>,
    pub current: Stage,
    pub on_pick: OnPick<Stage>,
}

/// A stage with its name and status line.
pub struct StageItem {
    pub status: StageStatus,
    pub name: SharedString,
    pub note: SharedString,
    /// Something of it waits to be looked at.
    pub unseen: bool,
    /// It holds a text not saved.
    pub unsaved: bool,
}

impl Stages {
    pub fn new(
        bardo: &Bardo,
        stages: &[StageStatus],
        current: Stage,
        on_pick: impl Fn(Stage, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            items: stages
                .iter()
                .map(|status| StageItem {
                    status: *status,
                    name: tr(bardo, Text::StageName(status.stage)),
                    note: SharedString::from(bardo.stage_note(status.note)),
                    unseen: false,
                    unsaved: false,
                })
                .collect(),
            current,
            on_pick: Rc::new(on_pick),
        }
    }

    /// Has the stages `at` say `says` in place of their state (#953): they
    /// hold a text not saved, which their state does not count.
    pub fn unsaved(mut self, at: &[Stage], says: SharedString) -> Self {
        for item in &mut self.items {
            if at.contains(&item.status.stage) {
                item.unsaved = true;
                item.note = says.clone();
            }
        }
        self
    }

    /// Adds what `more` says is unseen of a stage after its state.
    pub fn unseen(mut self, more: impl Fn(Stage) -> Option<String>) -> Self {
        for item in &mut self.items {
            if let Some(more) = more(item.status.stage) {
                item.unseen = true;
                item.note = SharedString::from(if item.note.is_empty() {
                    more
                } else {
                    format!("{} · {more}", item.note)
                });
            }
        }
        self
    }
}

/// A step of a list the user takes in order (#902), drawn by
/// [`crate::kit::steps`]: where it stands, what it asks for and why, and
/// at its end what was made or the button that takes it.
pub struct StepRow {
    pub state: FirstStepState,
    pub title: SharedString,
    pub why: SharedString,
    /// What a done step made.
    pub made: Option<SharedString>,
    /// What takes it, while there is something to take.
    pub action: Option<Action>,
}

/// What a place shows while it holds nothing (#869), drawn by
/// [`crate::kit::empty_state`]: what goes there, why there is none yet
/// and the button that makes the first.
pub struct EmptyState {
    pub icon: crate::icons::Lucide,
    /// What goes here, or that there is none of it.
    pub title: SharedString,
    /// Why it is empty, and what fills it.
    pub why: Option<SharedString>,
    /// What fills it, the one that leads first.
    pub actions: Vec<Action>,
    /// Buttons the screen draws itself, after the actions.
    pub controls: Vec<AnyElement>,
    /// Whether it is all its page holds: it stands lower, clear of the
    /// header.
    pub page: bool,
}

impl EmptyState {
    pub fn new(icon: crate::icons::Lucide, title: impl Into<SharedString>) -> Self {
        Self {
            icon,
            title: title.into(),
            why: None,
            actions: Vec::new(),
            controls: Vec::new(),
            page: false,
        }
    }

    pub fn why(mut self, why: impl Into<SharedString>) -> Self {
        self.why = Some(why.into());
        self
    }

    pub fn action(mut self, action: Action) -> Self {
        self.actions.push(action);
        self
    }

    pub fn controls<E: IntoElement>(mut self, controls: impl IntoIterator<Item = E>) -> Self {
        self.controls
            .extend(controls.into_iter().map(IntoElement::into_any_element));
        self
    }

    /// It is all its page holds.
    pub fn page(mut self) -> Self {
        self.page = true;
        self
    }
}

/// How a collection's items are best read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CollectionKind {
    /// Pictures first: scenes and their clips.
    Grid,
    /// Records picked to edit: channels, personas, template versions.
    List,
    /// Results read in full: ranked niches, theme ideas.
    Feed,
}

/// The items a screen holds.
pub struct Collection {
    pub kind: CollectionKind,
    pub id: ElementId,
    /// Above the items: a filter, kind buttons, a count.
    pub controls: Vec<AnyElement>,
    /// `Grid` and `List` items.
    pub tiles: Vec<Tile>,
    /// `Feed` items, drawn by the screen.
    pub cards: Vec<AnyElement>,
    /// What shows instead of items when there are none, or why they could
    /// not load.
    pub empty: Option<AnyElement>,
    /// What a table of the items calls its columns.
    pub headings: Headings,
    /// ↑/↓, Home, End and Enter over the items, when they take the keyboard.
    pub keys: Option<CollectionKeys>,
    /// Whether the pictures of a `Grid` are upright (9:16): its slots
    /// take the video's shape.
    pub upright: bool,
    /// The items of a `List` have pictures, made or not yet: each keeps its
    /// picture's slot from the start, so none moves as they arrive (#1058).
    pub pictured: bool,
    /// The room a `List` takes.
    pub room: ListRoom,
    /// A question stands over the items and waits for its answer: they give
    /// it the room its buttons need.
    pub asked: bool,
}

/// The room a list takes on its screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ListRoom {
    /// A column beside the open record, as wide as the window's class
    /// gives it.
    #[default]
    Column,
    /// The same column, of items told apart by their pictures: from 1600
    /// px it is wider and shows them as cards, two across (#901).
    Cards,
    /// Short names, beside the place one of them opens (Settings): the
    /// column stays at its least, for the place to have the rest.
    Names,
    /// The page itself, where the window has no room for the two.
    Page,
}

impl Collection {
    pub fn new(kind: CollectionKind, id: impl Into<ElementId>) -> Self {
        Self {
            kind,
            id: id.into(),
            controls: Vec::new(),
            tiles: Vec::new(),
            cards: Vec::new(),
            empty: None,
            headings: Headings::default(),
            keys: None,
            upright: false,
            pictured: false,
            room: ListRoom::default(),
            asked: false,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.tiles.is_empty() && self.cards.is_empty()
    }

    /// Gives a list of records the keyboard (#988), once its tiles are in:
    /// it is one Tab stop, on the open record, and the arrows, Home and End
    /// open another as a click on it does. With none open the first wears
    /// the ring, and Enter opens it. An empty list takes no focus.
    pub fn open_by_key(&mut self, focus: &FocusHandle, bardo: &Bardo) {
        let Some(first) = self.tiles.first().map(|tile| Rc::clone(&tile.on_click)) else {
            return;
        };
        let open = self.tiles.iter().position(|tile| tile.selected);
        let opens: Vec<OnClick> = (self.tiles.iter())
            .map(|tile| Rc::clone(&tile.on_click))
            .collect();
        let shown: Vec<usize> = (0..opens.len()).collect();
        let list = focus.clone();
        let on_step = Rc::new(move |step: Step, window: &mut Window, cx: &mut App| {
            // A box in a row has keys of its own.
            if !list.is_focused(window) {
                return;
            }
            // Opened again, the open record would lose what was typed in it.
            let to = step_selection(&shown, open, step).filter(|to| Some(*to) != open);
            if let Some(to) = to {
                crate::kit::stepped();
                opens[to](&ClickEvent::default(), window, cx);
            }
        });
        let list = focus.clone();
        let on_enter = open.is_none().then(|| {
            Rc::new(move |window: &mut Window, cx: &mut App| {
                if list.is_focused(window) {
                    first(&ClickEvent::default(), window, cx);
                }
            }) as OnKey
        });
        self.keys = Some(CollectionKeys {
            focus: focus.clone(),
            on_step,
            on_enter,
            hint: Some(crate::guide::keys_hint(
                bardo,
                Text::ListKeysHint,
                crate::guide::refs::SHORTCUTS_LISTS,
            )),
            scroll: None,
            ringed: open.or(Some(0)),
            across: false,
            on_space: None,
        });
    }
}

impl Collection {
    /// Space on the list ([`Self::open_by_key`]) ticks the open item's box,
    /// or clears it: `tick` runs then (#879). `None` while it has no box to
    /// tick.
    pub fn tick_by_key(&mut self, tick: Option<OnKey>, bardo: &Bardo) {
        if let Some(keys) = &mut self.keys {
            keys.on_space = tick;
            keys.hint = Some(crate::guide::keys_hint(
                bardo,
                Text::ListTickKeysHint,
                crate::guide::refs::SHORTCUTS_LISTS,
            ));
        }
    }
}

/// One item of a collection, as facts an arrangement lays out as a card,
/// a row or a table line.
pub struct Tile {
    pub id: ElementId,
    /// The name of the group this tile starts, in a list grouped under
    /// headings (the guide's contents by pillar). Each heading is a row of
    /// its own, so the list's scroll counts it among the items.
    pub group: Option<SharedString>,
    pub selected: bool,
    /// Before the title: what tells the item apart in a list of places.
    pub icon: Option<crate::icons::Lucide>,
    /// The item's picture, filling the box it is given.
    pub picture: Option<AnyElement>,
    /// A position: the scene number.
    pub number: Option<SharedString>,
    /// A time span: the scene's start and end.
    pub time: Option<SharedString>,
    pub title: Option<SharedString>,
    /// The most lines of a title that is a name in a long list (the guide's
    /// pages), cut with "…" after them (#643); `None` for all it takes.
    pub title_lines: Option<usize>,
    /// A line or two about it.
    pub text: Option<SharedString>,
    /// What the pointer on that line reads: the exact time of an age.
    pub text_tip: Option<SharedString>,
    /// The number a row is compared by, on a line of its own over a bar
    /// as long as its share of the list's largest (#872).
    pub measure: Option<Measure>,
    /// Its state, as a chip.
    pub status: Option<AnyElement>,
    /// The state changes under the user's eyes: it has a line of its own
    /// under the title, so a longer one never adds a line to the row
    /// (#1058).
    pub status_under: bool,
    /// Its state in a word (#401): a table's state column, and what a
    /// gallery says in place of the time while the item waits on the user.
    pub state: Option<State>,
    /// What an AI check noted on it, in few words under its state, in its
    /// tone (#791).
    pub noted: Option<(crate::kit::Tone, SharedString)>,
    /// Small state marks: image and clip icons.
    pub marks: Vec<AnyElement>,
    /// A run ahead made something of it that nobody looked at yet (#507):
    /// an eye at its number, or on a row's last line, whose tooltip says
    /// this.
    pub unseen: Option<SharedString>,
    /// The eye of a row goes by its title: its last line is about
    /// something else (#509).
    pub unseen_by_title: bool,
    /// A row's last line says something the user has to settle: it is a
    /// mark, not a quiet text (#957).
    pub time_warns: bool,
    /// Whether the state needs the user (drawn edged).
    pub attention: bool,
    /// Whether the state is a failure (drawn edged in danger).
    pub failed: bool,
    /// A second text, quieter: the scene's image prompt.
    pub detail: Option<SharedString>,
    /// Properties a table shows a column each for: the image and clip
    /// states, the model, the cost. Every tile of a collection lists the
    /// same ones, in the same order.
    pub facts: Vec<Column>,
    pub on_click: OnClick,
}

impl Tile {
    /// What a screen reader is told it is, and whether it is on screen.
    pub fn at(&self) -> crate::kit::As {
        crate::kit::As::Row {
            chosen: self.selected,
        }
    }

    /// What it is called: its number and its title, or the first of its texts
    /// where it has none.
    pub fn said(&self) -> SharedString {
        let words = (self.title.as_ref())
            .or(self.text.as_ref())
            .or(self.detail.as_ref())
            .or(self.time.as_ref());
        let parts: Vec<_> = (self.number.iter().chain(words))
            .map(SharedString::as_ref)
            .collect();
        parts.join(" \u{b7} ").into()
    }

    pub fn new(id: impl Into<ElementId>, on_click: OnClick) -> Self {
        Self {
            id: id.into(),
            group: None,
            selected: false,
            icon: None,
            picture: None,
            number: None,
            time: None,
            title: None,
            title_lines: None,
            text: None,
            text_tip: None,
            measure: None,
            status: None,
            status_under: false,
            state: None,
            marks: Vec::new(),
            unseen: None,
            unseen_by_title: false,
            time_warns: false,
            attention: false,
            failed: false,
            detail: None,
            noted: None,
            facts: Vec::new(),
            on_click,
        }
    }
}

/// A number a list's rows are compared by.
pub struct Measure {
    pub text: SharedString,
    /// Of the largest in the list, from 0 to 1.
    pub share: f32,
}

/// What the slot of a video's miniature shows (#400).
#[derive(Debug, Clone, Default)]
pub struct Miniature {
    /// The miniature, ready in the cache; `None` shows the placeholder.
    pub picture: Option<std::path::PathBuf>,
    /// Whether the video is upright (9:16), for the placeholder's shape.
    pub upright: bool,
    /// The project's color, as the placeholder's swatch; `None` for a
    /// video outside any project.
    pub swatch: Option<bardo_app::bardo_domain::ProjectColor>,
    /// The first letter of the video's title, for the placeholder of a
    /// slot large enough to show one (a card's, the featured video's).
    pub initial: Option<SharedString>,
}

impl Miniature {
    /// The miniature of the video called `title`: its placeholder, where
    /// the slot is a picture's size, shows the title's first letter.
    pub fn titled(mut self, title: &str) -> Self {
        self.initial = title
            .chars()
            .find(|letter| letter.is_alphanumeric())
            .map(|letter| SharedString::from(letter.to_uppercase().to_string()));
        self
    }
}

/// A video's stages on a line, one segment each.
#[derive(Debug, Clone, Default)]
pub struct StageLine {
    /// Each stage's state and name, in order.
    pub stages: Vec<(bardo_app::StageState, SharedString)>,
    /// The stage the video is at (its next step's), if any.
    pub current: Option<usize>,
}

impl StageLine {
    pub fn new(bardo: &Bardo, stages: &[StageStatus], current: Option<Stage>) -> Self {
        Self {
            stages: stages
                .iter()
                .map(|status| (status.state, tr(bardo, Text::StageName(status.stage))))
                .collect(),
            current: current
                .and_then(|current| stages.iter().position(|status| status.stage == current)),
        }
    }
}

/// The video a screen features (the Overview's *Resume*): its miniature,
/// what it is, where it stands and what moves it on.
pub struct FeaturedVideo {
    /// The small caption over it ("Resume").
    pub caption: SharedString,
    pub miniature: Miniature,
    pub title: SharedString,
    pub facts: Vec<Fact>,
    /// States of the video, as chips after the facts (an ad).
    pub chips: Vec<AnyElement>,
    pub stages: StageLine,
    /// Where its stage stands ("Clips: 7 of 14"), as a fact.
    pub state: Option<SharedString>,
    /// The next step in words, and whether it is the user's to do.
    pub next: SharedString,
    pub to_do: bool,
    /// The step's action (it may lead the screen) and the quiet ones.
    pub actions: Vec<Action>,
    /// What a tour lights around the next step and its actions.
    pub next_anchor: Option<TourAnchor>,
}

/// A video in a list of videos: a row with its miniature.
pub struct VideoTile {
    pub id: ElementId,
    pub miniature: Miniature,
    pub title: SharedString,
    /// Under the title: its channel and its format in a word ("Short");
    /// where the line does not fit both, the first stands alone.
    pub facts: Vec<Fact>,
    /// States of the video, as chips (an ad, a concept, archived).
    pub chips: Vec<AnyElement>,
    /// Its stages; `None` while they are still being read, and for a
    /// posted video, none of whose stages waits.
    pub stages: Option<StageLine>,
    /// Its stage and state in words ("Narration: Not recorded yet"), or
    /// that it is posted ("Posted").
    pub state: Option<SharedString>,
    /// The day it was posted, when known ("October 4, 2026").
    pub since: Option<SharedString>,
    /// Its next step in words ("Next step: record the narration"), or
    /// why there is nothing to do.
    pub waiting: Option<SharedString>,
    /// The same under a heading that says *Next step*: the step alone
    /// ("Record the narration").
    pub step: Option<SharedString>,
    /// What goes there, as a quiet action with its estimate.
    pub next: Option<Action>,
    /// Picking the row: opens the video.
    pub on_click: OnClick,
    /// Posted: nothing of it is read after its row shows.
    pub posted: bool,
}

impl VideoTile {
    /// Whether the row keeps the room of where the video stands, in a list
    /// that is `steady`.
    pub fn keeps_room(&self, steady: bool) -> bool {
        steady && !self.posted
    }
}

/// A list of videos as a table: a caption row, then a row per video.
pub struct VideoTable {
    pub id: ElementId,
    /// What the columns are called: the video, its stage, its next step.
    pub headings: [SharedString; 3],
    pub tiles: Vec<VideoTile>,
    /// Where each video stands is read after its row shows (#1058): a row
    /// is as tall, and its columns as wide, before as after, whatever is
    /// read.
    pub steady: bool,
}

/// A property of a tile, under its column's name.
pub struct Column {
    pub label: SharedString,
    pub value: AnyElement,
    /// Figures align right.
    pub numeric: bool,
}

/// The names of a table's columns for a tile's parts; a part without a
/// name keeps its column unnamed.
#[derive(Default)]
pub struct Headings {
    pub picture: Option<SharedString>,
    pub time: Option<SharedString>,
    pub text: Option<SharedString>,
    pub state: Option<SharedString>,
}

/// The keyboard over a collection: what ↑/↓, Home, End and Enter do, and the focus
/// that takes the keys (the screen keeps it, so it outlives a render).
pub struct CollectionKeys {
    pub focus: FocusHandle,
    pub on_step: OnPick<Step>,
    /// Accepts what the selected item waits on; `None` when it waits on
    /// nothing.
    pub on_enter: Option<OnKey>,
    /// What the keys do: a sentence of the screen's help.
    pub hint: Option<KeysHint>,
    /// Scrolls the items, when an arrangement gives them a scroll of their own,
    /// so the screen can bring the selected one into view. With none, the
    /// scroll follows the ring by itself.
    pub scroll: Option<ScrollHandle>,
    /// The item that wears the ring, where it may be another than the
    /// selected one.
    pub ringed: Option<usize>,
    /// The items are cards, side by side: ← and → step through them too.
    pub across: bool,
    /// Space over the list: ticks the open item's box.
    pub on_space: Option<OnKey>,
}

/// The focus of a list of records ([`Collection::open_by_key`]), which its
/// screen keeps.
pub fn list_focus(cx: &App) -> FocusHandle {
    cx.focus_handle().tab_index(0).tab_stop(true)
}

/// `items` taking ↑/↓, Home, End and Enter while focused; a click on them focuses
/// them.
pub(crate) fn take_keys(items: Stateful<Div>, keys: Option<CollectionKeys>) -> Stateful<Div> {
    let Some(keys) = keys else {
        return items;
    };
    items
        .track_focus(&keys.focus)
        .on_key_down(move |event: &KeyDownEvent, window, cx| {
            let stroke = &event.keystroke;
            if stroke.modifiers.modified() {
                return;
            }
            match stroke.key.as_str() {
                "up" => (keys.on_step)(Step::Previous, window, cx),
                "down" => (keys.on_step)(Step::Next, window, cx),
                "left" if keys.across && keys.focus.is_focused(window) => {
                    (keys.on_step)(Step::Previous, window, cx);
                }
                "right" if keys.across && keys.focus.is_focused(window) => {
                    (keys.on_step)(Step::Next, window, cx);
                }
                "space" if keys.focus.is_focused(window) => match &keys.on_space {
                    Some(space) => space(window, cx),
                    None => return,
                },
                // Of what is inside the items, only the arrows are the list's.
                "home" if keys.focus.is_focused(window) => {
                    (keys.on_step)(Step::First, window, cx);
                }
                "end" if keys.focus.is_focused(window) => {
                    (keys.on_step)(Step::Last, window, cx);
                }
                "enter" => match &keys.on_enter {
                    Some(enter) => enter(window, cx),
                    None => return,
                },
                _ => return,
            }
            cx.stop_propagation();
        })
}

/// What the keys over a collection do, as the screen's help says it:
/// the sentence and the guide section that says more.
#[derive(Clone)]
pub struct KeysHint {
    pub text: SharedString,
    pub section: GuideRef,
}

/// A figure of the page: "Spent in October: $40.70".
pub struct Figure {
    pub label: SharedString,
    pub value: SharedString,
    /// Beside the value: "of 2 in alert".
    pub beside: Option<SharedString>,
    /// Under it: what it is made of, a link to act on it.
    pub line: Option<AnyElement>,
    /// Edges its card when it needs the user.
    pub tone: Option<crate::kit::Tone>,
    /// The figure as a short phrase or chips, for a one-line summary;
    /// without one, the value and the label.
    pub brief: Option<AnyElement>,
}

impl Figure {
    pub fn new(label: impl Into<SharedString>, value: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            value: value.into(),
            beside: None,
            line: None,
            tone: None,
            brief: None,
        }
    }
}

/// Parts of a page under their names: the budgets and the rate table.
pub struct Sections {
    pub items: Vec<Section>,
    /// The one shown when only one is.
    pub selected: usize,
    pub on_pick: OnPick<usize>,
}

pub struct Section {
    pub title: SharedString,
    pub body: AnyElement,
}

/// The selected item's properties.
pub struct Inspector {
    /// The item's name line, with what sits beside it.
    pub title: Option<AnyElement>,
    pub body: Vec<AnyElement>,
    /// Pinned at the bottom: provenance behind "Generation details".
    pub footer: Option<AnyElement>,
    /// The scroll that holds `body` , when the
    /// screen tags controls in it for a tour: the arrangement tracks it where it
    /// scrolls the inspector on its own, beside a grid or under a table.
    pub scroll: Option<ScrollHandle>,
    /// A bar kept in sight at the foot of the item while its body scrolls:
    /// a long form's *Save* (#461). Beside a list, and in Bancada's
    /// inspector column, it stays under the item's scroll; the other
    /// arrangements draw it after the footer, inside what scrolls.
    pub pinned: Option<AnyElement>,
    /// The item's name and what stands beside it on the heading's line,
    /// as data (#401); a style gives it the heading's role.
    pub heading: Option<InspectorHeading>,
    /// The item's properties as sections (#401), after `body`: a style
    /// draws each label, value and action its own way and sets the
    /// sections apart.
    pub sections: Vec<InspectorSection>,
    /// The item as a form (#402), before `body`: its heading with the
    /// *more* menu, then its groups of fields, in the columns the style
    /// gives them.
    pub form: Option<Form>,
    /// What tells the item apart (a character's portrait, #971): over the
    /// form's groups where they stand in one column, at the top of the
    /// second one where there are two. Only with a form.
    pub leads: Vec<AnyElement>,
    /// What takes the room left under all of the above and scrolls on its
    /// own (#706): a transcript too long to draw whole. Only beside a list.
    pub fill: Option<AnyElement>,
    /// The group that starts a second column in a window from 1600 px
    /// (#901), with the ones after it and the body under it; past the last
    /// group, the body alone. The screen says it, so nothing moves to the
    /// other column as the item changes. Only beside a list.
    pub second: Option<usize>,
    /// A collection of the item's own (a source's highlights), after
    /// everything else: it fills the width in a window from 1600 px, and
    /// from 1200 on a page that fills ([`PageRoom::Filled`]).
    pub wide: Vec<AnyElement>,
    /// Where a narrow window has no room for it beside a page
    /// ([`ScreenParts::fill`]), it goes under the page and scrolls with it
    /// (#903), rather than over it behind a button: notes on a text are
    /// read with the text in sight.
    pub under: bool,
    /// What the toolbar's button that opens it is called, where a narrow
    /// window lays it over the collection (#876): what the user does there.
    pub opener: Option<SharedString>,
    /// Whether what leads the screen is in it (a clip to use or not): the
    /// button that opens it leads in its place while it is closed (#879).
    pub decides: bool,
}

/// The line that names the item in the inspector: "Scene 4", its time
/// span in the figures family, and marks about it (*edited*).
pub struct InspectorHeading {
    pub title: SharedString,
    pub figure: Option<SharedString>,
    pub marks: Vec<AnyElement>,
}

/// One section of the inspector: a label with what stands beside it
/// (an info mark), a value on the label's line when the section is a
/// fact ("Place: The bridge"), quiet actions at the line's end, and its
/// body under them.
#[derive(Default)]
pub struct InspectorSection {
    pub label: Option<SharedString>,
    pub value: Option<SharedString>,
    /// After the label or the value: an info mark, a chip.
    pub beside: Vec<AnyElement>,
    /// At the end of the label's line.
    pub actions: Vec<AnyElement>,
    pub body: Vec<AnyElement>,
    /// Whether a hairline sets it apart from the section before it.
    pub ruled: bool,
    /// Whether it goes in the second column where the open item has two
    /// beside its pictures (#985). With no section that says so, the first
    /// half of them take the first column.
    pub second: bool,
    /// What a tour lights the whole section as.
    pub anchor: Option<TourAnchor>,
}

impl InspectorSection {
    /// A section named `label`.
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: Some(label.into()),
            ..Self::default()
        }
    }

    /// A section without a line of its own: what it holds says what it is.
    pub fn of(body: impl IntoIterator<Item = AnyElement>) -> Self {
        Self {
            body: body.into_iter().collect(),
            ..Self::default()
        }
    }

    pub fn value(mut self, value: impl Into<SharedString>) -> Self {
        self.value = Some(value.into());
        self
    }

    pub fn beside(mut self, element: impl IntoElement) -> Self {
        self.beside.push(element.into_any_element());
        self
    }

    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    pub fn body(mut self, element: impl IntoElement) -> Self {
        self.body.push(element.into_any_element());
        self
    }

    /// A part of the body that is there only at times.
    pub fn children_body(mut self, element: Option<impl IntoElement>) -> Self {
        self.body.extend(element.map(IntoElement::into_any_element));
        self
    }

    pub fn ruled(mut self) -> Self {
        self.ruled = true;
        self
    }

    /// In the second of an open item's two columns.
    pub fn second(mut self) -> Self {
        self.second = true;
        self
    }

    pub fn anchor(mut self, anchor: TourAnchor) -> Self {
        self.anchor = Some(anchor);
        self
    }
}

impl Inspector {
    pub fn new(body: Vec<AnyElement>) -> Self {
        Self {
            title: None,
            body,
            footer: None,
            scroll: None,
            pinned: None,
            heading: None,
            sections: Vec::new(),
            form: None,
            leads: Vec::new(),
            fill: None,
            second: None,
            wide: Vec::new(),
            under: false,
            opener: None,
            decides: false,
        }
    }

    /// Names the button that opens it in a narrow window.
    pub fn opened_by(mut self, name: impl Into<SharedString>) -> Self {
        self.opener = Some(name.into());
        self
    }

    /// The button that opens it leads, by a name of its own, while it is
    /// closed.
    pub fn decides(mut self, name: impl Into<SharedString>) -> Self {
        self.opener = Some(name.into());
        self.decides = true;
        self
    }

    /// Starts a second column at `group` where the window has room for two
    /// ([`Inspector::second`]).
    pub fn second_from(mut self, group: usize) -> Self {
        self.second = Some(group);
        self
    }

    /// An inspector that is a form, with what follows its groups (the
    /// item's pictures, a panel of its own) and the bar that keeps *Save*
    /// in sight.
    pub fn of_form(form: Form, body: Vec<AnyElement>, pinned: Option<AnyElement>) -> Self {
        Self {
            form: Some(form),
            pinned,
            ..Self::new(body)
        }
    }

    /// Puts `parts` before the form's groups ([`Inspector::leads`]).
    pub fn leading_with(mut self, parts: Vec<AnyElement>) -> Self {
        self.leads = parts;
        self
    }

    /// An inspector of sections under a heading.
    pub fn of_sections(heading: InspectorHeading, sections: Vec<InspectorSection>) -> Self {
        Self {
            heading: Some(heading),
            sections,
            ..Self::new(Vec::new())
        }
    }
}

/// The app-wide navigation: the project's places, the global library and
/// the pinned ones,
/// where the user is, the month's spend and the job count, and what
/// picking a place does.
pub struct Navigation {
    pub groups: Vec<NavGroup>,
    pub pinned: Vec<NavItem>,
    pub current: Destination,
    /// Whether the jobs panel is open beside the screen.
    pub jobs_open: bool,
    /// The places' scroll, when an arrangement scrolls them; the shell keeps it.
    pub scroll: ScrollHandle,
    /// Where the open place's row is in that scroll; the shell keeps it.
    pub open_row: Rc<OpenRow>,
    /// Jobs queued or running.
    pub jobs: usize,
    /// This month's spend, formatted.
    pub spent: Option<SharedString>,
    /// The jobs as a line: "2 jobs running".
    pub jobs_line: SharedString,
    /// The budgets' use, when any is set: percent and its line.
    pub budgets: Option<BudgetMeter>,
    pub on_pick: OnPick<Destination>,
    /// What each row holds the keyboard with, by its entry's first place,
    /// from the first row to the last ([`Navigation::held`]).
    pub stops: Vec<(Destination, FocusHandle)>,
}

/// The row of the open place among those that scroll.
#[derive(Default)]
pub struct OpenRow {
    /// Where it was drawn in this frame.
    pub at: Cell<Option<Bounds<Pixels>>>,
    /// The place and the height it was last brought into view for: after
    /// that the scroll is the user's.
    pub kept: Cell<Option<(Destination, Pixels)>>,
}

impl Navigation {
    /// What `item`'s row holds the keyboard with.
    pub fn stop(&self, item: &NavItem) -> Option<FocusHandle> {
        let mut stops = self.stops.iter();
        stops.find_map(|(home, stop)| (*home == item.home).then(|| stop.clone()))
    }

    /// What the rows hold the keyboard with, from the first to the last.
    pub fn stops_in_order(&self) -> Vec<FocusHandle> {
        self.stops.iter().map(|(_, stop)| stop.clone()).collect()
    }

    /// The navigation with its rows held by `handles`, one for each place:
    /// one Tab stop, on the place on screen (#937).
    pub fn held(mut self, handles: &[FocusHandle], window: &Window) -> Self {
        let places = self.groups.iter().flat_map(|group| &group.places);
        let rows: Vec<&NavItem> = places.chain(&self.pinned).collect();
        let current = rows.iter().position(|item| item.holds(self.current));
        let homes: Vec<Destination> = rows.iter().map(|item| item.home).collect();
        let holds = homes.iter().map(|home| handles[*home as usize].clone());
        let holds = crate::kit::group::one_stop(holds.collect(), current, window);
        self.stops = homes.into_iter().zip(holds).collect();
        self
    }

    /// Where the navigation is a menu open over the screen, Tab goes
    /// through its rows one by one.
    pub fn each_a_stop(&mut self) {
        for (_, stop) in &mut self.stops {
            *stop = stop.clone().tab_stop(true);
        }
    }
}

/// A section and its entries.
pub struct NavGroup {
    pub section: NavSection,
    pub label: SharedString,
    pub places: Vec<NavItem>,
}

/// An entry of the navigation.
pub struct NavItem {
    /// Where a click goes: the entry's place, or the tab last shown under
    /// it.
    pub place: Destination,
    /// The entry's first place: its icon and its id.
    pub home: Destination,
    /// Every place the entry shows; it reads as current on any of them.
    pub places: &'static [Destination],
    pub label: SharedString,
    /// What the entry counts, shown at its right: the ideas waiting on
    /// Ideas, the videos in progress on Videos. `None` where nothing is
    /// counted, and for a count of zero.
    pub count: Option<SharedString>,
    /// What the count means, for its tooltip: "Ideas waiting for you: 5".
    pub count_line: Option<SharedString>,
}

impl NavItem {
    fn of(bardo: &Bardo, place: Destination) -> Self {
        Self {
            place,
            home: place,
            places: std::slice::from_ref(
                Destination::ALL
                    .iter()
                    .find(|p| **p == place)
                    .expect("every place is listed"),
            ),
            label: tr(bardo, Text::DestinationName(place)),
            count: None,
            count_line: None,
        }
    }

    fn entry(bardo: &Bardo, entry: NavEntry, last: Destination) -> Self {
        let places = entry.places();
        Self {
            place: if places.contains(&last) {
                last
            } else {
                places[0]
            },
            home: places[0],
            places,
            label: tr(bardo, Text::NavEntryName(entry)),
            count: None,
            count_line: None,
        }
    }

    /// Whether `current` is one of its places.
    pub fn holds(&self, current: Destination) -> bool {
        self.places.contains(&current)
    }

    /// Shows `count` at the entry's right, with `line` saying what it
    /// counts; nothing for a count of zero.
    pub fn counted(&mut self, count: usize, line: SharedString) {
        if count > 0 {
            self.count = Some(count.to_string().into());
            self.count_line = Some(line);
        }
    }
}

impl Navigation {
    /// The places as `bardo_app` groups them, with nothing counted yet;
    /// `last` is the place last shown under an entry with tabs.
    pub fn new(
        bardo: &Bardo,
        current: Destination,
        last: impl Fn(NavEntry) -> Destination,
        on_pick: impl Fn(Destination, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            groups: Destination::SECTIONS
                .iter()
                .map(|(section, entries)| NavGroup {
                    section: *section,
                    label: tr(bardo, Text::NavSectionName(*section)),
                    places: entries
                        .iter()
                        .map(|entry| NavItem::entry(bardo, *entry, last(*entry)))
                        .collect(),
                })
                .collect(),
            pinned: Destination::PINNED
                .iter()
                .map(|place| NavItem::of(bardo, *place))
                .collect(),
            current,
            jobs_open: false,
            scroll: ScrollHandle::new(),
            open_row: Rc::default(),
            stops: Vec::new(),
            jobs: 0,
            spent: None,
            jobs_line: tr(bardo, Text::StatusNoJobs),
            budgets: None,
            on_pick: Rc::new(on_pick),
        }
    }
}

/// How this month's budgets stand together.
pub struct BudgetMeter {
    /// The tone of budgets that warn or are reached; `None` under them.
    pub tone: Option<crate::kit::Tone>,
    /// "86% of this month's budgets".
    pub line: SharedString,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Issue #640: a placeholder at a picture's size shows the first
    /// letter of the video's title, in capitals; what is no letter or
    /// figure is passed over, and a title without one shows none.
    #[test]
    fn a_placeholder_shows_the_first_letter_of_the_title() {
        let initial = |title: &str| Miniature::default().titled(title).initial;
        assert_eq!(initial("the probe").as_deref(), Some("T"));
        assert_eq!(initial("¿Órbita?").as_deref(), Some("Ó"));
        assert_eq!(initial("13 voices").as_deref(), Some("1"));
        assert_eq!(initial("…"), None);
        assert_eq!(initial(""), None);
    }

    const NUMBERS: GuideRef = GuideRef {
        page: "performance-metrics",
        section: "numbers",
    };
    const DROPS: GuideRef = GuideRef {
        page: "performance-metrics",
        section: "drops",
    };

    #[test]
    fn sentences_in_a_row_about_one_section_share_its_link() {
        let mut help = Help::default();
        help.explain("What the screen is for.", None);
        help.explain_all([
            ("RPM: per 1,000 views.".into(), NUMBERS),
            ("CPM: per 1,000 impressions.".into(), NUMBERS),
            ("The steepest drops.".into(), DROPS),
            ("Retention: who still watches.".into(), NUMBERS),
        ]);
        let links: Vec<Option<GuideRef>> = help.lines.iter().map(|line| line.section).collect();
        // The link stands under the last sentence of a run, and a section
        // that comes back later has its link again.
        assert_eq!(
            links,
            [None, None, Some(NUMBERS), Some(DROPS), Some(NUMBERS)]
        );
        assert_eq!(help.lines[1].text, "RPM: per 1,000 views.");
    }
}
