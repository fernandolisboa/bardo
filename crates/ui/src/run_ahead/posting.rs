//! The posting part of the run form (#510): the accounts to post to with
//! their settings, and the posting statement with its own tick. What it
//! asks is `bardo_app`'s; what is typed here is read into the choices as it
//! changes, so the statement always says what the run ahead would do.

use bardo_app::bardo_domain::{
    Network, PostSettings, ScheduleProblem, Visibility, format_cover_time, parse_cover_time,
};
use bardo_app::{RunPostRow, Stage, Text};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{Disableable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Entity, SharedString, Subscription, Window, div};

use super::{Dialog, OpenForm, RunAheadPanel, part, statement, ticked};
use crate::kit;
use crate::shell::tr;

/// A date and a time, as typed.
struct TimeFields {
    date: Entity<InputState>,
    time: Entity<InputState>,
}

impl TimeFields {
    fn new(window: &mut Window, cx: &mut Context<RunAheadPanel>) -> Self {
        Self {
            date: cx.new(|cx| InputState::new(window, cx)),
            time: cx.new(|cx| InputState::new(window, cx)),
        }
    }
}

/// The settings of the posts the user types.
pub(super) struct PostFields {
    youtube: TimeFields,
    reel: TimeFields,
    cover: Entity<InputState>,
    _typed: Vec<Subscription>,
}

impl PostFields {
    pub(super) fn new(window: &mut Window, cx: &mut Context<RunAheadPanel>) -> Self {
        let youtube = TimeFields::new(window, cx);
        let reel = TimeFields::new(window, cx);
        let cover = cx.new(|cx| InputState::new(window, cx));
        let typed = [&youtube.date, &youtube.time, &reel.date, &reel.time, &cover]
            .map(|input| {
                cx.subscribe(input, |this: &mut RunAheadPanel, _, event, cx| {
                    if matches!(event, InputEvent::Change) {
                        this.posting_typed(cx);
                    }
                })
            })
            .into();
        Self {
            youtube,
            reel,
            cover,
            _typed: typed,
        }
    }

    /// The time fields of `network`, which waits for a time.
    fn of(&self, network: Network) -> Option<&TimeFields> {
        match network {
            Network::YouTube => Some(&self.youtube),
            Network::InstagramReels => Some(&self.reel),
            _ => None,
        }
    }
}

impl RunAheadPanel {
    /// Places `settings` in the fields. One that goes once it is ready has
    /// the usual time waiting in them.
    pub(super) fn fill_post_fields(
        &self,
        settings: &PostSettings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for network in [Network::YouTube, Network::InstagramReels] {
            let bardo = self.bardo.read(cx);
            let at = settings
                .at(network)
                .unwrap_or_else(|| bardo.default_publish_time());
            let (date, time) = bardo.publish_time_fields(at);
            if let Some(fields) = self.post_fields.of(network) {
                fields
                    .date
                    .update(cx, |input, cx| input.set_value(date, window, cx));
                fields
                    .time
                    .update(cx, |input, cx| input.set_value(time, window, cx));
            }
        }
        let cover = self
            .bardo
            .read(cx)
            .localized_decimal(&format_cover_time(settings.reel.cover));
        self.post_fields
            .cover
            .update(cx, |input, cx| input.set_value(cover, window, cx));
    }

    /// The time typed for `network`, if it can be used.
    fn typed_time(
        &self,
        network: Network,
        cx: &App,
    ) -> Option<Result<std::time::SystemTime, ScheduleProblem>> {
        let fields = self.post_fields.of(network)?;
        let date = fields.date.read(cx).value();
        let time = fields.time.read(cx).value();
        Some(self.bardo.read(cx).coming_time(&date, &time))
    }

    /// Changes what gets posted, which takes the statement's tick off.
    fn change_posting(&mut self, change: impl FnOnce(&mut OpenForm), cx: &mut Context<Self>) {
        if let Some(Dialog::Form(open)) = self.dialog.as_mut() {
            change(open);
            open.posting_accepted = false;
            open.error = None;
            cx.notify();
        }
    }

    /// Reads what is typed into the settings. What cannot be used stays out
    /// of them, and keeps the run ahead from starting.
    fn posting_typed(&mut self, cx: &mut Context<Self>) {
        let youtube = self.typed_time(Network::YouTube, cx).and_then(Result::ok);
        let reel = self
            .typed_time(Network::InstagramReels, cx)
            .and_then(Result::ok);
        let cover = parse_cover_time(&self.post_fields.cover.read(cx).value());
        let Some(Dialog::Form(open)) = self.dialog.as_ref() else {
            return;
        };
        let mut posting = open.choices.posting;
        for (at, typed) in [
            (&mut posting.youtube.at, youtube),
            (&mut posting.reel.at, reel),
        ] {
            if at.is_some() && typed.is_some() {
                *at = typed;
            }
        }
        posting.reel.cover = cover.unwrap_or(posting.reel.cover);
        if posting != open.choices.posting {
            self.change_posting(|open| open.choices.posting = posting, cx);
        }
        cx.notify();
    }

    /// What is wrong with the settings typed for `network`.
    fn posting_problem(&self, open: &OpenForm, network: Network, cx: &App) -> Option<Text> {
        if open.choices.posting.at(network).is_some()
            && let Some(Err(problem)) = self.typed_time(network, cx)
        {
            return Some(Text::ScheduleProblem(problem));
        }
        (network == Network::InstagramReels
            && parse_cover_time(&self.post_fields.cover.read(cx).value()).is_none())
        .then_some(Text::UploadCoverInvalid)
    }

    /// What the posting part still needs before the run ahead can start.
    pub(super) fn posting_lacks(&self, open: &OpenForm, cx: &App) -> Option<Text> {
        if open.choices.last != Stage::Publish {
            return None;
        }
        if open.post_to.is_empty() {
            return open.form.only_posting.then_some(Text::RunAheadNoAccount);
        }
        open.post_to
            .iter()
            .find_map(|network| self.posting_problem(open, *network, cx))
            .or((!open.posting_accepted).then_some(Text::RunAheadPostingNotAccepted))
    }

    /// The accounts ticked whose settings can be read: the settings keep
    /// the last time that could, which is not the one on screen.
    fn posts_read(&self, open: &OpenForm, cx: &App) -> Vec<Network> {
        let wrong = |network: &Network| self.posting_problem(open, *network, cx).is_some();
        let ticked = open.post_to.iter().copied();
        ticked.filter(|network| !wrong(network)).collect()
    }

    /// What gets posted, in one line for beside *Start*.
    pub(super) fn posting_summary(&self, open: &OpenForm, cx: &App) -> Option<SharedString> {
        (open.choices.last == Stage::Publish && !open.post_to.is_empty()).then(|| {
            let settings = &open.choices.posting;
            SharedString::from(self.bardo.read(cx).posting_summary(
                &open.form,
                &self.posts_read(open, cx),
                settings,
            ))
        })
    }

    /// The accounts of the channel, each with its tick and, once ticked,
    /// the settings its upload review would ask for.
    pub(super) fn post_accounts(
        &self,
        open: &OpenForm,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let form = &open.form;
        if open.choices.last != Stage::Publish || form.post_rows.is_empty() {
            return None;
        }
        let rows: Vec<AnyElement> = form
            .post_rows
            .iter()
            .map(|row| self.post_account(open, row, cx))
            .collect();
        let bardo = self.bardo.read(cx);
        let by_hand = form.by_hand.iter().filter_map(|network| match network {
            Network::X => Some(Text::RunPostXByHand),
            Network::Kick => Some(Text::RunPostKickByHand),
            _ => None,
        });
        Some(
            v_flex()
                .gap_2()
                .child(part(tr(bardo, Text::RunPostPart), cx))
                .child(kit::field_note(tr(bardo, Text::RunPostHint), cx))
                .children(rows)
                .children(by_hand.map(|says| kit::note_said(says, bardo, cx)))
                .into_any_element(),
        )
    }

    fn post_account(
        &self,
        open: &OpenForm,
        row: &RunPostRow,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let network = row.network;
        let on = open.post_to.contains(&network);
        let pick = cx.listener(move |this, on: &bool, _, cx| {
            let on = *on;
            this.change_posting(
                |open| {
                    open.post_to.retain(|one| *one != network);
                    if on {
                        open.post_to.push(network);
                    }
                },
                cx,
            )
        });
        let settings = on.then(|| match network {
            Network::YouTube => self.youtube_settings(open, row, cx),
            Network::InstagramReels => self.reel_settings(open, cx),
            _ => kit::field_note(tr(self.bardo.read(cx), Text::RunPostDraftNote), cx)
                .into_any_element(),
        });
        let bardo = self.bardo.read(cx);
        let name = bardo.text_with(
            Text::RunPostAccount,
            &[
                ("network", &bardo.text(Text::NetworkName(network))),
                ("account", row.name()),
            ],
        );
        let blocked = row.block.map(|block| {
            div()
                .id(("run-ahead-block", network as usize))
                .pl_6()
                .child(kit::note_said(Text::PostingBlock(block), bardo, cx))
        });
        v_flex()
            .gap_1()
            .child(
                kit::checkbox(
                    ("run-ahead-post", network as usize),
                    SharedString::from(name),
                    on,
                )
                .disabled(row.block.is_some())
                .on_click(pick),
            )
            .children(blocked)
            .children(settings.map(|settings| div().pl_6().pb_2().child(settings)))
            .into_any_element()
    }

    fn youtube_settings(
        &self,
        open: &OpenForm,
        row: &RunPostRow,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let post = open.choices.posting.youtube;
        let shown = post.visibility.unwrap_or(row.visibility);
        let when = self.when(open, Network::YouTube, cx);
        let visibility = cx.listener(|this, ix: &usize, _, cx| {
            let picked = Visibility::ALL[*ix];
            this.change_posting(
                |open| open.choices.posting.youtube.visibility = Some(picked),
                cx,
            )
        });
        let kids = cx.listener(|this, on: &bool, _, cx| {
            let on = *on;
            this.change_posting(|open| open.choices.posting.youtube.made_for_kids = on, cx)
        });
        let thumbnail = cx.listener(|this, on: &bool, _, cx| {
            let on = *on;
            this.change_posting(|open| open.choices.posting.youtube.thumbnail = on, cx)
        });
        let bardo = self.bardo.read(cx);
        v_flex()
            .gap_2()
            .child(when)
            // A video that waits for its time is private until then.
            .when(post.at.is_none(), |settings| {
                settings.child(field(
                    tr(bardo, Text::UploadFieldVisibility),
                    kit::segmented(
                        "run-ahead-visibility",
                        Visibility::ALL.map(|one| tr(bardo, Text::VisibilityName(one))),
                        Visibility::ALL.iter().position(|one| *one == shown),
                        visibility,
                        cx,
                    ),
                    cx,
                ))
            })
            .child(ticked(
                kit::checkbox(
                    "run-ahead-kids",
                    tr(bardo, Text::UploadMadeForKids),
                    post.made_for_kids,
                )
                .on_click(kids),
                Some(tr(bardo, Text::UploadMadeForKidsHint)),
                cx,
            ))
            .child(ticked(
                kit::checkbox(
                    "run-ahead-thumbnail",
                    tr(bardo, Text::RunPostThumbnail),
                    post.thumbnail,
                )
                .on_click(thumbnail),
                Some(tr(bardo, Text::RunPostThumbnailHint)),
                cx,
            ))
            .into_any_element()
    }

    fn reel_settings(&self, open: &OpenForm, cx: &mut Context<Self>) -> AnyElement {
        let post = open.choices.posting.reel;
        let when = self.when(open, Network::InstagramReels, cx);
        let feed = cx.listener(|this, on: &bool, _, cx| {
            let on = *on;
            this.change_posting(|open| open.choices.posting.reel.feed = on, cx)
        });
        let wrong = parse_cover_time(&self.post_fields.cover.read(cx).value()).is_none();
        let bardo = self.bardo.read(cx);
        v_flex()
            .gap_2()
            .child(when)
            .child(ticked(
                kit::checkbox(
                    "run-ahead-feed",
                    tr(bardo, Text::UploadShareToFeed),
                    post.feed,
                )
                .on_click(feed),
                Some(tr(bardo, Text::UploadShareToFeedHint)),
                cx,
            ))
            .child(
                field(
                    tr(bardo, Text::UploadFieldCover),
                    div()
                        .w(kit::scaled(110.))
                        .child(kit::input(&self.post_fields.cover)),
                    cx,
                )
                .child(if wrong {
                    kit::field_error(tr(bardo, Text::UploadCoverInvalid), cx)
                } else {
                    kit::field_note(tr(bardo, Text::RunPostCoverHint), cx)
                }),
            )
            .into_any_element()
    }

    /// Once it is ready, or at a time.
    fn when(&self, open: &OpenForm, network: Network, cx: &mut Context<Self>) -> AnyElement {
        let waits = open.choices.posting.at(network).is_some();
        let pick = cx.listener(move |this, ix: &usize, _, cx| {
            let bardo = this.bardo.read(cx);
            // A time that cannot be used yet still asks for one.
            let at = (*ix == 1).then(|| {
                this.typed_time(network, cx)
                    .and_then(Result::ok)
                    .unwrap_or_else(|| bardo.default_publish_time())
            });
            this.change_posting(
                |open| {
                    let posting = &mut open.choices.posting;
                    match network {
                        Network::YouTube => posting.youtube.at = at,
                        _ => posting.reel.at = at,
                    }
                },
                cx,
            )
        });
        let bardo = self.bardo.read(cx);
        let choice = kit::segmented(
            match network {
                Network::YouTube => "run-ahead-when-youtube",
                _ => "run-ahead-when-reel",
            },
            [
                tr(bardo, Text::UploadWhenNow),
                tr(bardo, Text::UploadWhenSchedule),
            ],
            Some(usize::from(waits)),
            pick,
            cx,
        );
        let input = |name: Text, input: kit::LineInput| {
            field(tr(bardo, name), div().w(kit::scaled(150.)).child(input), cx)
        };
        let fields = self.post_fields.of(network).filter(|_| waits);
        let problem = fields
            .and_then(|_| self.typed_time(network, cx))
            .and_then(Result::err);
        field(tr(bardo, Text::UploadFieldWhen), choice, cx)
            .children(fields.map(|fields| {
                let zone = bardo
                    .typed_zone_text(&fields.date.read(cx).value(), &fields.time.read(cx).value());
                let zone = bardo.text_with(Text::ScheduleZone, &[("zone", &zone)]);
                let keeps_open = (network == Network::InstagramReels).then(|| {
                    let says = if bardo.background_agent_on() {
                        Text::UploadReelScheduleHintAgent
                    } else {
                        Text::UploadReelScheduleHint
                    };
                    bardo.text_with(
                        says,
                        &[("network", &bardo.text(Text::NetworkName(network)))],
                    )
                });
                v_flex()
                    .pt_1()
                    .gap_1()
                    .child(
                        h_flex()
                            .flex_wrap()
                            .gap_2()
                            .child(input(Text::ScheduleDate, kit::input(&fields.date)))
                            .child(input(Text::ScheduleTime, kit::input(&fields.time))),
                    )
                    .children(problem.map(|problem| {
                        kit::field_error(tr(bardo, Text::ScheduleProblem(problem)), cx)
                    }))
                    .child(kit::field_note(zone, cx))
                    .children(keeps_open.map(|says| kit::field_note(says, cx)))
            }))
            .into_any_element()
    }

    /// The posting statement for the accounts ticked, and its own tick.
    pub(super) fn posting_statement(
        &self,
        open: &OpenForm,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if open.choices.last != Stage::Publish || open.post_to.is_empty() {
            return None;
        }
        // What cannot be read cannot be accepted, nor told.
        let read = self.posts_read(open, cx);
        let wrong = read.len() < open.post_to.len();
        let accept = cx.listener(|this, on: &bool, _, cx| {
            if let Some(Dialog::Form(open)) = this.dialog.as_mut() {
                open.posting_accepted = *on;
                open.error = None;
                cx.notify();
            }
        });
        let bardo = self.bardo.read(cx);
        let lines = bardo.posting_statement(&open.form, &read, &open.choices.posting);
        Some(
            v_flex()
                .gap_2()
                .child(part(tr(bardo, Text::RunPostingTitle), cx))
                .child(statement(lines, cx))
                .child(
                    kit::checkbox(
                        "run-ahead-posting-accept",
                        tr(bardo, bardo.posting_accept(&open.post_to)),
                        open.posting_accepted,
                    )
                    .disabled(wrong)
                    .on_click(accept),
                )
                .into_any_element(),
        )
    }
}

/// A control under its name.
fn field(name: SharedString, control: impl IntoElement, cx: &App) -> gpui_kit::Div {
    v_flex()
        .items_start()
        .gap_1()
        .child(kit::field_note(name.clone(), cx))
        .child(kit::with_label(name, control))
}
