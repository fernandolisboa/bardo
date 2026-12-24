//! What a writing costs (docs/spec/custom-scenes.md § *What it costs*):
//! the calls still to come, the usual and at most, each sized by its kind
//! and priced with the model it goes to. The sizes are first guesses, to
//! be replaced by what the real-key check measures.

use bardo_domain::{
    CodeWriting, CostPurpose, Metered, Provider, SizedCall, SizedCalls, calls_left,
};

use crate::costs::PlannedCall;

/// Tokens the instructions, the words and a page weigh, and six frames.
const TEXT_IN: u64 = 2_000;
const FRAMES_IN: u64 = 11_000;
/// Tokens a page takes to write, thought included, and a verdict.
const PAGE_OUT: u64 = 5_000;
const VERDICT_OUT: u64 = 1_500;

/// The output a call is sized at, by whether it brings a page.
pub(super) fn output_tokens(brings_a_page: bool) -> u64 {
    match brings_a_page {
        true => PAGE_OUT,
        false => VERDICT_OUT,
    }
}

/// Input tokens of the six frames of a request.
pub(super) const FRAME_TOKENS: u64 = FRAMES_IN;

fn size(call: SizedCall) -> (u64, u64) {
    let input = match call {
        SizedCall::Write => TEXT_IN,
        // As Bardo counts it, a correction carries the frames too: one
        // whose page was refused has none and costs less.
        SizedCall::WriteFromFrames
        | SizedCall::Judge
        | SizedCall::JudgeAndCorrect
        | SizedCall::Correct => TEXT_IN + FRAMES_IN,
    };
    (input, output_tokens(call != SizedCall::Judge))
}

/// One planned call for each side of `calls`: the writer's, then the
/// checker's. A share of a call is a share of its tokens.
fn planned(calls: &SizedCalls) -> Vec<PlannedCall> {
    [false, true]
        .into_iter()
        .filter_map(|checks| {
            let of_side = || {
                calls
                    .iter()
                    .filter(move |(call, _)| call.is_a_check() == checks)
            };
            let (mut input, mut output) = (0.0, 0.0);
            for (call, count) in of_side() {
                let (each_in, each_out) = size(*call);
                input += each_in as f64 * count;
                output += each_out as f64 * count;
            }
            if input == 0.0 {
                return None;
            }
            let call = PlannedCall::new(Provider::Claude, CostPurpose::CustomScenes, 1)
                .with_ceiling(Metered {
                    input_tokens: input.round() as u64,
                    output_tokens: output.round() as u64,
                    ..Metered::default()
                });
            let call = match of_side().any(|(call, _)| *call != SizedCall::Write) {
                true => call.pictured(),
                false => call,
            };
            Some(match checks {
                true => call.by_the_checker(),
                false => call,
            })
        })
        .collect()
}

/// The calls of one writing still to come.
#[derive(Debug, Clone)]
pub(crate) struct WritingCalls {
    /// What such a writing usually takes.
    pub usual: Vec<PlannedCall>,
    /// All it can take: what a cap and the budgets are read against.
    pub most: Vec<PlannedCall>,
}

/// What `writing` still takes, or one not started; `changes` for one that
/// starts from a page.
pub(crate) fn writing_calls(
    writing: Option<&CodeWriting>,
    changes: bool,
    apart: bool,
) -> WritingCalls {
    let left = calls_left(writing, changes, apart);
    WritingCalls {
        usual: planned(&left.usual),
        most: (planned(&left.highest).into_iter())
            .map(|call| call.at_most(true))
            .collect(),
    }
}
