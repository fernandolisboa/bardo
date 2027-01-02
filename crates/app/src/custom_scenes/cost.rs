//! What a writing costs (docs/spec/custom-scenes.md § *What it costs*):
//! the calls still to come, the usual and at most, each sized by its kind
//! and priced with the model it goes to. The sizes are first guesses, to
//! be replaced by what the real-key check measures.

use bardo_domain::{CodeWriting, Metered, Provider, SizedCall, SizedCalls, calls_left};

use super::kind::CodeKind;
use crate::costs::PlannedCall;

/// What the calls of a kind of scene code weigh, in tokens.
#[derive(Debug, Clone, Copy)]
pub(super) struct Sizes {
    /// The instructions, the words and the code.
    text: u64,
    /// What a code of the greatest length adds to a request that carries it.
    carried: u64,
    /// The frames of one check.
    frames: u64,
    /// What a code takes to write, thought included.
    code: u64,
    verdict: u64,
}

/// A page, and its six frames.
pub(super) const PAGE_SIZES: Sizes = Sizes {
    text: 2_000,
    carried: 0,
    frames: 11_000,
    code: 5_000,
    verdict: 1_500,
};

/// A script, and its three frames.
pub(super) const SCRIPT_SIZES: Sizes = Sizes {
    text: 2_500,
    carried: 3_000,
    frames: 5_000,
    code: 6_000,
    verdict: 1_500,
};

impl CodeKind {
    fn sizes(self) -> &'static Sizes {
        match self {
            Self::Page => &PAGE_SIZES,
            Self::Script => &SCRIPT_SIZES,
        }
    }

    /// Input tokens of the frames of a request.
    pub(super) fn frame_tokens(self) -> u64 {
        self.sizes().frames
    }
}

/// The output a call is sized at, by whether it brings scene code.
pub(super) fn output_tokens(sizes: &Sizes, brings_code: bool) -> u64 {
    match brings_code {
        true => sizes.code,
        false => sizes.verdict,
    }
}

fn size(kind: CodeKind, call: SizedCall) -> (u64, u64) {
    let sizes = kind.sizes();
    let input = match call {
        SizedCall::Write => sizes.text,
        // As Bardo counts it, a correction carries the frames too: one
        // whose code was refused has none and costs less.
        SizedCall::WriteFromFrames
        | SizedCall::Judge
        | SizedCall::JudgeAndCorrect
        | SizedCall::Correct => sizes.text + sizes.carried + sizes.frames,
    };
    (input, output_tokens(sizes, call != SizedCall::Judge))
}

/// One planned call for each side of `calls`: the writer's, then the
/// checker's. A share of a call is a share of its tokens.
fn planned(kind: CodeKind, calls: &SizedCalls) -> Vec<PlannedCall> {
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
                let (each_in, each_out) = size(kind, *call);
                input += each_in as f64 * count;
                output += each_out as f64 * count;
            }
            if input == 0.0 {
                return None;
            }
            let call =
                PlannedCall::new(Provider::Claude, kind.purpose(), 1).with_ceiling(Metered {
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
    kind: CodeKind,
    writing: Option<&CodeWriting>,
    changes: bool,
    apart: bool,
) -> WritingCalls {
    let left = calls_left(writing, changes, apart);
    WritingCalls {
        usual: planned(kind, &left.usual),
        most: (planned(kind, &left.highest).into_iter())
            .map(|call| call.at_most(true))
            .collect(),
    }
}
