//! Posting a batch (#712, docs/spec/highlights.md): the calendar the posts
//! are laid out on, and how each network's own limit spreads them.
//!
//! - One highlight takes one slot of the calendar and goes to every account
//!   it has at that time: *three a day* is three highlights a day on each.
//! - A slot is a time of day on the wall clock of the user's zone, so 18:00
//!   stays 18:00 across a clock change. A time the change skips moves
//!   forward by the gap, and a repeated one is the first of the two, as in
//!   [`publish_time`]. When a moved time lands on or after the next one of
//!   its day, the two are one slot.
//! - The limits here only say what fits, before the user confirms. Each
//!   upload job holds to its network's limit by itself when it runs.

use std::time::{Duration, SystemTime};

use jiff::civil::{Date, Time};
use jiff::tz::TimeZone;

use crate::schedule::{parse_date, parse_time, timestamp};
use crate::{
    DateOrder, DraftRoom, PublishingLimit, ScheduleProblem, Zone, date_text, draft_room, local_time,
};

/// The most highlights a day a calendar takes.
pub const MOST_POSTS_A_DAY: usize = 6;

/// How long before its time a post is confirmed at the latest, for the
/// upload and the network's processing to be over by then.
pub const POSTING_LEAD: Duration = Duration::from_secs(30 * 60);

/// The videos YouTube takes a day from one Google Cloud project, unless
/// Google gave it more.
pub const YOUTUBE_UPLOADS_A_DAY: u32 = 100;

/// The order a batch's highlights go in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PostingOrder {
    /// The best score first; those with none last, as in the source.
    #[default]
    BestFirst,
    /// As they come in the source.
    Source,
}

impl PostingOrder {
    pub const ALL: [PostingOrder; 2] = [PostingOrder::BestFirst, PostingOrder::Source];

    pub fn code(self) -> &'static str {
        match self {
            PostingOrder::BestFirst => "best_first",
            PostingOrder::Source => "source",
        }
    }
}

/// Why a calendar cannot be laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CalendarProblem {
    /// The first day is no date, or has passed.
    FirstDay(ScheduleProblem),
    /// The time of day at this place in the list is no time.
    Time(usize),
    /// It is the same as one before it.
    Repeated(usize),
}

/// The next `count` times of a calendar that starts on `first_day` and
/// posts at each of `times` every day, in order. The first day is today, at
/// `now`, or later. Slots before `from` are passed over, so a calendar that
/// starts today starts with the times still to come.
pub fn posting_slots(
    first_day: &str,
    times: &[String],
    order: DateOrder,
    zone: &Zone,
    now: SystemTime,
    from: SystemTime,
    count: usize,
) -> Result<Vec<SystemTime>, CalendarProblem> {
    let mut date = parse_date(first_day, order).map_err(CalendarProblem::FirstDay)?;
    let mut clock: Vec<Time> = Vec::new();
    for (index, time) in times.iter().enumerate() {
        let time = parse_time(time).map_err(|_| CalendarProblem::Time(index))?;
        if clock.contains(&time) {
            return Err(CalendarProblem::Repeated(index));
        }
        clock.push(time);
    }
    clock.sort();
    if clock.is_empty() {
        return Err(CalendarProblem::Time(0));
    }
    let today = timestamp(now).to_zoned(zone.0.clone()).date();
    if date < today {
        return Err(CalendarProblem::FirstDay(ScheduleProblem::Past));
    }
    let mut slots: Vec<SystemTime> = Vec::with_capacity(count);
    let mut last = from.checked_sub(Duration::from_millis(1)).unwrap_or(from);
    while slots.len() < count {
        for time in &clock {
            let at = at_clock(date, *time, zone)
                .ok_or(CalendarProblem::FirstDay(ScheduleProblem::Date))?;
            if at > last && slots.len() < count {
                slots.push(at);
                last = at;
            }
        }
        date = date
            .tomorrow()
            .map_err(|_| CalendarProblem::FirstDay(ScheduleProblem::Date))?;
    }
    Ok(slots)
}

fn at_clock(date: Date, time: Time, zone: &Zone) -> Option<SystemTime> {
    zone.0
        .to_ambiguous_zoned(date.to_datetime(time))
        .compatible()
        .ok()
        .map(|zoned| SystemTime::from(zoned.timestamp()))
}

/// The first day a calendar starts with: tomorrow, as the user types it.
pub fn default_first_day(now: SystemTime, zone: &Zone, order: DateOrder) -> String {
    let tomorrow = timestamp(now)
        .to_zoned(zone.0.clone())
        .date()
        .tomorrow()
        .ok()
        .and_then(|date| at_clock(date, Time::midnight(), zone))
        .unwrap_or(now);
    date_text(&local_time(tomorrow, zone), order)
}

/// The hours a calendar of `a_day` posts starts with, spread between 9:00
/// and 21:00.
pub fn default_posting_hours(a_day: usize) -> Vec<u8> {
    match a_day.clamp(1, MOST_POSTS_A_DAY) {
        1 => vec![18],
        2 => vec![12, 18],
        3 => vec![9, 13, 18],
        4 => vec![9, 12, 15, 18],
        5 => vec![9, 12, 15, 18, 21],
        _ => vec![9, 11, 13, 15, 18, 21],
    }
}

/// When each of `count` more drafts can go to an inbox that holds those of
/// `sent`: now while there is room, then as places free. In order.
pub fn draft_slots(sent: &[SystemTime], now: SystemTime, count: usize) -> Vec<SystemTime> {
    let mut held = sent.to_vec();
    let mut at = now;
    (0..count)
        .map(|_| {
            if let DraftRoom::Full { at: frees } = draft_room(&held, at) {
                at = frees;
            }
            held.push(at);
            at
        })
        .collect()
}

/// Which of `planned` fit the account's publishing limit, in the order
/// given: no stretch of the limit's window may hold more posts than it
/// allows. `published` are the posts Bardo made on the account, `scheduled`
/// those it still will. What the network counts beyond Bardo's own came
/// from another app, nobody knows when, and is taken as made just now.
pub fn within_limit(
    limit: &PublishingLimit,
    now: SystemTime,
    published: &[SystemTime],
    scheduled: &[SystemTime],
    planned: &[SystemTime],
) -> Vec<bool> {
    let start = now
        .checked_sub(limit.window)
        .unwrap_or(SystemTime::UNIX_EPOCH);
    let mut counted: Vec<SystemTime> = published
        .iter()
        .copied()
        .filter(|at| *at > start && *at <= now)
        .collect();
    let others = (limit.used as usize).saturating_sub(counted.len());
    counted.extend(std::iter::repeat_n(now, others));
    counted.extend_from_slice(scheduled);
    let total = limit.total as usize;
    planned
        .iter()
        .map(|at| {
            counted.push(*at);
            // The windows the new post is in end at it, or at a later post.
            let fits = counted
                .iter()
                .filter(|end| **end >= *at && **end < *at + limit.window)
                .all(|end| {
                    let start = end.checked_sub(limit.window).unwrap_or(*end);
                    let within = counted
                        .iter()
                        .filter(|post| **post > start && **post <= *end);
                    within.count() <= total
                });
            if !fits {
                counted.pop();
            }
            fits
        })
        .collect()
}

/// When each of `count` more YouTube uploads can start: now while the day
/// has uploads left, then as the next days begin. `taken` is when each
/// upload of the profile started or will. YouTube's day starts at midnight
/// Pacific time.
pub fn youtube_starts(taken: &[SystemTime], now: SystemTime, count: usize) -> Vec<SystemTime> {
    let zone = youtube_zone();
    let day_of = |at: SystemTime| timestamp(at).to_zoned(zone.0.clone()).date();
    let mut days: Vec<Date> = taken.iter().copied().map(day_of).collect();
    let mut at = now;
    (0..count)
        .map(|_| {
            let mut day = day_of(at);
            while days.iter().filter(|taken| **taken == day).count()
                >= YOUTUBE_UPLOADS_A_DAY as usize
            {
                let Some((next, start)) = day.tomorrow().ok().and_then(|next| {
                    at_clock(next, Time::midnight(), &zone).map(|start| (next, start))
                }) else {
                    break;
                };
                (day, at) = (next, start);
            }
            days.push(day);
            at
        })
        .collect()
}

/// How many of `taken` are on YouTube's day of `now`.
pub fn youtube_uploads_today(taken: &[SystemTime], now: SystemTime) -> u32 {
    let zone = youtube_zone();
    let day_of = |at: SystemTime| timestamp(at).to_zoned(zone.0.clone()).date();
    let today = day_of(now);
    taken.iter().filter(|at| day_of(**at) == today).count() as u32
}

fn youtube_zone() -> Zone {
    // Without the zone's rules, its winter time: a day that starts an hour
    // late never lets more through.
    Zone::new(
        TimeZone::get("America/Los_Angeles")
            .unwrap_or_else(|_| TimeZone::fixed(jiff::tz::offset(-8))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse_rfc3339;

    const DAY: Duration = Duration::from_secs(24 * 60 * 60);
    const HOUR: Duration = Duration::from_secs(60 * 60);

    fn zone(name: &str) -> Zone {
        Zone::new(TimeZone::get(name).unwrap())
    }

    fn utc(text: &str) -> SystemTime {
        parse_rfc3339(text).unwrap()
    }

    fn all(texts: &[&str]) -> Vec<SystemTime> {
        texts.iter().map(|text| utc(text)).collect()
    }

    fn slots(
        first: &str,
        times: &[&str],
        zone: &Zone,
        from: &str,
        count: usize,
    ) -> Result<Vec<SystemTime>, CalendarProblem> {
        let times: Vec<String> = times.iter().map(|time| (*time).to_owned()).collect();
        posting_slots(
            first,
            &times,
            DateOrder::DayFirst,
            zone,
            utc(from),
            utc(from),
            count,
        )
    }

    #[test]
    fn today_is_a_first_day_until_midnight() {
        let zone = zone("America/Sao_Paulo");
        // 23:45 on the 5th there: the first slot half an hour away is the 6th's.
        let now = utc("2026-10-06T02:45:00Z");
        let slots = posting_slots(
            "05/10/2026",
            &["9:00".to_owned()],
            DateOrder::DayFirst,
            &zone,
            now,
            now + POSTING_LEAD,
            1,
        );
        assert_eq!(slots, Ok(vec![utc("2026-10-06T12:00:00Z")]));
    }

    #[test]
    fn three_a_day_fill_each_day_in_the_order_of_the_clock() {
        let sao_paulo = zone("America/Sao_Paulo");
        assert_eq!(
            slots(
                "05/10/2026",
                &["18:00", "9:00", "13:00"],
                &sao_paulo,
                "2026-10-04T12:00:00Z",
                4
            ),
            Ok(all(&[
                "2026-10-05T12:00:00Z",
                "2026-10-05T16:00:00Z",
                "2026-10-05T21:00:00Z",
                "2026-10-06T12:00:00Z",
            ]))
        );
        assert_eq!(
            slots(
                "05/10/2026",
                &["9:00"],
                &sao_paulo,
                "2026-10-04T12:00:00Z",
                0
            ),
            Ok(Vec::new())
        );
    }

    #[test]
    fn a_calendar_that_starts_today_starts_with_the_times_to_come() {
        let sao_paulo = zone("America/Sao_Paulo");
        // 13:00 in São Paulo: 9:00 went by, and 13:00 is right now.
        assert_eq!(
            slots(
                "04/10/2026",
                &["9:00", "13:00", "18:00"],
                &sao_paulo,
                "2026-10-04T16:00:00Z",
                3
            ),
            Ok(all(&[
                "2026-10-04T16:00:00Z",
                "2026-10-04T21:00:00Z",
                "2026-10-05T12:00:00Z",
            ]))
        );
        assert_eq!(
            slots(
                "04/10/2026",
                &["9:00"],
                &sao_paulo,
                "2026-10-04T16:00:00Z",
                1
            ),
            Ok(all(&["2026-10-05T12:00:00Z"])),
            "all of today went by"
        );
        // Still the 4th in São Paulo, though UTC is on the 5th.
        assert!(
            slots(
                "04/10/2026",
                &["23:30"],
                &sao_paulo,
                "2026-10-05T01:00:00Z",
                1
            )
            .is_ok()
        );
        assert_eq!(
            slots(
                "03/10/2026",
                &["9:00"],
                &sao_paulo,
                "2026-10-04T16:00:00Z",
                1
            ),
            Err(CalendarProblem::FirstDay(ScheduleProblem::Past))
        );
    }

    #[test]
    fn the_hour_on_the_wall_stays_across_a_clock_change() {
        let new_york = zone("America/New_York");
        // 2027-03-14: 02:00 jumps to 03:00.
        assert_eq!(
            slots(
                "13/03/2027",
                &["18:00"],
                &new_york,
                "2027-03-10T00:00:00Z",
                3
            ),
            Ok(all(&[
                "2027-03-13T23:00:00Z",
                "2027-03-14T22:00:00Z",
                "2027-03-15T22:00:00Z",
            ])),
            "23 hours between the first two"
        );
        // 2026-11-01: 02:00 goes back to 01:00.
        assert_eq!(
            slots(
                "31/10/2026",
                &["18:00"],
                &new_york,
                "2026-10-20T00:00:00Z",
                2
            ),
            Ok(all(&["2026-10-31T22:00:00Z", "2026-11-01T23:00:00Z"])),
            "25 hours"
        );
    }

    #[test]
    fn a_skipped_time_moves_and_one_it_lands_on_is_the_same_slot() {
        let new_york = zone("America/New_York");
        assert_eq!(
            slots(
                "14/03/2027",
                &["2:30", "3:30"],
                &new_york,
                "2027-03-10T00:00:00Z",
                3
            ),
            Ok(all(&[
                "2027-03-14T07:30:00Z",
                "2027-03-15T06:30:00Z",
                "2027-03-15T07:30:00Z",
            ])),
            "2:30 is 3:30 that day: one post, not two at once"
        );
        assert_eq!(
            slots(
                "14/03/2027",
                &["2:30", "3:15"],
                &new_york,
                "2027-03-10T00:00:00Z",
                2
            ),
            Ok(all(&["2027-03-14T07:30:00Z", "2027-03-15T06:30:00Z"])),
            "never out of order"
        );
        assert_eq!(
            slots(
                "01/11/2026",
                &["1:30"],
                &new_york,
                "2026-10-20T00:00:00Z",
                2
            ),
            Ok(all(&["2026-11-01T05:30:00Z", "2026-11-02T06:30:00Z"])),
            "a repeated time posts once, at the first"
        );
        // A zone that skipped midnight (São Paulo did, until 2019).
        assert_eq!(
            slots(
                "04/11/2018",
                &["0:00"],
                &zone("America/Sao_Paulo"),
                "2018-11-01T00:00:00Z",
                1
            ),
            Ok(all(&["2018-11-04T03:00:00Z"]))
        );
    }

    #[test]
    fn what_cannot_be_read_says_which_field() {
        let z = Zone::utc();
        let from = "2026-10-04T12:00:00Z";
        assert_eq!(
            slots("31/02/2027", &["9:00"], &z, from, 1),
            Err(CalendarProblem::FirstDay(ScheduleProblem::Date))
        );
        assert_eq!(
            slots("05/10/2026", &["9:00", "noon"], &z, from, 1),
            Err(CalendarProblem::Time(1))
        );
        assert_eq!(
            slots("05/10/2026", &["9:00", "18:00", "09:00"], &z, from, 1),
            Err(CalendarProblem::Repeated(2))
        );
        assert_eq!(
            slots("05/10/2026", &[], &z, from, 1),
            Err(CalendarProblem::Time(0))
        );
    }

    #[test]
    fn a_calendar_starts_tomorrow_with_as_many_hours_as_posts() {
        let sao_paulo = zone("America/Sao_Paulo");
        assert_eq!(
            default_first_day(utc("2026-12-31T23:00:00Z"), &sao_paulo, DateOrder::DayFirst),
            "01/01/2027"
        );
        // Tomorrow starts at 1:00: midnight was skipped.
        assert_eq!(
            default_first_day(
                utc("2018-11-03T15:00:00Z"),
                &sao_paulo,
                DateOrder::MonthFirst
            ),
            "11/04/2018"
        );
        for a_day in 1..=MOST_POSTS_A_DAY {
            let hours = default_posting_hours(a_day);
            assert_eq!(hours.len(), a_day);
            assert!(hours.is_sorted());
        }
    }

    #[test]
    fn drafts_go_five_at_once_and_the_rest_as_places_free() {
        let now = utc("2026-10-04T12:00:00Z");
        let mut expected = vec![now; 5];
        expected.extend(vec![now + DAY; 5]);
        expected.push(now + 2 * DAY);
        assert_eq!(draft_slots(&[], now, 11), expected);
        // Three are there already, from different hours.
        let sent = [now - 20 * HOUR, now - 2 * HOUR, now - 30 * HOUR, now - HOUR];
        assert_eq!(
            draft_slots(&sent, now, 4),
            [now, now, now + 4 * HOUR, now + 22 * HOUR]
        );
    }

    fn limit(used: u32, total: u32) -> PublishingLimit {
        PublishingLimit {
            used,
            total,
            window: DAY,
        }
    }

    #[test]
    fn a_window_holds_as_many_posts_as_the_limit_allows() {
        let now = utc("2026-10-04T12:00:00Z");
        let planned = [now + HOUR, now + 2 * HOUR, now + 3 * HOUR, now + 26 * HOUR];
        assert_eq!(
            within_limit(&limit(0, 2), now, &[], &[], &planned),
            [true, true, false, true]
        );
        assert_eq!(
            within_limit(&limit(0, 0), now, &[], &[], &planned[..1]),
            [false]
        );
    }

    #[test]
    fn what_was_posted_and_what_is_scheduled_take_their_places() {
        let now = utc("2026-10-04T12:00:00Z");
        // One of Bardo's 20 hours ago, one of another app's.
        assert_eq!(
            within_limit(
                &limit(2, 2),
                now,
                &[now - 20 * HOUR, now - 40 * HOUR],
                &[],
                &[now + HOUR, now + 5 * HOUR, now + 6 * HOUR, now + 25 * HOUR]
            ),
            [false, true, false, true],
            "Bardo's leaves the window 4 hours from now"
        );
        // A post already scheduled later is not pushed over either.
        assert_eq!(
            within_limit(
                &limit(0, 2),
                now,
                &[],
                &[now + 10 * HOUR, now + 11 * HOUR],
                &[now + HOUR, now + 36 * HOUR]
            ),
            [false, true]
        );
    }

    #[test]
    fn uploads_past_the_days_quota_start_the_next_pacific_day() {
        // 21:00 on the 4th in Los Angeles.
        let now = utc("2026-10-05T04:00:00Z");
        let midnight = utc("2026-10-05T07:00:00Z");
        let mut taken = vec![now - HOUR; 98];
        taken.push(now - 22 * HOUR); // the day before, there
        assert_eq!(youtube_uploads_today(&taken, now), 98);
        assert_eq!(
            youtube_starts(&taken, now, 4),
            [now, now, midnight, midnight]
        );
        taken.extend(vec![midnight + HOUR; 99]);
        assert_eq!(
            youtube_starts(&taken, now, 4),
            [now, now, midnight, midnight + DAY]
        );
    }
}
