//! What a video shows of running ahead (#506): the run form, the strip
//! across its stages while one goes and after it ended, and the list of
//! what nobody looked at yet. The Videos screen puts them on itself; what a
//! run ahead does, and every word about it, comes from `bardo_app`.

#[cfg(test)]
mod form_tests;
mod posting;

use bardo_app::bardo_domain::{
    CandidateId, DossierEntryId, GenerationId, HaltReason, Mark, Marks, Network, POSTING_STATEMENT,
    RISK_STATEMENT, RenderId, ResearchDepth, RunAheadChoices, RunState, UnseenKind, UnseenThing,
    VideoProjectId,
};
use bardo_app::{
    Bardo, ExtraLack, RunAheadError, RunEstimate, RunExtra, RunForm, RunNow, RunOrder, RunPostRow,
    RunRefusal, RunView, Stage, Text, UnseenItem, UnseenList, WayOut,
};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{Disableable as _, IconName, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Entity, EventEmitter, FocusHandle, KeyDownEvent,
    PathPromptOptions, SharedString, Subscription, Task, Window, div,
};

use crate::appearance::look;
use crate::kit::Scrolls as _;
use crate::kit::{self, TextRoles as _, Tone};
use crate::miniatures::MiniatureLoader;
use crate::parts::{Action, Attention, Notice};
use crate::projects::found_scenes::reuse_notice;
use crate::shell::tr;
use posting::PostFields;

/// What the screen does about a run ahead.
pub enum RunAheadEvent {
    /// One started, went on, was stopped or closed, or something was
    /// marked seen.
    Changed,
    /// *Open*, on something unseen: the stage it is shown in, and what to
    /// pick there.
    Open(Stage, Option<UnseenPick>),
}

/// Where on its stage an unseen thing is looked at.
#[derive(Clone, Copy)]
pub enum UnseenPick {
    Scene(usize),
    /// The network this file was rendered for.
    File(RenderId),
    /// The network this post is for.
    Post(Network),
    /// An entry of the dossier, on its own tab.
    Entry(DossierEntryId),
    /// Found media, on the dossier's Media tab.
    Found(CandidateId),
    /// The music's card, under the script.
    Music,
    /// The thumbnail's card, on YouTube's post.
    Thumbnail,
}

impl UnseenPick {
    fn of(item: &UnseenItem) -> Option<Self> {
        match item.thing.kind {
            UnseenKind::Render => Some(Self::File(item.thing.id.into())),
            UnseenKind::PostText(network) => Some(Self::Post(network)),
            UnseenKind::Post => item.network.map(Self::Post),
            UnseenKind::DossierEntry => Some(Self::Entry(item.thing.id.into())),
            UnseenKind::FoundMedia => Some(Self::Found(item.thing.id.into())),
            UnseenKind::Music => Some(Self::Music),
            UnseenKind::Thumbnail => Some(Self::Thumbnail),
            _ => item.scene.map(Self::Scene),
        }
    }
}

/// Tells `thing` from every other on screen: the post texts of a video come
/// from one generation, so its id alone does not.
fn thing_key(thing: UnseenThing) -> String {
    format!("{}-{}", thing.kind.code(), thing.id)
}

/// How high a picture stands in the unseen list (px at 100% interface
/// size).
const UNSEEN_PICTURE: f32 = 54.;
/// The same for an upright video's, whose pictures are narrow.
const UNSEEN_UPRIGHT: f32 = 80.;

/// The run form, while open.
struct OpenForm {
    form: RunForm,
    choices: RunAheadChoices,
    accepted: bool,
    /// The networks whose account the user ticked for posting.
    post_to: Vec<Network>,
    /// The posting statement's own tick. It goes with what the statement
    /// said: a change of what gets posted takes it off.
    posting_accepted: bool,
    /// What it would spend and where it would halt; the error when the cap
    /// typed is none.
    estimate: Result<RunEstimate, Text>,
    error: Option<Text>,
}

impl OpenForm {
    /// The choices the risk statement has a line for, as they would be made.
    fn risks(&self) -> [bool; 3] {
        let made = self.form.with_extras(self.choices);
        [made.found_media, made.music, made.thumbnail]
    }

    /// Takes the tick off the risk statement when it says more than `before`.
    fn ask_again(&mut self, before: [bool; 3]) {
        let more = (self.risks().into_iter().zip(before)).any(|(now, before)| now && !before);
        self.accepted &= !more;
    }
}

/// Whether the posting statement still says what it said of each network
/// ticked: it names the channel and how each post is seen.
fn same_posts(ticked: &[Network], before: &[RunPostRow], now: &[RunPostRow]) -> bool {
    (ticked.iter()).all(|network| {
        let of = |row: &&RunPostRow| row.network == *network;
        before.iter().find(of) == now.iter().find(of)
    })
}

/// The dialog over the video.
enum Dialog {
    Form(Box<OpenForm>),
    /// The unseen list; whether *Mark all seen* asks.
    Unseen {
        asking: bool,
    },
}

pub struct RunAheadPanel {
    bardo: Entity<Bardo>,
    video: Option<VideoProjectId>,
    /// The video shows *Run ahead…*.
    offered: bool,
    /// Why it cannot start now: the button is off, and says it.
    refused: Option<RunRefusal>,
    /// The project's folder is being located.
    locating: Option<Task<()>>,
    view: Option<RunView>,
    unseen: UnseenList,
    /// The miniatures of what the unseen list shows a picture of.
    miniatures: MiniatureLoader,
    dialog: Option<Dialog>,
    /// Why the last thing done about it did not work.
    error: Option<Text>,
    /// The spend cap, as the form's user types it.
    cap: Entity<InputState>,
    /// The stages of the video that hold edits not saved.
    unsaved: Vec<Stage>,
    /// The typed settings of the posts.
    post_fields: PostFields,
    focus: FocusHandle,
    _typed: Subscription,
}

/// How many notes the checks of what `stage` made left open, in words: a
/// line for each check that left any.
fn open_notes(bardo: &Bardo, stage: Stage, unseen: &UnseenList) -> Vec<SharedString> {
    let checks = match stage {
        Stage::Dossier => vec![(
            unseen.entry_findings,
            Text::DossierReviewUnseenOne,
            Text::DossierReviewUnseen,
        )],
        Stage::Script => vec![(
            unseen.findings,
            Text::ScriptReviewUnseenOne,
            Text::ScriptReviewUnseen,
        )],
        Stage::Scenes => vec![
            (
                unseen.plan_findings,
                Text::PlanReviewUnseenOne,
                Text::PlanReviewUnseen,
            ),
            (
                unseen.picture_findings,
                Text::PictureReviewUnseenOne,
                Text::PictureReviewUnseen,
            ),
            (
                unseen.custom_findings,
                Text::UnseenCustomFindingsOne,
                Text::UnseenCustomFindings,
            ),
            (
                unseen.custom_flags,
                Text::UnseenCustomFlagsOne,
                Text::UnseenCustomFlags,
            ),
            (
                unseen.three_d_flags,
                Text::UnseenThreeDFlagsOne,
                Text::UnseenThreeDFlags,
            ),
        ],
        Stage::Clips => vec![(
            unseen.clip_findings,
            Text::ClipReviewUnseenOne,
            Text::ClipReviewUnseen,
        )],
        Stage::Publish => vec![(
            unseen.post_findings,
            Text::PostReviewUnseenOne,
            Text::PostReviewUnseen,
        )],
        _ => Vec::new(),
    };
    checks
        .into_iter()
        .filter_map(|(n, one, many)| match n {
            0 => None,
            1 => Some(tr(bardo, one)),
            n => Some(SharedString::from(
                bardo.text_with(many, &[("n", &n.to_string())]),
            )),
        })
        .collect()
}

impl EventEmitter<RunAheadEvent> for RunAheadPanel {}

/// A caption over a part of the form.
fn part(name: SharedString, cx: &App) -> gpui_kit::Div {
    div()
        .text_caption()
        .font_semibold()
        .text_color(look(cx).tokens.text2)
        .child(name)
}

/// The lines of a statement the user accepts.
fn statement(lines: Vec<String>, cx: &App) -> AnyElement {
    let lines = lines.into_iter().map(|line| {
        h_flex()
            .items_start()
            .gap_2()
            .text_body()
            .child(div().flex_none().child("•"))
            .child(div().flex_1().min_w_0().child(SharedString::from(line)))
    });
    kit::well(cx)
        .p_3()
        .gap_2()
        .children(lines)
        .into_any_element()
}

/// A checkbox with a line under it.
fn ticked(checkbox: impl IntoElement, hint: Option<SharedString>, cx: &App) -> gpui_kit::Div {
    v_flex()
        .gap_1()
        .child(checkbox)
        .children(hint.map(|hint| kit::field_note(hint, cx).pl_6()))
}

/// To the key a choice is off for want of, under it.
fn to_key(id: &'static str, extra: RunExtra, bardo: &Bardo) -> Option<impl IntoElement> {
    let Some(ExtraLack::Key(provider)) = extra.lacks else {
        return None;
    };
    let ways = kit::ways_to([WayOut::Key(provider)], id, bardo)?;
    Some(ways.pl_6())
}

impl RunAheadPanel {
    pub fn new(bardo: Entity<Bardo>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let no_cap = tr(bardo.read(cx), Text::SpendCapPlaceholder);
        let cap = cx.new(|cx| InputState::new(window, cx).placeholder(no_cap));
        let typed = cx.subscribe(&cap, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.estimate_again(cx);
                cx.notify();
            }
        });
        let post_fields = PostFields::new(window, cx);
        Self {
            bardo,
            unsaved: Vec::new(),
            video: None,
            offered: false,
            refused: None,
            locating: None,
            view: None,
            unseen: UnseenList::default(),
            miniatures: MiniatureLoader::default(),
            dialog: None,
            error: None,
            cap,
            post_fields,
            focus: cx.focus_handle(),
            _typed: typed,
        }
    }

    /// Reads `video`'s run ahead again, and with it the form that is open;
    /// another video closes the dialog.
    pub fn show(&mut self, video: Option<VideoProjectId>, cx: &mut Context<Self>) {
        if self.video != video {
            self.video = video;
            self.dialog = None;
            self.error = None;
        }
        let bardo = self.bardo.read(cx);
        self.offered = video.is_some_and(|video| bardo.run_ahead_offered(video));
        self.refused = video.filter(|_| self.offered).and_then(|video| {
            bardo.run_ahead_refusal(video).unwrap_or_else(|error| {
                tracing::warn!(%error, "could not read whether a video runs ahead");
                None
            })
        });
        self.view = video.and_then(|video| {
            bardo.run_ahead(video).unwrap_or_else(|error| {
                tracing::warn!(%error, "could not read a run ahead");
                None
            })
        });
        self.unseen = video
            .map(|video| {
                bardo.unseen_list(video).unwrap_or_else(|error| {
                    tracing::warn!(%error, "could not read what is unseen");
                    UnseenList::default()
                })
            })
            .unwrap_or_default();
        match self.dialog {
            Some(Dialog::Unseen { .. }) => self.want_miniatures(cx),
            Some(Dialog::Form(_)) => self.read_form_again(cx),
            None => {}
        }
        cx.notify();
    }

    /// The open form, after something it asks about may have changed: it
    /// sends the user to switch a bank on, save a key or connect an account.
    /// What was chosen stays, but for what the video no longer has.
    fn read_form_again(&mut self, cx: &mut Context<Self>) {
        let (Some(video), Some(Dialog::Form(open))) = (self.video, self.dialog.as_mut()) else {
            return;
        };
        let form = match self.bardo.read(cx).run_ahead_form(video) {
            Ok(form) if form.refusal.is_some() => {
                // The video says why.
                self.dialog = None;
                return;
            }
            Ok(form) => form,
            Err(error) => {
                tracing::warn!(%error, "could not read the form of a run ahead again");
                return;
            }
        };
        if form == open.form {
            return;
        }
        let before = open.risks();
        // The stage chosen is done: another one pays for what nobody accepted.
        if !form.last_stages.contains(&open.choices.last) {
            open.choices.last = form.choices.last;
            open.accepted = false;
        }
        // A choice that could not be made starts as in a form just opened.
        let lacked = |extra: Option<RunExtra>| extra.is_none_or(|it| it.lacks.is_some());
        if lacked(open.form.music) {
            open.choices.music |= form.choices.music;
        }
        if lacked(open.form.thumbnail) {
            open.choices.thumbnail |= form.choices.thumbnail;
        }
        open.posting_accepted &= same_posts(&open.post_to, &open.form.post_rows, &form.post_rows);
        open.post_to.retain(|network| {
            let mut rows = form.post_rows.iter();
            rows.any(|row| row.network == *network && row.block.is_none())
        });
        open.form = form;
        open.ask_again(before);
        self.estimate_again(cx);
    }

    /// Has the miniatures the open list shows made in the background.
    fn want_miniatures(&mut self, cx: &mut Context<Self>) {
        let pictures: Vec<_> = self
            .unseen
            .items
            .iter()
            .filter_map(|item| item.picture.clone())
            .collect();
        let bardo = self.bardo.clone();
        self.miniatures
            .want(pictures, &bardo, |this: &mut Self| &mut this.miniatures, cx);
    }

    pub fn unseen(&self) -> &UnseenList {
        &self.unseen
    }

    /// Whether the header shows *Run ahead…*.
    pub fn offered(&self) -> bool {
        self.offered
    }

    /// Why *Run ahead…* is off, for its tooltip.
    pub fn refused(&self, cx: &App) -> Option<SharedString> {
        self.refused
            .map(|refusal| tr(self.bardo.read(cx), refusal.message()))
    }

    /// *Run ahead…*: the form over the video, unless it cannot start.
    pub fn open_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(video) = self.video else {
            return;
        };
        self.error = None;
        match self.bardo.read(cx).run_ahead_form(video) {
            // Said on the video, never in a dialog with nothing to do in it.
            Ok(form) if form.refusal.is_some() => self.refused = form.refusal,
            Ok(form) => {
                let cap = form
                    .cap
                    .map(|cap| self.bardo.read(cx).amount_typed(cap))
                    .unwrap_or_default();
                self.cap
                    .update(cx, |input, cx| input.set_value(cap, window, cx));
                self.fill_post_fields(&form.choices.posting, window, cx);
                self.dialog = Some(Dialog::Form(Box::new(OpenForm {
                    choices: form.choices,
                    form,
                    accepted: false,
                    post_to: Vec::new(),
                    posting_accepted: false,
                    estimate: Err(Text::RunAheadNotSaved),
                    error: None,
                })));
                self.estimate_again(cx);
                window.focus(&self.focus, cx);
            }
            Err(error) => self.error = Some(error.message()),
        }
        cx.notify();
    }

    /// The unseen list over the video.
    pub fn open_unseen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.want_miniatures(cx);
        self.dialog = Some(Dialog::Unseen { asking: false });
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.dialog = None;
        cx.notify();
    }

    fn estimate_again(&mut self, cx: &mut Context<Self>) {
        let typed = self.cap.read(cx).value().to_string();
        if let (Some(video), Some(Dialog::Form(open))) = (self.video, self.dialog.as_mut()) {
            open.estimate = self
                .bardo
                .read(cx)
                .run_ahead_estimate(video, &open.form.with_extras(open.choices), &typed)
                .map_err(|error| error.message());
        }
    }

    /// Changes a choice of the form.
    fn choose(&mut self, change: impl FnOnce(&mut RunAheadChoices), cx: &mut Context<Self>) {
        if let Some(Dialog::Form(open)) = self.dialog.as_mut() {
            change(&mut open.choices);
            open.error = None;
            self.estimate_again(cx);
            cx.notify();
        }
    }

    /// The same for one the risk statement speaks of: when it comes to say
    /// more, the tick under it goes, and is asked for again.
    fn choose_risk(&mut self, change: impl FnOnce(&mut RunAheadChoices), cx: &mut Context<Self>) {
        let risks = |this: &Self| match &this.dialog {
            Some(Dialog::Form(open)) => open.risks(),
            _ => [false; 3],
        };
        let before = risks(self);
        self.choose(change, cx);
        if let Some(Dialog::Form(open)) = self.dialog.as_mut() {
            open.ask_again(before);
        }
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        let (Some(video), Some(Dialog::Form(open))) = (self.video, self.dialog.as_mut()) else {
            return;
        };
        let order = RunOrder {
            choices: open.choices,
            cap: Some(self.cap.read(cx).value().to_string()),
            accepted: open.accepted.then_some(RISK_STATEMENT),
            post_to: open.post_to.clone(),
            posting_accepted: open.posting_accepted.then_some(POSTING_STATEMENT),
        };
        match self.bardo.read(cx).start_run_ahead(video, &order) {
            Ok(_) => {
                self.dialog = None;
                self.changed(cx);
            }
            Err(error) => {
                open.error = Some(error.message());
                cx.notify();
            }
        }
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        self.show(self.video, cx);
        cx.emit(RunAheadEvent::Changed);
    }

    /// Runs what a button of the strip does.
    fn act(
        &mut self,
        act: impl FnOnce(&Bardo, VideoProjectId) -> Result<(), RunAheadError>,
        cx: &mut Context<Self>,
    ) {
        let Some(video) = self.video else {
            return;
        };
        self.error = act(self.bardo.read(cx), video)
            .err()
            .map(|error| error.message());
        self.changed(cx);
    }

    pub fn mark_seen(&mut self, things: Vec<UnseenThing>, cx: &mut Context<Self>) {
        self.act(|bardo, video| Ok(bardo.mark_seen(video, &things)?), cx);
        if let Some(Dialog::Unseen { asking }) = self.dialog.as_mut() {
            *asking = false;
        }
    }

    /// *Unseen: 3*, which opens the list; `None` when everything was seen.
    fn unseen_action(&self, cx: &mut Context<Self>) -> Option<Action> {
        let count = self.unseen.items.len();
        let open = cx.listener(|this, _: &ClickEvent, window, cx| this.open_unseen(window, cx));
        (count > 0).then(|| {
            Action::on(
                "run-ahead-unseen",
                self.bardo
                    .read(cx)
                    .text_with(Text::UnseenCount, &[("n", &count.to_string())]),
                kit::Rank::Secondary,
                open,
            )
        })
    }

    /// How many things of the video nobody looked at, before its post goes
    /// out or its export is made, with a way to their list. It keeps
    /// nothing from going.
    pub fn unseen_notice(&self, id: &'static str, cx: &mut Context<Self>) -> Option<Notice> {
        let open = cx.listener(|this, _: &ClickEvent, window, cx| this.open_unseen(window, cx));
        let count = self.unseen.items.len();
        let bardo = self.bardo.read(cx);
        let says = bardo.unseen_before_posting(count)?;
        let short = bardo.text_with(Text::AttentionUnseen, &[("n", &count.to_string())]);
        Some(
            Notice::new(id, Tone::Info, short, says)
                .news()
                .action(Action::on(
                    id,
                    tr(bardo, Text::UnseenSeeList),
                    kit::Rank::Quiet,
                    open,
                )),
        )
    }

    /// Whether something of a `kind` that a run ahead made is unseen.
    pub fn holds_unseen(&self, kind: UnseenKind) -> bool {
        (self.unseen.items.iter()).any(|item| item.thing.kind == kind)
    }

    /// The one thing of a `kind` a run ahead made, where the stage shows it:
    /// *Unseen* and what marks it seen.
    pub fn unseen_mark(&self, kind: UnseenKind, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.unseen_marks(|item| item.thing.kind == kind, false, cx)
    }

    /// The one thing of a `kind`, for the attention line: what the unseen
    /// list calls it, and what marks it seen.
    pub fn unseen_as_notice(&self, kind: UnseenKind, cx: &mut Context<Self>) -> Option<Notice> {
        let item = (self.unseen.items.iter()).find(|item| item.thing.kind == kind)?;
        let thing = item.thing;
        let bardo = self.bardo.read(cx);
        let says = format!("{}: {}", bardo.text(Text::UnseenLabel), item.label);
        Some(
            Notice::brief(format!("unseen-{}", kind.code()), Tone::Info, says)
                .news()
                .action(Action::on(
                    SharedString::from(format!("seen-{}", thing_key(thing))),
                    tr(bardo, Text::UnseenMark),
                    kit::Rank::Quiet,
                    cx.listener(move |this, _: &ClickEvent, _, cx| this.mark_seen(vec![thing], cx)),
                )),
        )
    }

    /// The same for the picture or the clip of scene `index`.
    pub fn scene_unseen_mark(
        &self,
        kind: UnseenKind,
        index: usize,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        self.unseen_marks(
            |item| item.thing.kind == kind && item.scene == Some(index),
            true,
            cx,
        )
    }

    /// The same for the portrait `generation` made.
    pub fn portrait_unseen_mark(
        &self,
        generation: GenerationId,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let portrait = UnseenThing::made(UnseenKind::Portrait, generation);
        self.unseen_marks(|item| item.thing == portrait, true, cx)
    }

    /// The same for the rendered file `render`.
    pub fn render_unseen_mark(
        &self,
        render: RenderId,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let file = UnseenThing::render(render);
        self.unseen_marks(|item| item.thing == file, false, cx)
    }

    fn unseen_marks(
        &self,
        of: impl Fn(&UnseenItem) -> bool,
        // Beside a heading with little room, *Mark seen* is an icon.
        narrow: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let things: Vec<UnseenThing> = self
            .unseen
            .items
            .iter()
            .filter(|item| of(item))
            .map(|item| item.thing)
            .collect();
        let id = SharedString::from(format!("seen-{}", thing_key(*things.first()?)));
        let seen =
            cx.listener(move |this, _: &ClickEvent, _, cx| this.mark_seen(things.clone(), cx));
        let bardo = self.bardo.read(cx);
        let label = tr(bardo, Text::UnseenMark);
        let mark = if narrow {
            kit::icon_button(id, IconName::Check, label, kit::Rank::Quiet)
                .on_click(seen)
                .into_any_element()
        } else {
            kit::button(id, label, kit::Rank::Quiet)
                .on_click(seen)
                .into_any_element()
        };
        // The two stay on one line: a heading without room for them wraps.
        Some(
            kit::buttons()
                .flex_nowrap()
                .flex_none()
                .child(kit::chip(Tone::Info, tr(bardo, Text::UnseenLabel), cx))
                .child(mark)
                .into_any_element(),
        )
    }

    /// Why the last thing done about the run ahead did not work.
    pub fn refusal(&self, cx: &App) -> Option<AnyElement> {
        self.error
            .map(|error| kit::said(Tone::Danger, error, self.bardo.read(cx), cx).into_any_element())
    }

    /// What the video's attention line starts with: what its run ahead
    /// does, or how it ended and what to do about it, and *Unseen* once
    /// it is over.
    pub fn attention(&self, cx: &mut Context<Self>) -> Attention {
        let going = (self.view.as_ref()).is_some_and(|view| view.run.is_going());
        Attention {
            unseen: (!going).then(|| self.unseen_action(cx)).flatten(),
            notices: (self.run_notice(cx).into_iter())
                .chain(self.refused_notice(cx))
                .collect(),
            ..Attention::default()
        }
    }

    /// Why the video cannot run ahead, with the way out when there is one.
    /// An archived video says so by itself, with its own way out.
    fn refused_notice(&self, cx: &mut Context<Self>) -> Option<Notice> {
        let refusal = self
            .refused
            .filter(|refusal| *refusal != RunRefusal::Archived)?;
        let locate = cx.listener(|this, _: &ClickEvent, window, cx| this.locate(window, cx));
        let bardo = self.bardo.read(cx);
        let away = refusal == RunRefusal::FolderAway;
        let tone = if away { Tone::Warning } else { Tone::Info };
        let notice = Notice::brief("run-ahead-off", tone, tr(bardo, refusal.message())).leading();
        // A loose video is in no project's folder: nothing to locate.
        let project = bardo.open_project().ok().flatten();
        Some(match project.filter(|_| away) {
            Some(_) => notice.action(Action::on(
                "run-ahead-locate",
                tr(bardo, Text::LocateFolder),
                kit::Rank::Secondary,
                locate,
            )),
            None => notice,
        })
    }

    /// Asks for the open project's folder, found again after it moved; the
    /// disk is read in the background (#348).
    fn locate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        let Some(project) = bardo.open_project().ok().flatten() else {
            return;
        };
        let desk = bardo.folder_desk();
        let asked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(tr(bardo, Text::LocateFolderPrompt)),
        });
        self.error = None;
        self.locating = Some(cx.spawn_in(window, async move |this, cx| {
            let problem = match asked.await {
                Ok(Ok(Some(paths))) => {
                    let Some(folder) = paths.into_iter().next() else {
                        return;
                    };
                    cx.background_executor()
                        .spawn(async move { desk.locate(project.id, &folder) })
                        .await
                        .err()
                        .map(|error| error.message())
                }
                Ok(Ok(None)) | Err(_) => return,
                Ok(Err(_)) => Some(Text::FileDialogFailed),
            };
            let _ = this.update(cx, |this, cx| {
                this.locating = None;
                this.bardo.update(cx, |bardo, cx| {
                    bardo.folders_changed();
                    cx.notify();
                });
                this.error = problem;
                this.changed(cx);
            });
        }));
    }

    fn run_notice(&self, cx: &mut Context<Self>) -> Option<Notice> {
        let view = self.view.as_ref()?;
        let going = view.run.is_going();
        let stop = cx.listener(|this, _: &ClickEvent, _, cx| {
            this.act(|bardo, video| Ok(bardo.stop_run_ahead(video)?), cx)
        });
        let go_on = cx.listener(|this, _: &ClickEvent, _, cx| {
            this.act(|bardo, video| bardo.continue_run_ahead(video), cx)
        });
        let close = cx.listener(|this, _: &ClickEvent, _, cx| {
            this.act(|bardo, video| Ok(bardo.close_run_ahead(video)?), cx)
        });
        let bardo = self.bardo.read(cx);
        let notice = |tone, says: String| Notice::brief("run-ahead", tone, says);
        let (notice, detail) = match (&view.run.state, &view.now) {
            (RunState::Going, now) => {
                let says = bardo.text_with(
                    Text::RunAheadStripGoing,
                    &[("stage", &bardo.text(Text::StageName(view.run.choices.last)))],
                );
                let notice = notice(Tone::Info, says);
                let notice = match now {
                    Some(
                        RunNow::Step(..)
                        | RunNow::Checking
                        | RunNow::CheckingPosts
                        | RunNow::MakingThumbnail,
                    ) => notice.working(),
                    _ => notice.news(),
                };
                let detail = (now.as_ref())
                    .map(|now| bardo.run_now_line(now))
                    .unwrap_or_default();
                (notice, detail)
            }
            (RunState::Halted(halt), _) => {
                let tone = match halt.reason {
                    HaltReason::Stopped => Tone::Info,
                    HaltReason::JobFailed => Tone::Danger,
                    _ => Tone::Warning,
                };
                let says = bardo.text_with(
                    Text::RunAheadStripHalted,
                    &[("reason", &bardo.run_halt_title(halt, view.job.as_deref()))],
                );
                (
                    notice(tone, says),
                    bardo.run_halt_detail(halt, view.job.as_deref()),
                )
            }
            (RunState::Reached, _) => {
                let says = bardo.run_reached_text(&view.run);
                let notice = if bardo.run_fell_short(&view.run) {
                    notice(Tone::Warning, says)
                } else {
                    notice(Tone::Success, says).news()
                };
                (notice, bardo.run_reached_hint(&view.run))
            }
        };
        let run_spent = bardo.money(view.run_spent);
        let spent = bardo.money(view.spent);
        let spend = match view.cap {
            Some(cap) => bardo.text_with(
                Text::RunAheadSpend,
                &[
                    ("spent", &spent),
                    ("cap", &bardo.limit(cap)),
                    ("run", &run_spent),
                ],
            ),
            None => bardo.text_with(
                Text::RunAheadSpendNoCap,
                &[("spent", &spent), ("run", &run_spent)],
            ),
        };
        let t = look(cx).tokens;
        // The found media it did without, the networks it left without a
        // file and the accounts it left without a post, under how it goes
        // or ended.
        let lines = [spend, detail]
            .into_iter()
            .chain(view.found_none.map(|why| bardo.text(why).into_owned()))
            .chain(
                view.without
                    .iter()
                    .map(|what| bardo.text(*what).into_owned()),
            )
            .chain(bardo.run_posts_at_halt(&view.run, view.job.as_deref()))
            .chain(bardo.run_left_out(&view.run))
            .chain(bardo.run_posts_left_out(&view.run))
            .filter(|line| !line.is_empty())
            .map(|line| {
                div()
                    .text_caption()
                    .text_color(t.text2)
                    .child(SharedString::from(line))
            });
        let ways = bardo.run_ways_out(view).into_iter().map(|way| {
            let id = SharedString::from(format!("run-ahead-way-{}", way.code()));
            kit::action_to(id, way, bardo)
        });
        let mut notice = notice
            .body(v_flex().min_w_0().children(lines))
            .actions(ways);
        if going {
            return Some(
                notice.at_hand(
                    Action::on(
                        "run-ahead-stop",
                        tr(bardo, Text::RunAheadStop),
                        kit::Rank::Secondary,
                        stop,
                    )
                    .tip(tr(bardo, Text::RunAheadStopHint)),
                ),
            );
        }
        if view.run.can_continue() {
            notice = notice.action(Action::on(
                "run-ahead-continue",
                tr(bardo, Text::RunAheadContinue),
                kit::Rank::Secondary,
                go_on,
            ));
        }
        Some(notice.action(Action::on(
            "run-ahead-close",
            tr(bardo, Text::RunAheadClose),
            kit::Rank::Quiet,
            close,
        )))
    }

    /// The dialog over the video, while one is open.
    pub fn dialog(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (title, intro, body, foot) = match self.dialog.as_ref()? {
            Dialog::Form(open) => (
                Text::RunAheadTitle,
                Text::RunAheadIntro,
                self.form_body(open, cx),
                self.form_foot(open, cx),
            ),
            Dialog::Unseen { asking } => (
                Text::UnseenTitle,
                Text::UnseenIntro,
                self.unseen_body(cx),
                self.unseen_foot(*asking, cx),
            ),
        };
        let close = cx.listener(|this, _: &ClickEvent, _, cx| this.close(cx));
        let keys = cx.listener(|this, event: &KeyDownEvent, _, cx| {
            if event.keystroke.key == "escape" {
                this.close(cx);
                cx.stop_propagation();
            }
        });
        let bardo = self.bardo.read(cx);
        let t = look(cx).tokens;
        let heading = v_flex()
            .flex_none()
            .gap_1()
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(kit::title(bardo.text(title))),
                    )
                    .child(
                        kit::icon_button(
                            "run-ahead-dialog-close",
                            IconName::Close,
                            tr(bardo, Text::RunAheadClose),
                            kit::Rank::Quiet,
                        )
                        .on_click(close),
                    ),
            )
            .child(kit::note_said(intro, bardo, cx));
        let card = kit::overlay(cx)
            .debug_selector(|| "run-ahead-card".into())
            .w(kit::scaled(600.))
            .max_w_full()
            .max_h_full()
            .p_4()
            .gap_3()
            .border_color(t.accent_edge)
            .child(heading)
            .child(
                v_flex()
                    .id("run-ahead-dialog-body")
                    .flex_shrink_1()
                    .min_h_0()
                    .scrolls_y()
                    .gap_4()
                    // Room for a ring that stands clear of its row.
                    .mx(-kit::scaled(4.))
                    .px_1()
                    // At their own height: the body scrolls, its parts
                    // do not shrink.
                    .children(body.into_iter().map(|part| div().flex_none().child(part))),
            )
            // Under a line, so what the body cuts reads as scrolled.
            .children(foot.map(|foot| {
                div()
                    .flex_none()
                    .pt_3()
                    .border_t(t.border_width)
                    .border_color(t.border)
                    .child(foot)
            }));
        // Over the screen, which takes no clicks while it is up.
        let layer = div()
            .id("run-ahead-dialog")
            .absolute()
            .inset_0()
            .occlude()
            .on_key_down(keys)
            .p_6()
            .flex()
            .items_center()
            .justify_center()
            .bg(t.app.opacity(0.8))
            .child(card);
        Some(kit::dialog(layer, &self.focus))
    }

    fn form_body(&self, open: &OpenForm, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut body: Vec<AnyElement> = self
            .goes_by_saved(open.choices.last, cx)
            .into_iter()
            .collect();
        body.push(self.last_stage(open, cx));
        if open.form.before_script {
            body.push(self.before_script(open, cx));
        }
        // What a new script is checked for, where one is still to come.
        if open.form.last_stages.contains(&Stage::Script) && open.choices.last != Stage::Dossier {
            body.push(self.checks(open, cx));
        }
        if open.form.drafts
            && matches!(
                open.choices.last,
                Stage::Clips | Stage::Render | Stage::Publish
            )
        {
            body.push(self.drafts(open, cx));
        }
        body.extend(self.extras(open, cx));
        body.extend(self.post_accounts(open, cx));
        body.push(self.money(open, cx));
        body.push(self.risks(open, cx));
        body.extend(self.posting_statement(open, cx));
        body
    }

    /// `stages` hold edits not saved, which a run does not read.
    pub fn say_unsaved(&mut self, stages: Vec<Stage>) {
        self.unsaved = stages;
    }

    /// Says which stages have edits the run would not go by (#957). It holds
    /// nothing back.
    fn goes_by_saved(&self, last: Stage, cx: &App) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let mut names: Vec<_> = Vec::new();
        for stage in Stage::ALL {
            if self.unsaved.contains(&stage) {
                names.push(bardo.text(Text::StageName(stage)));
            }
            // The run reads nothing of the stages after.
            if stage == last {
                break;
            }
        }
        if names.is_empty() {
            return None;
        }
        let says = bardo.text_with(Text::RunAheadUnsaved, &[("stages", &names.join(", "))]);
        Some(
            div()
                .debug_selector(|| "run-ahead-unsaved".into())
                .child(kit::notice(Tone::Warning, SharedString::from(says), cx))
                .into_any_element(),
        )
    }

    fn last_stage(&self, open: &OpenForm, cx: &mut Context<Self>) -> AnyElement {
        let stages = open.form.last_stages.clone();
        let chosen = stages.iter().position(|stage| *stage == open.choices.last);
        let bardo = self.bardo.read(cx);
        let names: Vec<SharedString> = stages
            .iter()
            .map(|stage| tr(bardo, Text::StageName(*stage)))
            .collect();
        let pick = cx.listener(move |this, ix: &usize, _, cx| {
            if let Some(stage) = stages.get(*ix).copied() {
                this.choose_risk(|choices| choices.last = stage, cx);
            }
        });
        let hint = match open.choices.last {
            Stage::Publish if open.form.post_rows.iter().any(|row| row.block.is_none()) => {
                Text::RunAheadLastPublishPostsHint
            }
            Stage::Publish => Text::RunAheadLastPublishHint,
            _ => Text::RunAheadLastHint,
        };
        let bardo = self.bardo.read(cx);
        v_flex()
            .gap_2()
            .child(part(tr(bardo, Text::RunAheadLast), cx))
            .child(kit::segmented("run-ahead-last", names, chosen, pick, cx))
            .child(kit::note_said(hint, bardo, cx))
            .children(
                open.form
                    .who_appears_note(open.choices.last)
                    .map(|note| kit::said(Tone::Info, note, bardo, cx)),
            )
            .into_any_element()
    }

    fn before_script(&self, open: &OpenForm, cx: &mut Context<Self>) -> AnyElement {
        let choices = open.choices;
        // A dossier the video has keeps its marks.
        let marks = open.form.marks.is_none().then(|| {
            let boxes = Mark::ALL.map(|mark| {
                let pick = cx.listener(move |this, on: &bool, _, cx| {
                    let on = *on;
                    this.choose(
                        |choices| {
                            choices.marks = choices.marks.with(mark, on);
                            // What the marks leave no place for is unticked
                            // where the user sees it.
                            choices.research &= choices.can_research();
                            choices.found_media &= choices.research;
                            choices.bible &= choices.can_write_bible();
                        },
                        cx,
                    )
                });
                kit::checkbox(
                    ("run-ahead-mark", mark as usize),
                    tr(self.bardo.read(cx), Text::DossierMarkName(mark)),
                    choices.marks.uses(mark),
                )
                .on_click(pick)
            });
            v_flex()
                .gap_1()
                .child(kit::field_note(
                    tr(self.bardo.read(cx), Text::RunAheadMarks),
                    cx,
                ))
                .child(h_flex().flex_wrap().gap_x_4().gap_y_1().children(boxes))
        });
        let research = cx.listener(|this, on: &bool, _, cx| {
            let on = *on;
            this.choose_risk(
                |choices| {
                    choices.research = on;
                    choices.found_media &= on;
                },
                cx,
            )
        });
        let found = cx.listener(|this, on: &bool, _, cx| {
            let on = *on;
            this.choose_risk(|choices| choices.found_media = on, cx)
        });
        let bible = cx.listener(|this, on: &bool, _, cx| {
            let on = *on;
            this.choose(|choices| choices.bible = on, cx)
        });
        let depth = cx.listener(|this, ix: &usize, _, cx| {
            let depth = ResearchDepth::ALL[*ix];
            this.choose(|choices| choices.depth = depth, cx)
        });
        let bardo = self.bardo.read(cx);
        let marked = choices.marks != Marks::default();
        let research_hint = if marked && !choices.can_research() {
            Text::RunAheadResearchNone
        } else {
            Text::RunAheadResearchHint
        };
        let found_hint = if open.form.banks_on {
            Text::RunAheadFoundHint
        } else {
            Text::RunAheadFoundNoBank
        };
        v_flex()
            .gap_2()
            .child(part(tr(bardo, Text::RunAheadBefore), cx))
            .children(marks)
            .child(ticked(
                kit::checkbox(
                    "run-ahead-research",
                    tr(bardo, Text::RunAheadResearch),
                    choices.research,
                )
                .disabled(!choices.can_research())
                .on_click(research),
                Some(tr(bardo, research_hint)),
                cx,
            ))
            .when(choices.research, |part| {
                part.child(
                    v_flex()
                        .pl_6()
                        .gap_1()
                        .child(kit::field_note(tr(bardo, Text::RunAheadDepth), cx))
                        .child(kit::segmented(
                            "run-ahead-depth",
                            ResearchDepth::ALL
                                .map(|depth| tr(bardo, Text::DossierDepthName(depth))),
                            ResearchDepth::ALL
                                .iter()
                                .position(|depth| *depth == choices.depth),
                            depth,
                            cx,
                        ))
                        .child(
                            ticked(
                                kit::checkbox(
                                    "run-ahead-found",
                                    tr(bardo, Text::RunAheadFound),
                                    choices.found_media,
                                )
                                .disabled(!open.form.banks_on && !choices.found_media)
                                .on_click(found),
                                Some(tr(bardo, found_hint)),
                                cx,
                            )
                            .children(
                                (!open.form.banks_on)
                                    .then(|| {
                                        kit::ways_to([WayOut::Banks], "run-ahead-banks", bardo)
                                    })
                                    .flatten()
                                    .map(|ways| ways.pl_6()),
                            )
                            .pt_1(),
                        ),
                )
            })
            .child(ticked(
                kit::checkbox(
                    "run-ahead-bible",
                    tr(bardo, Text::RunAheadBible),
                    choices.bible,
                )
                .disabled(!choices.can_write_bible())
                .on_click(bible),
                Some(tr(bardo, Text::RunAheadBibleHint)),
                cx,
            ))
            .into_any_element()
    }

    fn checks(&self, open: &OpenForm, cx: &mut Context<Self>) -> AnyElement {
        let pick = cx.listener(|this, on: &bool, _, cx| {
            let on = *on;
            this.choose(|choices| choices.halt_on_flags = on, cx)
        });
        let bardo = self.bardo.read(cx);
        v_flex()
            .gap_2()
            .child(part(tr(bardo, Text::RunAheadChecks), cx))
            .child(ticked(
                kit::checkbox(
                    "run-ahead-flags",
                    tr(bardo, Text::RunAheadHaltOnFlags),
                    open.choices.halt_on_flags,
                )
                .on_click(pick),
                Some(tr(bardo, Text::RunAheadHaltOnFlagsHint)),
                cx,
            ))
            .into_any_element()
    }

    /// What becomes of the clips the video's model makes as drafts.
    fn drafts(&self, open: &OpenForm, cx: &mut Context<Self>) -> AnyElement {
        let finals = open.choices.finals;
        let pick = cx.listener(|this, ix: &usize, _, cx| {
            let finals = *ix == 1;
            this.choose(|choices| choices.finals = finals, cx)
        });
        let bardo = self.bardo.read(cx);
        // Past the clips it does not stop at the drafts: it renders them.
        let (keep, keep_hint) = if open.choices.last == Stage::Clips {
            (Text::RunAheadDraftsStop, Text::RunAheadDraftsStopHint)
        } else {
            (Text::RunAheadDraftsKeep, Text::RunAheadDraftsKeepHint)
        };
        let hint = if finals {
            Text::RunAheadDraftsFinalsHint
        } else {
            keep_hint
        };
        v_flex()
            .gap_2()
            .child(part(tr(bardo, Text::RunAheadDrafts), cx))
            .child(kit::segmented(
                "run-ahead-drafts",
                [keep, Text::RunAheadDraftsFinals].map(|text| tr(bardo, text)),
                Some(usize::from(finals)),
                pick,
                cx,
            ))
            .child(kit::note_said(hint, bardo, cx))
            .into_any_element()
    }

    /// The music and the thumbnail (#865), where the video lacks them and the
    /// last stage chosen gets that far.
    fn extras(&self, open: &OpenForm, cx: &mut Context<Self>) -> Option<AnyElement> {
        let last = open.choices.last;
        let music = open.form.music_through(last);
        let thumbnail = open.form.thumbnail_through(last);
        if music.is_none() && thumbnail.is_none() {
            return None;
        }
        let compose = cx.listener(|this, on: &bool, _, cx| {
            let on = *on;
            this.choose_risk(|choices| choices.music = on, cx)
        });
        let make = cx.listener(|this, on: &bool, _, cx| {
            let on = *on;
            this.choose_risk(|choices| choices.thumbnail = on, cx)
        });
        let bardo = self.bardo.read(cx);
        let heading = match (music, thumbnail) {
            (Some(_), None) => Text::RunAheadExtraMusic,
            (None, Some(_)) => Text::ThumbnailTitle,
            _ => Text::RunAheadExtras,
        };
        // What keeps it from being made stands where it would say what it
        // does: nothing else tells why the choice is off.
        let hint = |extra: RunExtra, what: Text| match extra.lacks {
            Some(lack) => SharedString::from(bardo.extra_lack_text(lack)),
            None => tr(bardo, what),
        };
        Some(
            v_flex()
                .gap_2()
                .child(part(tr(bardo, heading), cx))
                .children(music.map(|extra| {
                    ticked(
                        kit::checkbox(
                            "run-ahead-music",
                            tr(bardo, Text::RunAheadMusic),
                            open.choices.music,
                        )
                        .disabled(!extra.can_tick())
                        .on_click(compose),
                        Some(hint(extra, Text::RunAheadMusicHint)),
                        cx,
                    )
                    .children(to_key("run-ahead-music-key", extra, bardo))
                }))
                .children(thumbnail.map(|extra| {
                    ticked(
                        kit::checkbox(
                            "run-ahead-make-thumbnail",
                            tr(bardo, Text::RunAheadThumbnail),
                            open.choices.thumbnail,
                        )
                        .disabled(!extra.can_tick())
                        .on_click(make),
                        Some(hint(extra, Text::RunAheadThumbnailHint)),
                        cx,
                    )
                    .children(to_key("run-ahead-thumbnail-key", extra, bardo))
                }))
                .into_any_element(),
        )
    }

    /// What the steps to come would cost: in the foot, in sight while a
    /// choice above changes it.
    fn estimate_line(&self, open: &OpenForm, cx: &App) -> Option<AnyElement> {
        let bardo = self.bardo.read(cx);
        let run = open.estimate.as_ref().ok()?;
        let amount = bardo.money(run.estimate.total());
        let says = if open.choices.research || open.choices.bible {
            Text::RunAheadEstimateMost
        } else {
            Text::RunAheadEstimateAbout
        };
        let amount = bardo.text_with(says, &[("amount", &amount)]);
        let amount = if run.free {
            bardo.text(Text::PoolFree).into_owned()
        } else if run.estimate.is_partial() {
            bardo.text_with(Text::RunAheadEstimatePartial, &[("amount", &amount)])
        } else {
            amount
        };
        Some(
            kit::labelled(
                tr(bardo, Text::RunAheadEstimate),
                SharedString::from(amount),
                None::<AnyElement>,
            )
            .into_any_element(),
        )
    }

    /// The cap, what is spent, and where it would likely halt.
    fn money(&self, open: &OpenForm, cx: &App) -> AnyElement {
        let bardo = self.bardo.read(cx);
        let figure = |label: Text, value: String| {
            kit::labelled(
                tr(bardo, label),
                SharedString::from(value),
                None::<AnyElement>,
            )
        };
        let (halt, wrong) = match &open.estimate {
            Ok(run) => {
                let halt = run.halt.as_ref().map(|halt| {
                    let reason = bardo.run_halt_reason(halt);
                    SharedString::from(match halt.at {
                        Some(step) => bardo.text_with(
                            Text::RunAheadLikelyAt,
                            &[
                                ("step", &bardo.text(Text::RunAheadStep(step))),
                                ("reason", &reason),
                            ],
                        ),
                        None => bardo.text_with(Text::RunAheadLikely, &[("reason", &reason)]),
                    })
                });
                (halt, None)
            }
            Err(error) => (None, Some(*error)),
        };
        v_flex()
            .gap_2()
            .child(part(tr(bardo, Text::RunAheadMoney), cx))
            .child(
                v_flex()
                    .gap_1()
                    .child(kit::field_note(tr(bardo, Text::RunAheadCap), cx))
                    .child(
                        div()
                            .w(kit::scaled(110.))
                            .child(kit::input(&self.cap).called(tr(bardo, Text::RunAheadCap))),
                    )
                    .children(wrong.map(|error| kit::field_refusal(error, bardo, cx)))
                    .child(kit::field_note(tr(bardo, Text::RunAheadCapHint), cx)),
            )
            .child(figure(Text::RunAheadSpent, bardo.money(open.form.spent)))
            .children(halt.map(|halt| kit::notice(Tone::Warning, halt, cx).text_caption()))
            .into_any_element()
    }

    /// The risk statement, and the tick under it.
    fn risks(&self, open: &OpenForm, cx: &mut Context<Self>) -> AnyElement {
        let accept = cx.listener(|this, on: &bool, _, cx| {
            if let Some(Dialog::Form(open)) = this.dialog.as_mut() {
                open.accepted = *on;
                open.error = None;
                cx.notify();
            }
        });
        let bardo = self.bardo.read(cx);
        // The statement names the cap as it would be saved.
        let cap = match &open.estimate {
            Ok(run) => run.cap,
            Err(_) => open.form.cap,
        };
        let lines = bardo.risk_statement(&open.form.with_extras(open.choices), cap);
        v_flex()
            .gap_2()
            .child(part(tr(bardo, Text::RunAheadRisks), cx))
            .child(statement(lines, cx))
            .child(
                kit::checkbox(
                    "run-ahead-accept",
                    tr(bardo, Text::RunAheadAccept),
                    open.accepted,
                )
                .on_click(accept),
            )
            .into_any_element()
    }

    fn form_foot(&self, open: &OpenForm, cx: &mut Context<Self>) -> Option<AnyElement> {
        let start = cx.listener(|this, _: &ClickEvent, _, cx| this.start(cx));
        let bardo = self.bardo.read(cx);
        let posting_lacks = self.posting_lacks(open, cx);
        let ready = open.accepted && open.estimate.is_ok() && posting_lacks.is_none();
        // Why it cannot start: the form scrolls, so what is missing may be
        // out of sight.
        let missing = match &open.estimate {
            Err(error) => Some(kit::field_refusal(*error, bardo, cx).into_any_element()),
            Ok(_) if !open.accepted => {
                Some(kit::field_note(tr(bardo, Text::RunAheadNotAccepted), cx).into_any_element())
            }
            Ok(_) => posting_lacks
                .map(|lacks| tr(bardo, lacks))
                // What starts, once it can: the statement may be too.
                .or_else(|| self.posting_summary(open, cx))
                .map(|says| kit::field_note(says, cx).into_any_element()),
        };
        Some(
            v_flex()
                .flex_none()
                .gap_2()
                .children(
                    open.error
                        .map(|error| kit::said(Tone::Danger, error, bardo, cx).text_caption()),
                )
                .child(
                    h_flex()
                        .gap_3()
                        .items_center()
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .children(self.estimate_line(open, cx))
                                .children(missing),
                        )
                        .child(
                            kit::button(
                                "run-ahead-start",
                                tr(bardo, Text::RunAheadStart),
                                kit::lead_if(ready, kit::Lead::Dialog),
                            )
                            .disabled(!ready)
                            .on_click(start),
                        ),
                )
                .into_any_element(),
        )
    }

    fn unseen_body(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if self.unseen.items.is_empty() {
            let bardo = self.bardo.read(cx);
            return vec![
                kit::notice(Tone::Success, tr(bardo, Text::UnseenEmpty), cx).into_any_element(),
            ];
        }
        let mut body = Vec::new();
        // Over a list that may be long: what the script says goes for all
        // that was made from it.
        if self.unseen.flags > 0 {
            body.push(
                kit::notice(
                    Tone::Warning,
                    SharedString::from(
                        self.bardo
                            .read(cx)
                            .text_with(Text::UnseenFlags, &[("n", &self.unseen.flags.to_string())]),
                    ),
                    cx,
                )
                .text_caption()
                .into_any_element(),
            );
        }
        let bardo = self.bardo.read(cx);
        let length = self
            .unseen
            .length
            .as_ref()
            .and_then(|length| bardo.script_length_warning(length));
        body.extend(length.map(|says| {
            kit::notice(Tone::Warning, says, cx)
                .text_caption()
                .into_any_element()
        }));
        if self.unseen.states_unread {
            body.push(
                kit::notice(Tone::Info, tr(bardo, Text::ScriptStatesUnread), cx)
                    .text_caption()
                    .into_any_element(),
            );
        }
        for stage in Stage::ALL {
            let items: Vec<&UnseenItem> = self.unseen.at(stage).collect();
            if items.is_empty() {
                continue;
            }
            // The first one with a place of its own is the one picked.
            let pick = items.iter().find_map(|item| UnseenPick::of(item));
            let open = cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.close(cx);
                cx.emit(RunAheadEvent::Open(stage, pick));
            });
            // Forty scenes are not marked one by one.
            let things: Vec<UnseenThing> = items.iter().map(|item| item.thing).collect();
            let several = things.len() > 1;
            let seen =
                cx.listener(move |this, _: &ClickEvent, _, cx| this.mark_seen(things.clone(), cx));
            let rows: Vec<AnyElement> = items
                .into_iter()
                .map(|item| self.unseen_row(item, cx))
                .collect();
            let bardo = self.bardo.read(cx);
            body.push(
                v_flex()
                    .gap_1()
                    .child(
                        h_flex()
                            .flex_wrap()
                            .gap_2()
                            .items_center()
                            .justify_between()
                            .child(kit::section_heading(tr(bardo, Text::StageName(stage))))
                            .child(
                                kit::buttons()
                                    .flex_none()
                                    .when(several, |row| {
                                        row.child(
                                            kit::button(
                                                ("unseen-stage", stage as usize),
                                                tr(bardo, Text::UnseenMarkStage),
                                                kit::Rank::Quiet,
                                            )
                                            .on_click(seen),
                                        )
                                    })
                                    .child(
                                        kit::button(
                                            ("unseen-open", stage as usize),
                                            tr(bardo, Text::UnseenOpen),
                                            kit::Rank::Secondary,
                                        )
                                        .on_click(open),
                                    ),
                            ),
                    )
                    .children(
                        (stage == Stage::Render)
                            .then(|| self.render_notices(cx))
                            .into_iter()
                            .flatten(),
                    )
                    .children(
                        (stage == Stage::Publish)
                            .then_some(&self.unseen.post_lacks)
                            .into_iter()
                            .flatten()
                            .map(|lack| {
                                kit::said(Tone::Warning, lack.text(), bardo, cx).text_caption()
                            }),
                    )
                    // Over the rows, which may be forty.
                    .children(
                        open_notes(bardo, stage, &self.unseen)
                            .into_iter()
                            .map(|said| kit::notice(Tone::Info, said, cx).text_caption()),
                    )
                    .when(
                        stage == Stage::Narration && self.unseen.narration_findings > 0,
                        |part| {
                            let said = match self.unseen.narration_findings {
                                1 => tr(bardo, Text::NarrationCheckUnseenOne),
                                n => SharedString::from(bardo.text_with(
                                    Text::NarrationCheckUnseen,
                                    &[("n", &n.to_string())],
                                )),
                            };
                            part.child(kit::notice(Tone::Info, said, cx).text_caption())
                        },
                    )
                    .children(rows)
                    .into_any_element(),
            );
        }
        body
    }

    /// Over the rendered files: what goes for the cut they all show, and
    /// each network left without one, how much of it others made, and what
    /// its licences ask for.
    fn render_notices(&self, cx: &App) -> Vec<AnyElement> {
        let bardo = self.bardo.read(cx);
        let unopened = self
            .unseen
            .cut_unopened
            .then(|| bardo.text(Text::UnseenCutUnopened).into_owned());
        let drafts = self
            .unseen
            .shows_drafts
            .then(|| bardo.text(Text::UnseenDrafts).into_owned());
        unopened
            .into_iter()
            .chain(drafts)
            .chain(self.unseen.cut_warnings.iter().cloned())
            .chain(self.unseen.left_out.iter().cloned())
            .map(|line| {
                kit::notice(Tone::Warning, SharedString::from(line), cx)
                    .text_caption()
                    .into_any_element()
            })
            .chain(
                reuse_notice(bardo, self.unseen.reuse.as_ref())
                    .map(|notice| kit::standing(notice, cx)),
            )
            .chain(self.render_licences(cx))
            .collect()
    }

    /// What the licences ask for is no warning: it is there to read, and the
    /// user's to see to. What a custom bank's description read them as is no
    /// condition, and stands apart under its own title.
    fn render_licences(&self, cx: &App) -> Vec<AnyElement> {
        let bardo = self.bardo.read(cx);
        [
            (Text::UnseenLicences, &self.unseen.licences),
            (Text::CreditsClaimsTitle, &self.unseen.licence_claims),
        ]
        .into_iter()
        .filter(|(_, lines)| !lines.is_empty())
        .map(|(title, lines)| {
            v_flex()
                .gap_1()
                .child(kit::said(Tone::Info, title, bardo, cx).text_caption())
                .children(lines.iter().map(|line| {
                    // Under the notice's words, not its icon.
                    div()
                        .pl_5()
                        .text_caption()
                        .text_color(look(cx).tokens.text2)
                        .child(SharedString::from(format!("• {line}")))
                }))
                .into_any_element()
        })
        .collect()
    }

    fn unseen_row(&self, item: &UnseenItem, cx: &mut Context<Self>) -> AnyElement {
        let thing = item.thing;
        let seen = cx.listener(move |this, _: &ClickEvent, _, cx| this.mark_seen(vec![thing], cx));
        // Its own row opens that scene or file: a miniature is not a look.
        let open = UnseenPick::of(item).map(|pick| {
            let stage = item.thing.kind.stage();
            cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.close(cx);
                cx.emit(RunAheadEvent::Open(stage, Some(pick)));
            })
        });
        let bardo = self.bardo.read(cx);
        let t = look(cx).tokens;
        let date = bardo.time_ago(item.made_at);
        let made = match item.cost {
            Some(cost) => bardo.text_with(
                Text::UnseenMadeCost,
                &[("date", &date), ("amount", &bardo.money(cost))],
            ),
            None => bardo.text_with(Text::UnseenMade, &[("date", &date)]),
        };
        h_flex()
            .gap_3()
            .py_2()
            .items_start()
            .border_t(t.border_width)
            .border_color(t.border)
            .child(
                kit::press_on(
                    h_flex(),
                    SharedString::from(format!("unseen-look-{}", thing_key(thing))),
                    item.label.clone(),
                )
                // Clear of the picture at its edge (#1021).
                .clear_ring()
                .flex_1()
                .min_w_0()
                .gap_3()
                .items_start()
                .rounded(t.radius)
                .when_some(open, |row, open| {
                    row.cursor_pointer()
                        .hover(|row| row.bg(t.hover))
                        .on_click(open)
                })
                .children(item.picture.as_ref().map(|picture| {
                    let shape = item.shape.unwrap_or(self.unseen.format);
                    let miniature = self.miniatures.miniature(Some(picture), shape);
                    kit::miniature_in_shape(&miniature, UNSEEN_PICTURE, UNSEEN_UPRIGHT, cx)
                }))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_1()
                        .child(
                            div()
                                .text_body()
                                // A post without a title may run long:
                                // its row opens the whole text.
                                .when(matches!(thing.kind, UnseenKind::PostText(_)), |label| {
                                    label.line_clamp(2).text_ellipsis()
                                })
                                .child(SharedString::from(item.label.clone())),
                        )
                        .children(
                            item.warnings
                                .iter()
                                .map(|warning| kit::field_note(warning.clone(), cx)),
                        )
                        .child(
                            h_flex()
                                .flex_wrap()
                                .gap_2()
                                .items_center()
                                .child(kit::dated(
                                    "unseen-made",
                                    kit::field_note(made, cx),
                                    bardo,
                                    item.made_at,
                                ))
                                .when(item.numbers, |row| {
                                    row.child(kit::chip(
                                        Tone::Warning,
                                        tr(bardo, Text::UnseenNumbers),
                                        cx,
                                    ))
                                }),
                        ),
                ),
            )
            .children(item.link.clone().map(|link| {
                kit::icon_button(
                    SharedString::from(format!("unseen-link-{}", thing_key(thing))),
                    IconName::ExternalLink,
                    tr(bardo, Text::PublicationOpen),
                    kit::Rank::Quiet,
                )
                .on_click(move |_, _, cx| cx.open_url(&link))
            }))
            .child(
                kit::button(
                    SharedString::from(format!("unseen-seen-{}", thing_key(thing))),
                    tr(bardo, Text::UnseenMark),
                    kit::Rank::Quiet,
                )
                .on_click(seen),
            )
            .into_any_element()
    }

    fn unseen_foot(&self, asking: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let count = self.unseen.items.len();
        if count < 2 {
            return None;
        }
        let ask = |asking: bool| {
            move |this: &mut Self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                this.dialog = Some(Dialog::Unseen { asking });
                cx.notify();
            }
        };
        let start = cx.listener(ask(true));
        let keep = cx.listener(ask(false));
        let all = cx.listener(|this, _: &ClickEvent, _, cx| {
            let things = this.unseen.items.iter().map(|item| item.thing).collect();
            this.mark_seen(things, cx)
        });
        let bardo = self.bardo.read(cx);
        let mark = tr(bardo, Text::UnseenMarkAll);
        Some(if asking {
            h_flex()
                .flex_none()
                .flex_wrap()
                .gap_2()
                .items_center()
                .justify_end()
                .child(div().flex_1().min_w(kit::scaled(200.)).text_body().child(
                    SharedString::from(
                        bardo.text_with(Text::UnseenMarkAllAsk, &[("n", &count.to_string())]),
                    ),
                ))
                .child(kit::button("unseen-all-yes", mark, kit::Lead::Dialog).on_click(all))
                .child(
                    kit::button(
                        "unseen-all-no",
                        tr(bardo, Text::DossierDeleteNo),
                        kit::Rank::Quiet,
                    )
                    .on_click(keep),
                )
                .into_any_element()
        } else {
            h_flex()
                .flex_none()
                .justify_end()
                .child(kit::button("unseen-all", mark, kit::Rank::Secondary).on_click(start))
                .into_any_element()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_unseen_list_counts_the_notes_on_the_entries_of_a_research() {
        let bardo = crate::headless::bardo();
        let unseen = UnseenList {
            entry_findings: 2,
            ..UnseenList::default()
        };
        assert_eq!(
            open_notes(&bardo, Stage::Dossier, &unseen),
            ["2 AI notes on the entries are open."]
        );
        assert!(open_notes(&bardo, Stage::Script, &unseen).is_empty());
    }
}
