//! Takes the highlights made in a batch (#711) on while Bardo is open: when
//! it opens, whenever a job starts or ends, and every couple of seconds
//! while one goes on, since a job that is only still stopping ends with no
//! word of it. What comes next is decided in `bardo_app`; here a render's
//! review is checked off the UI thread, one at a time.

use std::time::Duration;

use bardo_app::Bardo;
use bardo_app::bardo_domain::{JobId, JobKind, JobState};
use gpui_kit::prelude::*;
use gpui_kit::{Entity, EventEmitter, Task};

/// How often a batch that goes on is looked at.
const EVERY: Duration = Duration::from_secs(2);

/// A batch was started, or a video of one stands otherwise: what the
/// screens show of it changed.
pub struct BatchesMoved;

pub struct Batches {
    bardo: Entity<Bardo>,
    /// The jobs of a batch's steps when it was last taken on.
    seen: Vec<(JobId, JobState)>,
    /// A render's review is being checked.
    checking: Option<Task<()>>,
    _ticks: Task<()>,
}

impl EventEmitter<BatchesMoved> for Batches {}

fn steps(bardo: &Bardo) -> Vec<(JobId, JobState)> {
    bardo
        .jobs()
        .iter()
        .filter(|job| {
            matches!(
                job.kind(),
                JobKind::HighlightMaking
                    | JobKind::HighlightVoice
                    | JobKind::NarratedPart
                    | JobKind::CaptionTranslation
                    | JobKind::Render
                    | JobKind::Metadata
            )
        })
        .map(|job| (job.id(), job.state()))
        .collect()
}

impl Batches {
    pub fn new(bardo: Entity<Bardo>, cx: &mut Context<Self>) -> Self {
        let ticks = cx.spawn(async move |this, cx| {
            loop {
                let ticked = this.update(cx, |this: &mut Self, cx| {
                    if this.bardo.read(cx).batches_go_on() {
                        this.go_on(cx);
                    }
                });
                if ticked.is_err() {
                    break;
                }
                cx.background_executor().timer(EVERY).await;
            }
        });
        Self {
            seen: steps(bardo.read(cx)),
            bardo,
            checking: None,
            _ticks: ticks,
        }
    }

    /// A job moved: one of a batch's steps may have started or ended.
    pub fn jobs_moved(&mut self, cx: &mut Context<Self>) {
        if steps(self.bardo.read(cx)) != self.seen {
            self.go_on(cx);
        }
    }

    /// Takes every batch on to what is due.
    pub fn go_on(&mut self, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        let review = bardo.advance_batches(self.checking.is_some());
        let now = steps(bardo);
        let moved = now != self.seen || review.is_some();
        self.seen = now;
        if let Some(review) = review {
            let checks = review.checks();
            self.checking = Some(cx.spawn(async move |this, cx| {
                let found = cx
                    .background_executor()
                    .spawn(async move { checks.run() })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    this.checking = None;
                    this.bardo.read(cx).batch_reviewed(review, found);
                    this.go_on(cx);
                    cx.emit(BatchesMoved);
                });
            }));
        }
        if moved {
            cx.emit(BatchesMoved);
        }
    }
}
