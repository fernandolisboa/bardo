//! Takes the videos that run ahead (#506) on while Bardo is open: when it
//! opens, whenever a job starts or ends, and every couple of seconds while
//! one goes, since the user may change the video or bring its folder back.
//! With them go the AI reviews that follow work that ended (#789). What
//! comes next is decided in `bardo_app`.

use std::time::Duration;

use bardo_app::{Bardo, RunCheck};
use gpui_kit::prelude::*;
use gpui_kit::{Entity, EventEmitter, Task};

/// How often the runs ahead that go are looked at.
const EVERY: Duration = Duration::from_secs(2);

/// A run ahead started, took a step or ended, or a review that follows a
/// video's work started or was held: what the screens show of its
/// video changed.
pub struct RunsMoved;

pub struct RunsAhead {
    bardo: Entity<Bardo>,
    /// The job queue's revision when they were last taken on.
    seen: u64,
    /// The check of the cut one of them is about to render.
    checking: Option<Task<()>>,
    _ticks: Task<()>,
}

impl EventEmitter<RunsMoved> for RunsAhead {}

impl RunsAhead {
    pub fn new(bardo: Entity<Bardo>, cx: &mut Context<Self>) -> Self {
        let ticks = cx.spawn(async move |this, cx| {
            loop {
                if this
                    .update(cx, |this: &mut Self, cx| this.go_on(cx))
                    .is_err()
                {
                    break;
                }
                cx.background_executor().timer(EVERY).await;
            }
        });
        // What ended as Bardo closed is followed now.
        bardo.read(cx).start_due_reviews();
        Self {
            seen: bardo.read(cx).jobs_revision(),
            bardo,
            checking: None,
            _ticks: ticks,
        }
    }

    /// A job moved: one of a run ahead's may have started or ended.
    pub fn jobs_moved(&mut self, cx: &mut Context<Self>) {
        let now = self.bardo.read(cx).jobs_revision();
        if now != self.seen {
            self.seen = now;
            // What it left to film starts first: a run ahead waits for it.
            self.bardo.read(cx).film_after_jobs();
            if self.bardo.read(cx).start_due_reviews() {
                cx.emit(RunsMoved);
            }
            self.go_on(cx);
        }
    }

    /// Takes every one that goes as far as it goes now.
    pub fn go_on(&mut self, cx: &mut Context<Self>) {
        let bardo = self.bardo.read(cx);
        if !bardo.runs_ahead_go_on() {
            return;
        }
        let moved = bardo.advance_runs_ahead();
        let check = bardo.take_run_check();
        if moved || check.is_some() {
            cx.emit(RunsMoved);
        }
        // Measuring the mix takes a few seconds.
        if let Some(check) = check {
            self.checking = Some(cx.spawn(async move |this, cx| {
                let RunCheck { video, checks } = check;
                let found = cx
                    .background_executor()
                    .spawn(async move { checks.run() })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    this.checking = None;
                    this.bardo.read(cx).run_checked(video, found);
                    this.go_on(cx);
                    cx.emit(RunsMoved);
                });
            }));
        }
    }
}
