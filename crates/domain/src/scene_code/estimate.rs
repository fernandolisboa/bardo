//! What is left to pay of a writing (docs/spec/custom-scenes.md § *What it
//! costs*): the calls to come, at most and as they usually go. What each
//! call weighs is its maker's.

use super::{CodeWriting, MAX_CORRECTIONS, WritingStep};

/// How often a first code is corrected, and a second one, by the spike's
/// count of twenty: 6 with none, 11 with one, 3 with two.
const FIRST_CORRECTION: f64 = 14.0 / 20.0;
const SECOND_CORRECTION: f64 = 3.0 / 14.0;

/// A kind of call by what it weighs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SizedCall {
    /// The scene code from the subject alone.
    Write,
    /// The scene code from a change note, with the frames of the one it
    /// starts from.
    WriteFromFrames,
    /// A frame check that accepts, or one of a checker apart, which only
    /// judges.
    Judge,
    /// A frame check of the writer's that brings the corrected code.
    JudgeAndCorrect,
    /// A correction by the writer after a checker apart, or after a code
    /// that was refused.
    Correct,
}

impl SizedCall {
    /// Whether it goes to who checks.
    pub fn is_a_check(self) -> bool {
        matches!(self, Self::Judge | Self::JudgeAndCorrect)
    }
}

/// Calls to come, each kind with how many: a share for the usual figure.
pub type SizedCalls = Vec<(SizedCall, f64)>;

/// What is left to pay of a writing.
#[derive(Debug, Clone, PartialEq)]
pub struct WritingLeft {
    pub usual: SizedCalls,
    pub highest: SizedCalls,
}

/// What is left of `writing`, or of one not started yet, with a checker
/// apart or not.
pub fn calls_left(writing: Option<&CodeWriting>, changes: bool, apart: bool) -> WritingLeft {
    let changes = changes || writing.is_some_and(|writing| writing.change().is_some());
    let (next, spent) = writing.map_or((WritingStep::Write, 0), |writing| {
        (writing.next(), writing.corrections())
    });
    let of = |usual: bool| {
        let mut calls = Calls::default();
        match next {
            WritingStep::Write => {
                calls.add(
                    match changes {
                        true => SizedCall::WriteFromFrames,
                        false => SizedCall::Write,
                    },
                    1.0,
                );
                calls.checks(spent, apart, usual);
            }
            WritingStep::Check => calls.checks(spent, apart, usual),
            WritingStep::Correct => {
                calls.add(SizedCall::Correct, 1.0);
                calls.checks(spent + 1, apart, usual);
            }
            WritingStep::Clip | WritingStep::Over => {}
        }
        calls.0
    };
    WritingLeft {
        usual: of(true),
        highest: of(false),
    }
}

#[derive(Default)]
struct Calls(SizedCalls);

impl Calls {
    fn add(&mut self, call: SizedCall, count: f64) {
        match self.0.iter_mut().find(|(kind, _)| *kind == call) {
            Some((_, so_far)) => *so_far += count,
            None => self.0.push((call, count)),
        }
    }

    /// The frame checks of a code with `spent` corrections behind it, and
    /// the corrections between them: each as likely as `usual` says, or
    /// all of them.
    fn checks(&mut self, spent: u8, apart: bool, usual: bool) {
        let mut reached = 1.0;
        for correction in spent..=MAX_CORRECTIONS {
            let corrected = match correction {
                _ if correction >= MAX_CORRECTIONS => 0.0,
                _ if !usual => 1.0,
                0 => FIRST_CORRECTION,
                _ => SECOND_CORRECTION,
            };
            let corrects = reached * corrected;
            match apart {
                true => {
                    self.add(SizedCall::Judge, reached);
                    if corrects > 0.0 {
                        self.add(SizedCall::Correct, corrects);
                    }
                }
                false => {
                    if corrects > 0.0 {
                        self.add(SizedCall::JudgeAndCorrect, corrects);
                    }
                    if reached > corrects {
                        self.add(SizedCall::Judge, reached - corrects);
                    }
                }
            }
            reached = corrects;
            if reached == 0.0 {
                break;
            }
        }
    }
}
