//! Pieces that show a post's numbers (#29): its figures, its views over
//! time as a chart, its syncs as a list, and where syncing stands. With the
//! channel's account connected (#79) the owner's numbers join them: engaged
//! views lead, then watch time, average view, money (or "not monetized")
//! and the retention curve, with how late YouTube Analytics runs. Instagram
//! and TikTok posts of connected accounts (#85) show their own numbers:
//! shares on both, and saves, reach, interactions and watch time on a
//! Reel; a number the network did not report shows as "—", never 0. The
//! Publish stage and the Performance screen share them; what they show
//! comes from `bardo_app`.

use std::rc::Rc;
use std::time::{Duration, SystemTime};

use bardo_app::bardo_domain::{
    Insights, JobState, Network, OwnerMetrics, PostRetention, Publication, RetentionDrop,
    UploadFailure,
};
use bardo_app::{
    Bardo, Control, CutRetention, GuideRef, MetricsHelp, MetricsStatus, OwnerAccess, PublishedPost,
    SetupTarget, Side, Text, TourAnchor, UploadState, ViewsChart, ViewsReading,
};
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Div, ElementId, ScrollHandle, SharedString, Window, div};

use crate::appearance::look;
use crate::editor::{drop_lost, drop_place, drop_when};
use crate::guide;
use crate::icons::Lucide;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::parts::Notice;
use crate::shell::tr;
use crate::tour::Anchored as _;
use crate::views_chart::ViewsPlot;

/// The help menu's sentences about a post's numbers (#555), each with
/// the guide section that says more: what the ⓘ beside a figure, a
/// value or a chart's title said.
pub fn explained(bardo: &Bardo, help: &[MetricsHelp]) -> Vec<(SharedString, GuideRef)> {
    help.iter()
        .map(|sentence| {
            let section = match sentence {
                MetricsHelp::Drops => guide::refs::PERFORMANCE_DROPS,
                _ => guide::refs::PERFORMANCE_NUMBERS,
            };
            (SharedString::from(bardo.metrics_help(*sentence)), section)
        })
        .collect()
}

/// The most syncs a history list shows.
const MAX_ROWS: usize = 8;

/// The most bars a retention curve draws, of the report's hundred.
const RETENTION_BARS: usize = 50;

/// A count in a few characters: `12.3K`.
pub fn count(bardo: &Bardo, n: u64) -> SharedString {
    SharedString::from(bardo.compact_count(n))
}

/// A change, signed: `+1.2K`, `−300`, `0`.
pub fn change(bardo: &Bardo, change: i64) -> String {
    let sign = match change {
        ..0 => "\u{2212}",
        0 => "",
        _ => "+",
    };
    format!("{sign}{}", bardo.compact_count(change.unsigned_abs()))
}

/// A post's views over its syncs, oldest first, as a chart takes them.
fn post_readings(post: &PublishedPost) -> Vec<ViewsReading> {
    post.history
        .iter()
        .map(|snapshot| ViewsReading {
            at: snapshot.taken_at,
            views: snapshot.views,
        })
        .collect()
}

/// `readings` (oldest first) as a list, newest first: when, views, and
/// the change since the one before. What says it where a chart has too
/// few of them, and the detail under a post's chart.
pub fn readings(bardo: &Bardo, readings: &[ViewsReading], cx: &App) -> Div {
    let t = look(cx).tokens;
    let rows = readings
        .iter()
        .enumerate()
        .rev()
        .take(MAX_ROWS)
        .map(|(ix, reading)| {
            let delta = ix
                .checked_sub(1)
                .map(|before| reading.views as i64 - readings[before].views as i64);
            let number = |text: SharedString| {
                div()
                    .w(kit::scaled(80.))
                    .text_right()
                    .whitespace_nowrap()
                    .child(text)
            };
            h_flex()
                .gap_3()
                .text_caption()
                .child(kit::dated(
                    ("reading-at", ix),
                    div()
                        .flex_1()
                        .text_color(t.text2)
                        .child(SharedString::from(bardo.time_ago(reading.at))),
                    bardo,
                    reading.at,
                ))
                .child(number(count(bardo, reading.views)))
                .child(
                    number(delta.map_or_else(SharedString::default, |n| change(bardo, n).into()))
                        .text_color(t.text2),
                )
        });
    v_flex().gap_1().max_w(kit::scaled(420.)).children(rows)
}

/// A figure in a row of them: its label over its value. What a figure
/// means is a sentence of the screen's help (`MetricsHelp`), where its
/// label had an ⓘ.
fn stat(label: SharedString, value: AnyElement, cx: &App) -> Div {
    let t = look(cx).tokens;
    v_flex()
        .gap(kit::scaled(2.))
        .min_w(kit::scaled(72.))
        .child(div().text_caption().text_color(t.text2).child(label))
        .child(value)
}

fn hint_id(id: &str, suffix: &str) -> ElementId {
    ElementId::Name(format!("{id}-{suffix}").into())
}

/// Values beside each other in a wrapping row.
fn stat_row(stats: Vec<Div>) -> Div {
    h_flex().gap_6().flex_wrap().items_start().children(stats)
}

fn figure_value(text: SharedString, cx: &App) -> AnyElement {
    div()
        .text_heading()
        .font_semibold()
        .font_family(
            gpui_kit::component::ActiveTheme::theme(cx)
                .mono_font_family
                .clone(),
        )
        .child(text)
        .into_any_element()
}

/// Words in a value's place ("Hidden"), in the quieter ink: as large as a
/// number, so they stand on the line of the values beside them (#872).
fn said(words: SharedString, cx: &App) -> AnyElement {
    div()
        .text_heading()
        .text_color(look(cx).tokens.text2)
        .child(words)
        .into_any_element()
}

/// "—" for a number the network did not report. The help says that it
/// is not a zero.
fn not_reported(cx: &App) -> AnyElement {
    figure_value("—".into(), cx)
}

/// The post's latest views, likes and comments (and shares on Instagram
/// and TikTok), the views' change since the sync before, and its views
/// over time; engaged views first and the owner's numbers under them when
/// there are some, a Reel's insights under them. Nothing before a sync
/// found it.
pub fn post_numbers(bardo: &Bardo, post: &PublishedPost, id: &str, cx: &App) -> Option<Div> {
    let latest = post.latest()?;
    let network = post.publication.network();
    let insights = network.reads_insights();
    // The latest owner's numbers, and when they were read.
    let owned = post
        .latest_owner()
        .and_then(|snapshot| Some((snapshot.owner?, snapshot.taken_at)));
    let optional = |value: Option<u64>| match value {
        Some(n) => figure_value(count(bardo, n), cx),
        // Instagram leaves out what it has no data for: not a zero.
        None if insights => not_reported(cx),
        // The owner hides the number: the help says why.
        None => said(tr(bardo, Text::MetricHidden), cx),
    };
    let mut stats = Vec::new();
    // With engaged views first, the change line names the views it counts.
    let engaged = owned.is_some();
    if let Some((owner, _)) = &owned {
        stats.push(stat(
            tr(bardo, Text::MetricEngagedViews),
            figure_value(count(bardo, owner.engaged_views), cx),
            cx,
        ));
    }
    stats.push(stat(
        tr(bardo, Text::MetricViews),
        figure_value(count(bardo, latest.views), cx),
        cx,
    ));
    stats.push(stat(
        tr(bardo, Text::MetricLikes),
        optional(latest.likes),
        cx,
    ));
    stats.push(stat(
        tr(bardo, Text::MetricComments),
        optional(latest.comments),
        cx,
    ));
    if insights {
        stats.push(stat(
            tr(bardo, Text::MetricShares),
            optional(latest.insights.shares),
            cx,
        ));
    }
    let change_line = post.views_change().map(|n| {
        div()
            .text_caption()
            .text_color(look(cx).tokens.text2)
            .child(SharedString::from(bardo.text_with(
                if engaged {
                    Text::counted(
                        n.unsigned_abs(),
                        Text::MetricsViewsChangeOne,
                        Text::MetricsViewsChange,
                    )
                } else {
                    Text::MetricsChange
                },
                &[("change", &change(bardo, n))],
            )))
    });
    let chart = ViewsChart::of(&post_readings(post));
    Some(
        v_flex()
            .gap_2()
            .child(stat_row(stats))
            .children(change_line)
            .children(chart.map(|chart| {
                let id = format!("{id}-{}-views", post.publication.id);
                ViewsPlot::new(bardo, ElementId::Name(id.into()), chart, 56.)
            }))
            .children(owned.map(|(owner, read_at)| owner_numbers(bardo, &owner, read_at, cx)))
            .when(insights, |numbers| {
                numbers.child(insights_numbers(
                    bardo,
                    network,
                    &latest.insights,
                    latest.taken_at,
                    cx,
                ))
            }),
    )
}

/// A Reel's saves, reach, interactions and watch time, and where the
/// numbers come from and how late they run; TikTok has only the line
/// saying it reports no watch time or retention.
fn insights_numbers(
    bardo: &Bardo,
    network: Network,
    insights: &Insights,
    read_at: SystemTime,
    cx: &App,
) -> Div {
    let t = look(cx).tokens;
    let reel = network == Network::InstagramReels;
    let number = |value: Option<u64>| match value {
        Some(n) => figure_value(count(bardo, n), cx),
        None => not_reported(cx),
    };
    let time = |value: Option<std::time::Duration>, show: &dyn Fn(u64) -> String| match value {
        Some(time) => figure_value(show(time.as_secs()).into(), cx),
        None => not_reported(cx),
    };
    let line = bardo.text_with(
        if reel {
            Text::MetricsInstagramLine
        } else {
            Text::MetricsTikTokLine
        },
        &[("when", &bardo.time_ago(read_at))],
    );
    v_flex()
        .gap_2()
        .pt_2()
        .border_t(t.border_width)
        .border_color(t.border)
        .when(reel, |column| {
            column.child(stat_row(vec![
                stat(tr(bardo, Text::MetricSaves), number(insights.saves), cx),
                stat(tr(bardo, Text::MetricReach), number(insights.reach), cx),
                stat(
                    tr(bardo, Text::MetricInteractions),
                    number(insights.interactions),
                    cx,
                ),
                stat(
                    tr(bardo, Text::MetricAverageWatch),
                    time(insights.average_watch, &|secs| bardo.clock(secs)),
                    cx,
                ),
                stat(
                    tr(bardo, Text::MetricWatchTime),
                    time(insights.watch_time, &|secs| bardo.watch_time(secs / 60)),
                    cx,
                ),
            ]))
        })
        .child(kit::dated(
            "insights-read",
            div()
                .text_caption()
                .text_color(t.text2)
                .child(SharedString::from(line)),
            bardo,
            read_at,
        ))
}

/// The owner's numbers read at `read_at`: watch time, the average view, money
/// or "not monetized", and when YouTube Analytics was read and how late
/// it runs.
fn owner_numbers(bardo: &Bardo, owner: &OwnerMetrics, read_at: SystemTime, cx: &App) -> Div {
    let t = look(cx).tokens;
    let watch = stat_row(vec![
        stat(
            tr(bardo, Text::MetricWatchTime),
            figure_value(bardo.watch_time(owner.minutes_watched).into(), cx),
            cx,
        ),
        stat(
            tr(bardo, Text::MetricAverageView),
            figure_value(bardo.clock(owner.average_view_seconds).into(), cx),
            cx,
        ),
        stat(
            tr(bardo, Text::MetricAverageViewed),
            figure_value(bardo.percent(owner.average_view_share).into(), cx),
            cx,
        ),
    ]);
    v_flex()
        .gap_2()
        .pt_2()
        .border_t(t.border_width)
        .border_color(t.border)
        .child(watch)
        .child(money(bardo, owner, cx))
        .child(kit::dated(
            "owner-read",
            div()
                .text_caption()
                .text_color(t.text2)
                .child(SharedString::from(bardo.text_with(
                    Text::MetricsOwnerLine,
                    &[("when", &bardo.time_ago(read_at))],
                ))),
            bardo,
            read_at,
        ))
}

/// Revenue, RPM, CPM and playback-based CPM; "not monetized" outside the
/// Partner Program.
fn money(bardo: &Bardo, owner: &OwnerMetrics, cx: &App) -> Div {
    let Some(money) = owner.money() else {
        return stat_row(vec![stat(
            tr(bardo, Text::MetricRevenue),
            said(tr(bardo, Text::MetricNotMonetized), cx),
            cx,
        )]);
    };
    let amount = |amount| figure_value(bardo.money(amount).into(), cx);
    let rpm = owner
        .rpm()
        .map_or_else(|| figure_value("—".into(), cx), amount);
    stat_row(vec![
        stat(tr(bardo, Text::MetricRevenue), amount(money.revenue), cx),
        stat(tr(bardo, Text::MetricRpm), rpm, cx),
        stat(tr(bardo, Text::MetricCpm), amount(money.cpm), cx),
        stat(
            tr(bardo, Text::MetricPlaybackCpm),
            amount(money.playback_cpm),
            cx,
        ),
    ])
}

/// The post's retention curve as bars from zero, the tallest point at the
/// top, with the share still watching at the end. A bar that covers part
/// of one of `drops` takes the danger color.
pub fn retention(
    bardo: &Bardo,
    retention: &PostRetention,
    drops: &[RetentionDrop],
    id: &str,
    cx: &App,
) -> Option<Div> {
    let points = retention.curve.thinned(RETENTION_BARS);
    if points.is_empty() {
        return None;
    }
    let t = look(cx).tokens;
    let high = points
        .iter()
        .map(|point| point.watch.ten_thousandths())
        .max()
        .unwrap_or(0)
        .max(1);
    let height = 56.;
    let chart = h_flex()
        .id(hint_id(id, "retention-bars"))
        .h(kit::scaled(height))
        .w_full()
        .items_end()
        .gap(kit::scaled(1.))
        .children(points.iter().enumerate().map(|(index, point)| {
            let share = point.watch.ten_thousandths() as f32 / high as f32;
            // The bar stands for the stretch since the bar before it.
            let since = index
                .checked_sub(1)
                .map(|before| points[before].elapsed)
                .unwrap_or_default();
            let dropping = drops
                .iter()
                .any(|drop| drop.from < point.elapsed && drop.to > since);
            div()
                .flex_1()
                .h(kit::scaled((height * share).max(1.)))
                .rounded_t(t.radius.min(kit::fixed(1.)))
                .bg(if dropping { t.danger } else { t.accent_edge })
        }));
    let end = retention.curve.at_end().map(|share| {
        bardo.text_with(
            Text::MetricsRetentionEnd,
            &[("percent", &bardo.percent(share))],
        )
    });
    Some(
        v_flex()
            .gap_1()
            .max_w(kit::scaled(420.))
            .child(
                div()
                    .text_caption()
                    .font_semibold()
                    .child(tr(bardo, Text::MetricsRetention)),
            )
            .child(chart)
            .child(
                h_flex()
                    .justify_between()
                    .text_caption()
                    .text_color(t.text2)
                    .child(tr(bardo, Text::MetricsRetentionStart))
                    .children(end.map(SharedString::from)),
            ),
    )
}

/// The post's syncs, newest first: when, views, and the change.
pub fn history(bardo: &Bardo, post: &PublishedPost, cx: &App) -> Option<Div> {
    if post.history.len() < 2 {
        return None;
    }
    Some(
        v_flex()
            .gap_1()
            .child(
                div()
                    .text_caption()
                    .font_semibold()
                    .child(tr(bardo, Text::MetricsHistory)),
            )
            .child(readings(bardo, &post_readings(post), cx)),
    )
}

/// Where syncing stands, in a line: its progress while it runs, else
/// when the numbers were read.
pub fn sync_state(bardo: &Bardo, status: &MetricsStatus, id: &str, cx: &App) -> Div {
    let t = look(cx).tokens;
    if let Some(job) = status.job.as_ref().filter(|_| status.is_syncing()) {
        return h_flex()
            .gap_2()
            .items_center()
            .child(div().text_body().child(tr(bardo, Text::MetricsSyncing)))
            .child(div().w(kit::scaled(120.)).child(kit::progress(
                ElementId::Name(format!("{id}-progress").into()),
                job.progress().permille() as f32 / 10.0,
                None,
                cx,
            )));
    }
    let line = match status.last_checked {
        Some(at) => bardo.text_with(Text::MetricsSyncedAgo, &[("when", &bardo.time_ago(at))]),
        None => bardo.text(Text::MetricsNotSynced).into_owned(),
    };
    let line = div()
        .text_body()
        .text_color(t.text2)
        .child(SharedString::from(line));
    div().min_w_0().child(match status.last_checked {
        Some(at) => {
            let id = ElementId::Name(format!("{id}-synced").into());
            kit::dated(id, line, bardo, at).into_any_element()
        }
        None => line.into_any_element(),
    })
}

/// What keeps metrics from syncing: no key for YouTube posts, or the last
/// sync stopped (with its reason behind "Details").
pub fn sync_notices(bardo: &Bardo, status: &MetricsStatus, id: &'static str) -> Vec<Notice> {
    if status.tracked == 0 {
        return Vec::new();
    }
    let no_key = (!status.key_saved && status.with_key > 0).then(|| {
        Notice::new(
            "metrics-key",
            Tone::Warning,
            tr(bardo, Text::AttentionMetricsKey),
            kit::words(Text::MetricsMissingKey, bardo),
        )
        .actions(kit::way_action(
            "metrics-key-open",
            Text::MetricsMissingKey,
            bardo,
        ))
    });
    let stopped = (status.job.as_ref())
        .filter(|job| job.state() == JobState::Failed)
        .map(|job| {
            Notice::failed(
                id,
                tr(bardo, Text::MetricsSyncStopped),
                job.failure(),
                bardo,
            )
        });
    no_key.into_iter().chain(stopped).collect()
}

/// The post's state: when it went up, or that the last sync did not find
/// it, with that moment beside.
pub fn post_state(bardo: &Bardo, post: &PublishedPost, id: &str, cx: &App) -> Div {
    state_of(bardo, post, id, true, cx)
}

/// [`post_state`] over a button that connects the account: a refused
/// sign-in takes no other one.
pub fn post_state_over_connect(bardo: &Bardo, post: &PublishedPost, id: &str, cx: &App) -> Div {
    state_of(bardo, post, id, false, cx)
}

fn state_of(bardo: &Bardo, post: &PublishedPost, id: &str, way_out: bool, cx: &App) -> Div {
    let publication = &post.publication;
    if let Some(state) = bardo.upload_state(publication) {
        return upload_state(bardo, post, &state, id, way_out, cx);
    }
    let missing = publication.missing_since.is_some();
    let row = h_flex().gap_2().items_center().flex_wrap();
    let row = if missing {
        row.child(kit::chip(
            Tone::Warning,
            tr(bardo, Text::PublicationMissing),
            cx,
        ))
        .child(when_line(
            bardo,
            Text::PublicationPostedAt,
            publication.posted_at,
            cx,
        ))
    } else {
        // The moment says that it is posted: once, in the state itself.
        let when = bardo.time_ago(publication.posted_at);
        let posted = bardo.text_with(Text::PublicationPostedAt, &[("when", &when)]);
        row.child(kit::dated(
            "post-posted",
            kit::chip(Tone::Success, SharedString::from(posted), cx),
            bardo,
            publication.posted_at,
        ))
    };
    // Why it was not found shows under the state, where an ⓘ held it.
    let why = missing.then(|| {
        guide::note(
            bardo,
            ElementId::Name(format!("{id}-missing").into()),
            missing_hint(bardo, publication.network()),
            guide::refs::PERFORMANCE_POSTS,
            cx,
        )
    });
    v_flex().gap_1().child(row).children(why)
}

/// Why a post reads "Not found", naming its network.
fn missing_hint(bardo: &Bardo, network: Network) -> SharedString {
    bardo
        .text_with(
            Text::PublicationMissingHint,
            &[("network", &bardo.text(Text::NetworkName(network)))],
        )
        .into()
}

fn when_line(bardo: &Bardo, text: Text, at: SystemTime, cx: &App) -> gpui_kit::Stateful<Div> {
    let line = div()
        .text_body()
        .text_color(look(cx).tokens.text2)
        .child(SharedString::from(
            bardo.text_with(text, &[("when", &bardo.time_ago(at))]),
        ));
    kit::dated("post-when", line, bardo, at)
}

/// An upload's state in a few words.
pub fn upload_label(bardo: &Bardo, state: &UploadState) -> SharedString {
    match state {
        UploadState::Waiting => tr(bardo, Text::UploadStateWaiting),
        UploadState::Uploading(progress) => bardo
            .text_with(
                Text::UploadStateUploading,
                &[("percent", &format!("{}%", progress.permille() / 10))],
            )
            .into(),
        UploadState::Retrying => tr(bardo, Text::UploadStateRetrying),
        UploadState::Processing => tr(bardo, Text::UploadStateProcessing),
        UploadState::StillProcessing => tr(bardo, Text::UploadStateStillProcessing),
        UploadState::OverLimit { .. } => tr(bardo, Text::UploadStateOverLimit),
        UploadState::Scheduled(_) => tr(bardo, Text::UploadStateScheduled),
        UploadState::Due(_) => tr(bardo, Text::UploadStateDue),
        UploadState::Missed(_) => tr(bardo, Text::UploadStateMissed),
        UploadState::Published => tr(bardo, Text::UploadStatePublished),
        UploadState::DraftSent => tr(bardo, Text::UploadStateDraftSent),
        UploadState::Restricted => tr(bardo, Text::UploadStateRestricted),
        UploadState::Stopped => tr(bardo, Text::UploadStateStopped),
        UploadState::Failed { .. } => tr(bardo, Text::UploadStateFailed),
    }
}

/// The tone a state shows in, wherever it is said.
pub fn upload_tone(state: &UploadState) -> Tone {
    match state {
        UploadState::Waiting
        | UploadState::Uploading(_)
        | UploadState::Processing
        | UploadState::Scheduled(_)
        | UploadState::Due(_) => Tone::Info,
        UploadState::Retrying
        | UploadState::OverLimit { .. }
        | UploadState::StillProcessing
        | UploadState::Missed(_)
        | UploadState::Restricted => Tone::Warning,
        UploadState::Published | UploadState::DraftSent => Tone::Success,
        UploadState::Stopped => Tone::Neutral,
        UploadState::Failed { .. } => Tone::Danger,
    }
}

/// When Bardo posts an upload that is still on its way to the network.
pub(crate) fn goes_at(publication: &Publication, state: &UploadState) -> Option<SystemTime> {
    match state {
        UploadState::Waiting
        | UploadState::Uploading(_)
        | UploadState::Retrying
        | UploadState::Processing => publication.due(),
        _ => None,
    }
}

/// What a post that Bardo makes at its time depends on.
fn due_hint(agent_on: bool) -> Text {
    if agent_on {
        Text::UploadDueHintAgent
    } else {
        Text::UploadDueHint
    }
}

/// Where an uploaded post stands: its chip, a hint where it waits on the
/// network, and why it failed.
fn upload_state(
    bardo: &Bardo,
    post: &PublishedPost,
    state: &UploadState,
    id: &str,
    way_out: bool,
    cx: &App,
) -> Div {
    let publication = &post.publication;
    let network = bardo
        .text(Text::NetworkName(publication.network()))
        .into_owned();
    let with_network = |text: Text| bardo.text_with(text, &[("network", &network)]);
    let missing = publication.missing_since.is_some();
    let agent_on = bardo.background_agent_on();
    let hint: Option<SharedString> = match state {
        UploadState::Waiting | UploadState::Uploading(_) => None,
        UploadState::Retrying => Some(with_network(Text::UploadRetryingHint).into()),
        // Once processed it still waits for its time.
        UploadState::Processing if goes_at(publication, state).is_some() => {
            Some(tr(bardo, due_hint(agent_on)))
        }
        UploadState::Processing => Some(
            with_network(if publication.network().uploads_reels() {
                Text::UploadReelProcessingHint
            } else if publication.network().uploads_drafts() {
                Text::UploadDraftProcessingHint
            } else if publication.network().publishes_uploads() {
                Text::UploadPostProcessingHint
            } else {
                Text::UploadProcessingHint
            })
            .into(),
        ),
        UploadState::OverLimit {
            until,
            frees,
            used,
            total,
        } => Some(
            bardo
                .upload_over_limit_text(publication.network(), *until, *frees, *used, *total)
                .into(),
        ),
        UploadState::StillProcessing => Some(with_network(Text::UploadStillProcessingHint).into()),
        UploadState::Scheduled(_) => Some(with_network(Text::UploadScheduledHint).into()),
        UploadState::Due(_) => Some(tr(bardo, due_hint(agent_on))),
        UploadState::Missed(_) => Some(tr(
            bardo,
            if agent_on {
                Text::UploadMissedHintAgent
            } else {
                Text::UploadMissedHint
            },
        )),
        UploadState::Published if missing => Some(missing_hint(bardo, publication.network())),
        UploadState::Published => None,
        UploadState::DraftSent => Some(tr(bardo, Text::UploadDraftSentHint)),
        UploadState::Restricted => None,
        UploadState::Stopped => Some(with_network(Text::UploadStoppedHint).into()),
        UploadState::Failed { .. } => None,
    };
    let tone = if missing && matches!(state, UploadState::Published) {
        Tone::Warning
    } else {
        upload_tone(state)
    };
    let label = if missing && matches!(state, UploadState::Published) {
        tr(bardo, Text::PublicationMissing)
    } else {
        upload_label(bardo, state)
    };
    let chip = kit::chip(tone, label, cx);
    let done = matches!(
        state,
        UploadState::Published | UploadState::Restricted | UploadState::DraftSent
    );
    let row = h_flex()
        .gap_2()
        .items_center()
        .flex_wrap()
        .child(chip)
        .when(done, |row| {
            row.child(when_line(
                bardo,
                Text::UploadSentAt,
                publication.posted_at,
                cx,
            ))
        });
    let when = match state {
        UploadState::Scheduled(at) => Some((Text::UploadScheduledAt, *at)),
        UploadState::Due(at) => Some((Text::UploadDueAt, *at)),
        UploadState::Missed(at) => Some((Text::UploadMissedAt, *at)),
        UploadState::OverLimit { until, frees, .. } => Some((
            if *frees {
                Text::UploadOverLimitAt
            } else {
                Text::UploadOverLimitRetryAt
            },
            *until,
        )),
        _ => goes_at(publication, state).map(|at| (Text::UploadDueAt, at)),
    };
    let row = row.children(when.map(|(text, at)| {
        div()
            // Its own width at most: a long date wraps in a narrow window.
            .min_w_0()
            .max_w_full()
            .debug_selector(|| "upload-when".into())
            .text_body()
            .text_color(look(cx).tokens.text2)
            .child(SharedString::from(
                bardo.text_with(text, &[("when", &bardo.publish_time_text(at))]),
            ))
    }));
    // What the state means and what it waits for shows under it, where
    // an ⓘ held it: it is about what is on screen now.
    let said = hint.map(|hint| {
        guide::note(
            bardo,
            ElementId::Name(format!("{id}-upload").into()),
            hint,
            guide::refs::UPLOAD_STATES,
            cx,
        )
    });
    let mut column = v_flex()
        .gap_2()
        .child(v_flex().gap_1().child(row).children(said));
    if let UploadState::Uploading(progress) = state {
        column = column.child(kit::progress(
            ElementId::Name(format!("{id}-upload-progress").into()),
            progress.permille() as f32 / 10.0,
            None,
            cx,
        ));
    }
    if matches!(state, UploadState::Restricted) {
        // A scheduled one was kept private at its publish time; before it,
        // YouTube kept it private while processing it.
        let now = bardo_app::now();
        let scheduled = publication
            .upload()
            .and_then(|upload| upload.publish_at)
            .is_some_and(|at| at <= now);
        let hint = if scheduled {
            Text::UploadRestrictedScheduledHint
        } else {
            Text::UploadRestrictedHint
        };
        column = column
            .child(kit::said(Tone::Warning, hint, bardo, cx))
            .child(kept_private_help(bardo, id));
    }
    if let Some(issue) = publication
        .upload()
        .and_then(|upload| upload.issue.as_deref())
    {
        column = column.child(kit::notice(
            Tone::Warning,
            bardo.upload_issue_text(issue),
            cx,
        ));
    }
    if let UploadState::Failed { failure, .. } = state {
        let says = bardo.upload_failure_text(failure, publication.network());
        column = column.child(match failure {
            UploadFailure::ReconnectNeeded if way_out => {
                kit::said_as(Tone::Danger, Text::UploadFailureReconnect, says, bardo, cx)
            }
            _ => kit::notice(Tone::Danger, says, cx),
        });
    }
    column
}

/// Under a video YouTube kept private: the guide's list of causes, and
/// the audit's steps in Settings.
fn kept_private_help(bardo: &Bardo, id: &str) -> Div {
    let causes = kit::button_with_icon(
        ElementId::Name(format!("{id}-kept-private-causes").into()),
        Lucide::Info,
        tr(bardo, Text::UploadRestrictedCauses),
        kit::Rank::Quiet,
    )
    .on_click(|_, window, cx| guide::open_section(guide::refs::YOUTUBE_KEPT_PRIVATE, window, cx));
    let steps = kit::button_with_icon(
        ElementId::Name(format!("{id}-kept-private-steps").into()),
        Lucide::BookOpen,
        tr(bardo, Text::SetupStepByStep),
        kit::Rank::Quiet,
    )
    .on_click(|_, window, cx| guide::open_setup(SetupTarget::Audit(Network::YouTube), window, cx));
    h_flex()
        .flex_wrap()
        .gap_1()
        .child(kit::line_start(causes))
        .child(steps)
}

/// A line in muted text naming the post's network, with its button when it
/// says what the account needs.
fn network_line(bardo: &Bardo, text: Text, network: Network, cx: &App) -> AnyElement {
    v_flex()
        .gap_1()
        .items_start()
        .child(
            div()
                .text_body()
                .text_color(look(cx).tokens.text2)
                .child(SharedString::from(bardo.text_with(
                    text,
                    &[("network", &bardo.text(Text::NetworkName(network)))],
                ))),
        )
        .children(kit::ways_out(text, bardo))
        .into_any_element()
}

/// An Instagram or TikTok post's numbers, read through its account: what
/// a sync found, why there is none yet, or what the account needs.
fn insights_metrics(bardo: &Bardo, post: &PublishedPost, id: &str, cx: &App) -> Vec<AnyElement> {
    let publication = &post.publication;
    let network = publication.network();
    let mut shown = Vec::new();
    match post.access {
        Some(OwnerAccess::Connected) => {}
        Some(OwnerAccess::ReconnectNeeded) => shown.push(
            kit::said_as(
                Tone::Warning,
                Text::PublicationReconnectForMetrics,
                bardo.text_with(
                    Text::PublicationReconnectForMetrics,
                    &[("network", &bardo.text(Text::NetworkName(network)))],
                ),
                bardo,
                cx,
            )
            .into_any_element(),
        ),
        Some(OwnerAccess::NotConnected | OwnerAccess::NoAccount) | None => shown.push(
            network_line(bardo, Text::PublicationConnectForMetrics, network, cx),
        ),
    }
    match post_numbers(bardo, post, id, cx) {
        Some(numbers) => shown.push(numbers.into_any_element()),
        None if post.access == Some(OwnerAccess::Connected) => shown.extend(
            no_insights(publication, SystemTime::now())
                .map(|text| network_line(bardo, text, network, cx)),
        ),
        None => {}
    }
    shown
}

/// How long after posting Instagram's numbers may take to arrive.
const INSIGHTS_ARRIVE: Duration = Duration::from_secs(2 * 24 * 60 * 60);

/// Why a post of a connected account has no numbers: nothing of one that
/// the network no longer finds, whose state says so.
fn no_insights(publication: &Publication, now: SystemTime) -> Option<Text> {
    if publication.missing_since.is_some() {
        return None;
    }
    Some(match publication.checked_at {
        Some(checked) if publication.network() == Network::InstagramReels => {
            let late = |at: SystemTime| {
                let waited = at.duration_since(publication.posted_at);
                waited.is_ok_and(|waited| waited > INSIGHTS_ARRIVE)
            };
            if late(checked) {
                Text::MetricsInsightsNone
            } else if late(now) {
                // Not looked for since they were to arrive.
                Text::MetricsInsightsPending
            } else {
                Text::MetricsInsightsEmpty
            }
        }
        _ => Text::MetricsInsightsPending,
    })
}

/// The post's numbers on YouTube, and on Instagram and TikTok through
/// their account; on another network, that only the link is kept.
/// `over`, the curve over the project's cut, tints the drops on the curve.
pub fn post_metrics(
    bardo: &Bardo,
    post: &PublishedPost,
    over: Option<&CutRetention>,
    id: &str,
    cx: &App,
) -> Vec<AnyElement> {
    let network = post.publication.network();
    if network.reads_insights() {
        // An upload not yet a post (a TikTok draft, a Reel processing)
        // shows its upload state alone.
        if !post.publication.reads_insights() {
            return Vec::new();
        }
        return insights_metrics(bardo, post, id, cx);
    }
    if post.publication.upload().is_some() && !post.publication.has_public_metrics() {
        return Vec::new();
    }
    if !post.publication.has_public_metrics() {
        return vec![network_line(bardo, Text::PublicationNoMetrics, network, cx)];
    }
    let mut shown: Vec<AnyElement> = post_numbers(bardo, post, id, cx)
        .into_iter()
        .map(IntoElement::into_any_element)
        .collect();
    let drops: Vec<RetentionDrop> = over
        .filter(|over| Some(over.publication) == post.retention.as_ref().map(|r| r.publication))
        .map(|over| over.drops.iter().map(|drop| drop.drop).collect())
        .unwrap_or_default();
    shown.extend(
        post.retention
            .as_ref()
            .and_then(|curve| retention(bardo, curve, &drops, id, cx))
            .map(IntoElement::into_any_element),
    );
    shown
}

/// Opens the project's editor with the curve over the cut, at a drop's
/// start when given.
pub type ShowDrop = Rc<dyn Fn(Option<Duration>, &mut Window, &mut App)>;

/// Where the post's viewers leave: each drop of its curve with its time,
/// the viewers it loses and, while the cut lines up, the scene and
/// sentence playing there; `show` adds "Show in editor". `tour` marks it
/// for the Performance tour, in the scroll that holds it.
pub fn drops(
    bardo: &Bardo,
    over: &CutRetention,
    id: &str,
    show: Option<ShowDrop>,
    tour: Option<&ScrollHandle>,
    cx: &App,
) -> Div {
    let t = look(cx).tokens;
    let warning = if over.length.is_none() {
        Some(Text::RetentionNoLength)
    } else if !over.lined_up {
        Some(Text::RetentionChanged)
    } else {
        None
    };
    let opens = show.clone().filter(|_| !over.lined_up).map(|show| {
        kit::button(
            SharedString::from(format!("{id}-drops-show")),
            tr(bardo, Text::RetentionShowInEditor),
            kit::Rank::Secondary,
        )
        .on_click(move |_, window, cx| show(None, window, cx))
    });
    let rows = over.drops.iter().enumerate().map(|(index, drop)| {
        let place = over.lined_up.then(|| drop_place(bardo, drop));
        let at = drop.span.map(|(start, _)| start);
        let button = show
            .clone()
            .filter(|_| over.lined_up && at.is_some())
            .map(|show| {
                kit::button(
                    SharedString::from(format!("{id}-drop-show-{index}")),
                    tr(bardo, Text::RetentionShowInEditor),
                    kit::Rank::Quiet,
                )
                .on_click(move |_, window, cx| show(at, window, cx))
            });
        h_flex()
            .gap_2()
            .items_start()
            .child(
                div()
                    .mt(kit::scaled(2.))
                    .min_w(kit::scaled(18.))
                    .h(kit::scaled(18.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(t.radius.min(kit::fixed(4.)))
                    .border_1()
                    .border_color(t.danger)
                    .text_caption()
                    .text_color(t.danger)
                    .child((index + 1).to_string()),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(kit::scaled(2.))
                    .child(
                        div()
                            .text_caption()
                            .font_semibold()
                            .child(drop_when(bardo, drop)),
                    )
                    .child(
                        div()
                            .text_caption()
                            .text_color(t.text2)
                            .child(drop_lost(bardo, drop)),
                    )
                    .children(place.map(|(scene, sentence)| {
                        div()
                            .text_caption()
                            .text_color(t.text2)
                            .line_clamp(3)
                            .child(format!("{scene} · {sentence}"))
                    })),
            )
            .children(button)
    });
    let list = v_flex()
        .gap(kit::scaled(6.))
        .max_w(kit::scaled(420.))
        .child(
            div()
                .text_caption()
                .font_semibold()
                .child(tr(bardo, Text::RetentionDrops)),
        )
        .children(warning.map(|warning| kit::said(Tone::Warning, warning, bardo, cx)))
        .when(over.drops.is_empty(), |list| {
            list.child(
                div()
                    .text_caption()
                    .text_color(t.text2)
                    .child(tr(bardo, Text::RetentionNoDrops)),
            )
        })
        .children(rows)
        .children(opens.map(|button| h_flex().child(button)));
    if let Some(scroll) = tour {
        list.tour_anchor(
            TourAnchor::Control(Control::PerformanceDrops),
            Side::Left,
            Some(scroll),
        )
    } else {
        list
    }
}

#[cfg(test)]
mod tests {
    use bardo_app::bardo_domain::{
        NetworkAccountId, ProfileId, PublicationId, PublicationKind, RenderId, VideoProjectId,
    };

    use super::*;

    const DAY: Duration = Duration::from_secs(24 * 60 * 60);

    /// A post `days` old, looked for on its network just now.
    fn post(network: Network, days: u32) -> Publication {
        let now = SystemTime::now();
        Publication {
            id: PublicationId::new(),
            owner: ProfileId::new(),
            project: VideoProjectId::new(),
            account: NetworkAccountId::new(),
            network,
            render: RenderId::new(),
            link: None,
            kind: PublicationKind::Manual,
            insights_id: None,
            posted_at: now - DAY * days,
            linked_at: now - DAY * days,
            checked_at: Some(now),
            missing_since: None,
        }
    }

    #[test]
    fn numbers_are_awaited_only_while_they_may_come() {
        let said = |post: &Publication| no_insights(post, SystemTime::now());
        let reel = |days| said(&post(Network::InstagramReels, days));
        assert_eq!(reel(1), Some(Text::MetricsInsightsEmpty));
        assert_eq!(reel(12), Some(Text::MetricsInsightsNone));
        let unchecked = Publication {
            checked_at: None,
            ..post(Network::InstagramReels, 12)
        };
        assert_eq!(said(&unchecked), Some(Text::MetricsInsightsPending));
        let checked_early = Publication {
            checked_at: Some(SystemTime::now() - DAY * 11),
            ..post(Network::InstagramReels, 12)
        };
        assert_eq!(said(&checked_early), Some(Text::MetricsInsightsPending));
        // The state of one no longer found says why there is none.
        for days in [1, 12] {
            let gone = Publication {
                missing_since: Some(SystemTime::now()),
                ..post(Network::InstagramReels, days)
            };
            assert_eq!(said(&gone), None);
        }
    }
}
