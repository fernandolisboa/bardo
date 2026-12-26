//! Views over time as a chart draws them (#872): which readings it shows,
//! where each goes, and which one the pointer or the keyboard is on. The
//! height counts from zero and the way across is time, so a reading stands
//! over the moment it was taken. Pure: `ui` draws it.

use std::time::SystemTime;

use crate::{Bardo, Text};

/// The fewest readings a chart draws. Under it the numbers and how they
/// changed say it better.
pub const CHART_FROM: usize = 4;

/// The most readings a chart draws: a channel synced every few hours has
/// thousands in a year, more than the chart has pixels.
const MOST: usize = 120;

/// The views a sync read, and when.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ViewsReading {
    pub at: SystemTime,
    pub views: u64,
}

/// A reading in the chart: `x` from the first (0) to the last (1), `y`
/// from zero views (0) to the highest reading (1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChartPoint {
    pub reading: ViewsReading,
    pub x: f32,
    pub y: f32,
}

/// Where the keyboard goes along the chart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChartStep {
    Previous,
    Next,
    First,
    Last,
}

/// At least [`CHART_FROM`] readings, oldest first, each in its place.
#[derive(Debug, Clone, PartialEq)]
pub struct ViewsChart {
    points: Vec<ChartPoint>,
    highest: usize,
}

impl ViewsChart {
    /// The chart of `readings` (oldest first); `None` under
    /// [`CHART_FROM`] of them. Past the most it draws, it keeps some spread
    /// evenly, always with the first, the highest and the last.
    pub fn of(readings: &[ViewsReading]) -> Option<Self> {
        if readings.len() < CHART_FROM {
            return None;
        }
        let shown = thinned(readings);
        let highest = highest(&shown);
        let (from, top) = (shown[0].at, shown[highest].views);
        let since = |at: SystemTime| at.duration_since(from).unwrap_or_default().as_secs_f64();
        let span = since(shown[shown.len() - 1].at);
        let last = shown.len() - 1;
        let points = shown
            .into_iter()
            .enumerate()
            .map(|(ix, reading)| ChartPoint {
                reading,
                x: if span > 0. {
                    (since(reading.at) / span) as f32
                } else {
                    ix as f32 / last as f32
                },
                y: if top == 0 {
                    0.
                } else {
                    (reading.views as f64 / top as f64) as f32
                },
            })
            .collect();
        Some(Self { points, highest })
    }

    pub fn points(&self) -> &[ChartPoint] {
        &self.points
    }

    /// The reading with the most views; of equal ones, the latest.
    pub fn highest(&self) -> ChartPoint {
        self.points[self.highest]
    }

    /// The index of the last reading.
    pub fn last(&self) -> usize {
        self.points.len() - 1
    }

    /// The reading closest to `x` across the chart.
    pub fn nearest(&self, x: f32) -> usize {
        let after = self.points.partition_point(|point| point.x < x);
        let Some(before) = after.checked_sub(1) else {
            return 0;
        };
        match self.points.get(after) {
            Some(next) if next.x - x < x - self.points[before].x => after,
            _ => before,
        }
    }

    /// Where `step` leads from the reading at `from`, stopping at the ends.
    pub fn step(&self, from: usize, step: ChartStep) -> usize {
        let last = self.last();
        match step {
            ChartStep::Previous => from.min(last).saturating_sub(1),
            ChartStep::Next => (from + 1).min(last),
            ChartStep::First => 0,
            ChartStep::Last => last,
        }
    }
}

fn highest(readings: &[ViewsReading]) -> usize {
    readings
        .iter()
        .enumerate()
        .max_by_key(|(_, reading)| reading.views)
        .map_or(0, |(ix, _)| ix)
}

fn thinned(readings: &[ViewsReading]) -> Vec<ViewsReading> {
    if readings.len() <= MOST {
        return readings.to_vec();
    }
    // One place is the highest's, which the even steps may pass over.
    let steps = MOST - 1;
    let mut kept: Vec<usize> = (0..steps)
        .map(|step| step * (readings.len() - 1) / (steps - 1))
        .chain([highest(readings)])
        .collect();
    kept.sort_unstable();
    kept.dedup();
    kept.into_iter().map(|ix| readings[ix]).collect()
}

impl Bardo {
    /// What a chart says of one of its readings: its views, to the digit
    /// (`13,800 views`), and its moment (`Sun, October 4, 2026, 6:00 PM`).
    pub fn reading_text(&self, reading: ViewsReading) -> (String, String) {
        let views = match reading.views {
            1 => self.text(Text::MetricsOneView).into_owned(),
            views => {
                let views = self.catalog.grouped(views);
                self.text_with(Text::MetricsChartReading, &[("views", &views)])
            }
        };
        let at = bardo_domain::local_time(reading.at, &self.zone);
        (views, self.catalog.date_time_here(&at))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use bardo_storage::{Database, MemorySecretStore};

    use super::*;
    use crate::{Repositories, testing};

    const DAY: u64 = 86_400;

    /// Readings from (days since the first, views).
    fn readings(taken: &[(u64, u64)]) -> Vec<ViewsReading> {
        taken
            .iter()
            .map(|&(day, views)| ViewsReading {
                at: SystemTime::UNIX_EPOCH + Duration::from_secs(day * DAY),
                views,
            })
            .collect()
    }

    fn chart(taken: &[(u64, u64)]) -> ViewsChart {
        ViewsChart::of(&readings(taken)).unwrap()
    }

    #[test]
    fn under_four_readings_there_is_no_chart() {
        let taken = readings(&[(0, 1), (1, 2), (2, 3)]);
        for n in 0..=3 {
            assert_eq!(ViewsChart::of(&taken[..n]), None, "{n} readings");
        }
    }

    #[test]
    fn a_reading_stands_over_its_moment_and_rises_from_zero() {
        let chart = chart(&[(0, 100), (1, 200), (5, 400), (10, 300)]);
        let places: Vec<(f32, f32)> = chart.points().iter().map(|p| (p.x, p.y)).collect();
        assert_eq!(places, [(0., 0.25), (0.1, 0.5), (0.5, 1.), (1., 0.75)]);
        assert_eq!(chart.highest().reading.views, 400);
        assert_eq!(chart.last(), 3);
    }

    #[test]
    fn of_equal_readings_the_latest_is_the_highest() {
        let chart = chart(&[(0, 5), (1, 9), (2, 9), (3, 9)]);
        assert_eq!(chart.highest(), chart.points()[3]);
    }

    #[test]
    fn no_views_lie_on_the_ground_and_one_moment_still_spreads() {
        let flat = chart(&[(0, 0), (0, 0), (0, 0), (0, 0), (0, 0)]);
        assert!(flat.points().iter().all(|point| point.y == 0.));
        let xs: Vec<f32> = flat.points().iter().map(|point| point.x).collect();
        assert_eq!(xs, [0., 0.25, 0.5, 0.75, 1.]);
    }

    #[test]
    fn sixty_readings_all_show_and_thousands_keep_their_ends_and_peak() {
        let sixty: Vec<(u64, u64)> = (0..60).map(|day| (day, day * 10)).collect();
        assert_eq!(chart(&sixty).points().len(), 60);

        let mut many: Vec<(u64, u64)> = (0..3_000).map(|day| (day, day)).collect();
        many[1_234].1 = 50_000;
        let chart = chart(&many);
        assert!(chart.points().len() <= MOST);
        assert_eq!(chart.points()[0].reading.views, 0);
        assert_eq!(chart.points()[chart.last()].reading.views, 2_999);
        assert_eq!(chart.highest().reading.views, 50_000);
        assert!(chart.points().is_sorted_by(|a, b| a.x < b.x));
    }

    #[test]
    fn the_pointer_is_on_the_closest_reading() {
        let chart = chart(&[(0, 1), (2, 2), (8, 3), (10, 4)]);
        for (x, ix) in [(-1., 0), (0.09, 0), (0.12, 1), (0.6, 2), (0.95, 3), (2., 3)] {
            assert_eq!(chart.nearest(x), ix, "at {x}");
        }
    }

    #[test]
    fn the_keyboard_stops_at_the_ends() {
        let chart = chart(&[(0, 1), (1, 2), (2, 3), (3, 4)]);
        assert_eq!(chart.step(3, ChartStep::Next), 3);
        assert_eq!(chart.step(3, ChartStep::Previous), 2);
        assert_eq!(chart.step(0, ChartStep::Previous), 0);
        assert_eq!(chart.step(2, ChartStep::First), 0);
        assert_eq!(chart.step(1, ChartStep::Last), 3);
        // A chart with fewer readings than it had when the key was last used.
        assert_eq!(chart.step(9, ChartStep::Previous), 2);
    }

    #[test]
    fn a_reading_says_its_views_and_moment_in_each_language() {
        let mut app = Bardo::start(
            Repositories::shared(
                Arc::new(Database::open_in_memory().unwrap()),
                Arc::new(MemorySecretStore::default()),
            ),
            testing::providers(),
            Some("en-US"),
        )
        .unwrap();
        let taken = readings(&[(0, 13_800), (0, 1)]);
        for (language, ix, views) in [
            (bardo_domain::UiLanguage::EnUs, 0, "13,800 views"),
            (bardo_domain::UiLanguage::EnUs, 1, "1 view"),
            (bardo_domain::UiLanguage::PtBr, 0, "13.800 visualizações"),
            (bardo_domain::UiLanguage::PtBr, 1, "1 visualização"),
        ] {
            app.set_ui_language(language).unwrap();
            let (said, when) = app.reading_text(taken[ix]);
            assert_eq!(said, views);
            // The epoch, in whatever zone the computer is.
            assert!(when.contains("1970") || when.contains("1969"), "{when}");
        }
    }
}
