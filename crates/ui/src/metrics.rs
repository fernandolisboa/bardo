//! Pieces that show a post's numbers (#29): its figures, its views over
//! time as bars, its syncs as a list, and where syncing stands. With the
//! channel's account connected (#79) the owner's numbers join them: engaged
//! views lead, then watch time, average view, money (or "not monetized")
//! and the retention curve, with how late YouTube Analytics runs. Instagram
//! and TikTok posts of connected accounts (#85) show their own numbers:
//! shares on both, and saves, reach, interactions and watch time on a
//! Reel; a number the network did not report shows as "—", never 0. The
//! Publish stage and the Performance screen share them; what they show
//! comes from `bardo_app`.

use std::rc::Rc;
use std::time::Duration;

use bardo_app::bardo_domain::{
    Insights, JobState, Network, OwnerMetrics, PostRetention, RetentionDrop,
};
use bardo_app::{
    Bardo, Control, CutRetention, MetricsStatus, OwnerAccess, PublishedPost, SetupTarget, Side,
    Text, TourAnchor, UploadState,
};
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::popover::Popover;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Div, ElementId, ScrollHandle, SharedString, Stateful, Window, div, px,
};

use crate::appearance::look;
use crate::editor::{drop_lost, drop_place, drop_when};
use crate::guide;
use crate::icons::Lucide;
use crate::kit::TextRoles as _;
use crate::kit::{self, Tone};
use crate::shell::tr;
use crate::tour::Anchored as _;

/// The most bars a chart draws: the latest syncs.
const MAX_BARS: usize = 30;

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

/// `values` (oldest first) as bars up to `bar` wide, the latest in the
/// accent. Bars rise from the lowest value so growth shows even on large
/// totals.
pub fn bars(
    id: impl Into<ElementId>,
    values: &[u64],
    height: f32,
    bar: f32,
    cx: &App,
) -> Stateful<Div> {
    let t = look(cx).tokens;
    let shown = &values[values.len().saturating_sub(MAX_BARS)..];
    let low = shown.iter().copied().min().unwrap_or(0);
    let high = shown.iter().copied().max().unwrap_or(0);
    let last = shown.len().saturating_sub(1);
    h_flex()
        .id(id)
        .h(kit::scaled(height))
        .w_full()
        .items_end()
        .gap(kit::scaled(2.))
        .children(shown.iter().enumerate().map(|(ix, value)| {
            // A fifth of the height for the lowest, the rest by growth.
            let share = if high == low {
                0.6
            } else {
                0.2 + 0.8 * (value - low) as f32 / (high - low) as f32
            };
            div()
                .flex_1()
                .max_w(kit::scaled(bar))
                .h(kit::scaled((height * share).max(2.)))
                .rounded_t(t.radius.min(px(2.)))
                .bg(if ix == last { t.accent } else { t.accent_edge })
        }))
}

/// A figure in a row of them: its label over its value.
fn stat(label: SharedString, value: AnyElement, cx: &App) -> Div {
    figure(label, None, value, cx)
}

/// A figure whose label has what it means behind an ⓘ.
fn stat_with(
    bardo: &Bardo,
    label: SharedString,
    hint: Option<(ElementId, SharedString)>,
    value: AnyElement,
    cx: &App,
) -> Div {
    let info =
        hint.map(|(id, hint)| guide::info(bardo, id, hint, guide::refs::PERFORMANCE_NUMBERS));
    figure(label, info, value, cx)
}

fn figure(label: SharedString, info: Option<Popover>, value: AnyElement, cx: &App) -> Div {
    let t = look(cx).tokens;
    v_flex()
        .gap(kit::scaled(2.))
        .min_w(kit::scaled(72.))
        .child(
            h_flex()
                .gap(kit::scaled(2.))
                .items_center()
                .child(div().text_caption().text_color(t.text2).child(label))
                .children(info),
        )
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

/// "Hidden", with why behind an ⓘ.
fn hidden(bardo: &Bardo, id: ElementId, cx: &App) -> AnyElement {
    h_flex()
        .gap_1()
        .items_center()
        .child(
            div()
                .text_body()
                .text_color(look(cx).tokens.text2)
                .child(tr(bardo, Text::MetricHidden)),
        )
        .child(guide::info(
            bardo,
            id,
            tr(bardo, Text::MetricHiddenHint),
            guide::refs::PERFORMANCE_NUMBERS,
        ))
        .into_any_element()
}

/// "—" for a number the network did not report, with why behind an ⓘ.
fn not_reported(bardo: &Bardo, network: Network, id: ElementId, cx: &App) -> AnyElement {
    h_flex()
        .gap_1()
        .items_center()
        .child(figure_value("—".into(), cx))
        .child(guide::info(
            bardo,
            id,
            SharedString::from(bardo.text_with(
                Text::MetricNotReportedHint,
                &[("network", &bardo.text(Text::NetworkName(network)))],
            )),
            guide::refs::PERFORMANCE_NUMBERS,
        ))
        .into_any_element()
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
    let optional = |value: Option<u64>, suffix: &str| match value {
        Some(n) => figure_value(count(bardo, n), cx),
        // Instagram leaves out what it has no data for: not a zero.
        None if insights => not_reported(bardo, network, hint_id(id, suffix), cx),
        None => hidden(bardo, hint_id(id, suffix), cx),
    };
    let mut stats = Vec::new();
    // With engaged views first, the change line names the views it counts.
    let engaged = owned.is_some();
    if let Some((owner, _)) = &owned {
        stats.push(stat_with(
            bardo,
            tr(bardo, Text::MetricEngagedViews),
            Some((
                hint_id(id, "engaged"),
                tr(bardo, Text::MetricEngagedViewsHint),
            )),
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
        optional(latest.likes, "likes"),
        cx,
    ));
    stats.push(stat(
        tr(bardo, Text::MetricComments),
        optional(latest.comments, "comments"),
        cx,
    ));
    if insights {
        stats.push(stat(
            tr(bardo, Text::MetricShares),
            optional(latest.insights.shares, "shares"),
            cx,
        ));
    }
    let change_line = post.views_change().map(|n| {
        div()
            .text_caption()
            .text_color(look(cx).tokens.text2)
            .child(SharedString::from(bardo.text_with(
                if engaged {
                    Text::MetricsViewsChange
                } else {
                    Text::MetricsChange
                },
                &[("change", &change(bardo, n))],
            )))
    });
    let views_over_time: Vec<u64> = post.history.iter().map(|s| s.views).collect();
    Some(
        v_flex()
            .gap_2()
            .child(stat_row(stats))
            .children(change_line)
            .when(views_over_time.len() > 1, |numbers| {
                numbers.child(bars(
                    ElementId::Name(format!("{id}-bars").into()),
                    &views_over_time,
                    40.,
                    18.,
                    cx,
                ))
            })
            .children(owned.map(|(owner, read_at)| owner_numbers(bardo, &owner, read_at, id, cx)))
            .when(insights, |numbers| {
                numbers.child(insights_numbers(
                    bardo,
                    network,
                    &latest.insights,
                    latest.taken_at,
                    id,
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
    read_at: std::time::SystemTime,
    id: &str,
    cx: &App,
) -> Div {
    let t = look(cx).tokens;
    let reel = network == Network::InstagramReels;
    let number = |value: Option<u64>, suffix: &str| match value {
        Some(n) => figure_value(count(bardo, n), cx),
        None => not_reported(bardo, network, hint_id(id, suffix), cx),
    };
    let time = |value: Option<std::time::Duration>, suffix: &str, show: &dyn Fn(u64) -> String| {
        match value {
            Some(time) => figure_value(show(time.as_secs()).into(), cx),
            None => not_reported(bardo, network, hint_id(id, suffix), cx),
        }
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
                stat(
                    tr(bardo, Text::MetricSaves),
                    number(insights.saves, "saves"),
                    cx,
                ),
                stat_with(
                    bardo,
                    tr(bardo, Text::MetricReach),
                    Some((hint_id(id, "reach-hint"), tr(bardo, Text::MetricReachHint))),
                    number(insights.reach, "reach"),
                    cx,
                ),
                stat_with(
                    bardo,
                    tr(bardo, Text::MetricInteractions),
                    Some((
                        hint_id(id, "interactions-hint"),
                        tr(bardo, Text::MetricInteractionsHint),
                    )),
                    number(insights.interactions, "interactions"),
                    cx,
                ),
                stat(
                    tr(bardo, Text::MetricAverageWatch),
                    time(insights.average_watch, "average-watch", &|secs| {
                        bardo.clock(secs)
                    }),
                    cx,
                ),
                stat(
                    tr(bardo, Text::MetricWatchTime),
                    time(insights.watch_time, "watch-time", &|secs| {
                        bardo.watch_time(secs / 60)
                    }),
                    cx,
                ),
            ]))
        })
        .child(
            div()
                .text_caption()
                .text_color(t.text2)
                .child(SharedString::from(line)),
        )
}

/// The owner's numbers read at `read_at`: watch time, the average view, money
/// or "not monetized", and when YouTube Analytics was read and how late
/// it runs.
fn owner_numbers(
    bardo: &Bardo,
    owner: &OwnerMetrics,
    read_at: std::time::SystemTime,
    id: &str,
    cx: &App,
) -> Div {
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
        .child(money(bardo, owner, id, cx))
        .child(
            div()
                .text_caption()
                .text_color(t.text2)
                .child(SharedString::from(bardo.text_with(
                    Text::MetricsOwnerLine,
                    &[("when", &bardo.time_ago(read_at))],
                ))),
        )
}

/// Revenue, RPM, CPM and playback-based CPM; "not monetized" outside the
/// Partner Program.
fn money(bardo: &Bardo, owner: &OwnerMetrics, id: &str, cx: &App) -> Div {
    let Some(money) = owner.money() else {
        return stat_row(vec![stat_with(
            bardo,
            tr(bardo, Text::MetricRevenue),
            Some((
                hint_id(id, "unpaid"),
                tr(bardo, Text::MetricNotMonetizedHint),
            )),
            div()
                .text_body()
                .text_color(look(cx).tokens.text2)
                .child(tr(bardo, Text::MetricNotMonetized))
                .into_any_element(),
            cx,
        )]);
    };
    let amount = |amount| figure_value(bardo.money(amount).into(), cx);
    let rpm = owner
        .rpm()
        .map_or_else(|| figure_value("—".into(), cx), amount);
    stat_row(vec![
        stat(tr(bardo, Text::MetricRevenue), amount(money.revenue), cx),
        stat_with(
            bardo,
            tr(bardo, Text::MetricRpm),
            Some((hint_id(id, "rpm"), tr(bardo, Text::MetricRpmHint))),
            rpm,
            cx,
        ),
        stat_with(
            bardo,
            tr(bardo, Text::MetricCpm),
            Some((hint_id(id, "cpm"), tr(bardo, Text::MetricCpmHint))),
            amount(money.cpm),
            cx,
        ),
        stat_with(
            bardo,
            tr(bardo, Text::MetricPlaybackCpm),
            Some((
                hint_id(id, "playback-cpm"),
                tr(bardo, Text::MetricPlaybackCpmHint),
            )),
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
                .rounded_t(t.radius.min(px(1.)))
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
                h_flex()
                    .gap(kit::scaled(2.))
                    .items_center()
                    .child(
                        div()
                            .text_caption()
                            .font_semibold()
                            .child(tr(bardo, Text::MetricsRetention)),
                    )
                    .child(guide::info(
                        bardo,
                        hint_id(id, "retention"),
                        tr(bardo, Text::MetricsRetentionHint),
                        guide::refs::PERFORMANCE_NUMBERS,
                    )),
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
    let t = look(cx).tokens;
    let rows = post
        .history
        .iter()
        .enumerate()
        .rev()
        .take(MAX_ROWS)
        .map(|(ix, snapshot)| {
            let delta = ix
                .checked_sub(1)
                .map(|before| post.history[before].views_to(snapshot));
            h_flex()
                .gap_3()
                .text_caption()
                .child(
                    div()
                        .flex_1()
                        .text_color(t.text2)
                        .child(SharedString::from(bardo.time_ago(snapshot.taken_at))),
                )
                .child(
                    div()
                        .w(kit::scaled(80.))
                        .text_right()
                        .whitespace_nowrap()
                        .child(count(bardo, snapshot.views)),
                )
                .child(
                    div()
                        .w(kit::scaled(80.))
                        .text_right()
                        .whitespace_nowrap()
                        .text_color(t.text2)
                        .child(SharedString::from(
                            delta.map_or_else(String::new, |n| change(bardo, n)),
                        )),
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
                    .child(tr(bardo, Text::MetricsHistory)),
            )
            .children(rows),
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
    div()
        .text_body()
        .text_color(t.text2)
        .child(SharedString::from(line))
}

/// What keeps metrics from syncing: no key for YouTube posts, or the last
/// sync stopped (with its reason behind "Details").
pub fn sync_notices(bardo: &Bardo, status: &MetricsStatus, id: &str, cx: &App) -> Vec<AnyElement> {
    let mut notices = Vec::new();
    if status.tracked == 0 {
        return notices;
    }
    if !status.key_saved && status.with_key > 0 {
        notices.push(
            kit::notice(Tone::Warning, tr(bardo, Text::MetricsMissingKey), cx).into_any_element(),
        );
    }
    if let Some(job) = status
        .job
        .as_ref()
        .filter(|job| job.state() == JobState::Failed)
    {
        let detail = job
            .failure()
            .map(|failure| SharedString::from(failure.detail.clone()));
        notices.push(
            h_flex()
                .gap_2()
                .items_center()
                .flex_wrap()
                .child(kit::notice(
                    Tone::Danger,
                    tr(bardo, Text::MetricsSyncStopped),
                    cx,
                ))
                .children(job.failure().map(|failure| {
                    div()
                        .text_caption()
                        .child(tr(bardo, Text::JobFailureKindName(failure.kind)))
                }))
                .children(detail.map(|detail| {
                    kit::details(
                        ElementId::Name(format!("{id}-failure").into()),
                        tr(bardo, Text::Details),
                        vec![detail],
                    )
                }))
                .into_any_element(),
        );
    }
    notices
}

/// The post's state (posted, or not found on the last sync) and when it
/// went up.
pub fn post_state(bardo: &Bardo, post: &PublishedPost, id: &str, cx: &App) -> Div {
    let publication = &post.publication;
    if let Some(state) = bardo.upload_state(publication) {
        return upload_state(bardo, post, &state, id, cx);
    }
    let chip = if publication.missing_since.is_some() {
        kit::chip(Tone::Warning, tr(bardo, Text::PublicationMissing), cx)
    } else {
        kit::chip(Tone::Success, tr(bardo, Text::PublicationPosted), cx)
    };
    h_flex()
        .gap_2()
        .items_center()
        .flex_wrap()
        .child(chip)
        .when(publication.missing_since.is_some(), |row| {
            row.child(guide::info(
                bardo,
                ElementId::Name(format!("{id}-missing").into()),
                missing_hint(bardo, publication.network()),
                guide::refs::PERFORMANCE_POSTS,
            ))
        })
        .child(when_line(
            bardo,
            Text::PublicationPostedAt,
            publication.posted_at,
            cx,
        ))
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

fn when_line(bardo: &Bardo, text: Text, at: std::time::SystemTime, cx: &App) -> Div {
    div()
        .text_body()
        .text_color(look(cx).tokens.text2)
        .child(SharedString::from(
            bardo.text_with(text, &[("when", &bardo.time_ago(at))]),
        ))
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

/// Where an uploaded post stands: its chip, a hint where it waits on the
/// network, and why it failed.
fn upload_state(
    bardo: &Bardo,
    post: &PublishedPost,
    state: &UploadState,
    id: &str,
    cx: &App,
) -> Div {
    let publication = &post.publication;
    let network = bardo
        .text(Text::NetworkName(publication.network()))
        .into_owned();
    let with_network = |text: Text| bardo.text_with(text, &[("network", &network)]);
    let missing = publication.missing_since.is_some();
    let agent_on = bardo.background_agent_on();
    let (tone, hint): (Tone, Option<SharedString>) = match state {
        UploadState::Waiting | UploadState::Uploading(_) => (Tone::Info, None),
        UploadState::Retrying => (
            Tone::Warning,
            Some(with_network(Text::UploadRetryingHint).into()),
        ),
        UploadState::Processing => (
            Tone::Info,
            Some(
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
        ),
        UploadState::OverLimit {
            until,
            frees,
            used,
            total,
        } => (
            Tone::Warning,
            Some(
                bardo
                    .upload_over_limit_text(publication.network(), *until, *frees, *used, *total)
                    .into(),
            ),
        ),
        UploadState::StillProcessing => (
            Tone::Warning,
            Some(with_network(Text::UploadStillProcessingHint).into()),
        ),
        UploadState::Scheduled(_) => (
            Tone::Info,
            Some(with_network(Text::UploadScheduledHint).into()),
        ),
        UploadState::Due(_) => (
            Tone::Info,
            Some(tr(
                bardo,
                if agent_on {
                    Text::UploadDueHintAgent
                } else {
                    Text::UploadDueHint
                },
            )),
        ),
        UploadState::Missed(_) => (
            Tone::Warning,
            Some(tr(
                bardo,
                if agent_on {
                    Text::UploadMissedHintAgent
                } else {
                    Text::UploadMissedHint
                },
            )),
        ),
        UploadState::Published if missing => (
            Tone::Warning,
            Some(missing_hint(bardo, publication.network())),
        ),
        UploadState::Published => (Tone::Success, None),
        UploadState::DraftSent => (Tone::Success, Some(tr(bardo, Text::UploadDraftSentHint))),
        UploadState::Restricted => (Tone::Warning, None),
        UploadState::Stopped => (
            Tone::Neutral,
            Some(with_network(Text::UploadStoppedHint).into()),
        ),
        UploadState::Failed { .. } => (Tone::Danger, None),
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
        .children(hint.map(|hint| {
            guide::info(
                bardo,
                ElementId::Name(format!("{id}-upload").into()),
                hint,
                guide::refs::UPLOAD_STATES,
            )
        }))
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
        _ => None,
    };
    let row = row.children(when.map(|(text, at)| {
        div()
            .text_body()
            .text_color(look(cx).tokens.text2)
            .child(SharedString::from(
                bardo.text_with(text, &[("when", &bardo.publish_time_text(at))]),
            ))
    }));
    let mut column = v_flex().gap_2().child(row);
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
        let now = std::time::SystemTime::now();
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
            .child(kit::notice(Tone::Warning, tr(bardo, hint), cx))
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
        column = column.child(kit::notice(
            Tone::Danger,
            bardo.upload_failure_text(failure, publication.network()),
            cx,
        ));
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
        .ml(kit::scaled(-6.))
        .child(causes)
        .child(steps)
}

/// A line in muted text naming the post's network.
fn network_line(bardo: &Bardo, text: Text, network: Network, cx: &App) -> AnyElement {
    div()
        .text_body()
        .text_color(look(cx).tokens.text2)
        .child(SharedString::from(bardo.text_with(
            text,
            &[("network", &bardo.text(Text::NetworkName(network)))],
        )))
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
            kit::notice(
                Tone::Warning,
                SharedString::from(bardo.text_with(
                    Text::PublicationReconnectForMetrics,
                    &[("network", &bardo.text(Text::NetworkName(network)))],
                )),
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
        None if post.access == Some(OwnerAccess::Connected) => {
            // Checked, with no numbers: Instagram's have not arrived.
            let text = if publication.checked_at.is_some() && network == Network::InstagramReels {
                Text::MetricsInsightsEmpty
            } else {
                Text::MetricsInsightsPending
            };
            shown.push(network_line(bardo, text, network, cx));
        }
        None => {}
    }
    shown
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
                    .rounded(t.radius.min(px(4.)))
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
            h_flex()
                .gap(kit::scaled(2.))
                .items_center()
                .child(
                    div()
                        .text_caption()
                        .font_semibold()
                        .child(tr(bardo, Text::RetentionDrops)),
                )
                .child(guide::info(
                    bardo,
                    hint_id(id, "drops"),
                    tr(bardo, Text::RetentionDropsHint),
                    guide::refs::PERFORMANCE_DROPS,
                )),
        )
        .children(warning.map(|warning| kit::notice(Tone::Warning, tr(bardo, warning), cx)))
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
