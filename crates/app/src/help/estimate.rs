//! The computed estimate (docs/spec/ask-bardo.md, "The help model, costs
//! and budgets"): what a question can cost, counted from the request Bardo
//! would send, never guessed from earlier questions.
//!
//! The first call is the request as built. The second is the largest one
//! the limits allow after it: the same request with the largest sections
//! a second look could add, and the places those could bring. Each call's
//! output is counted at the request's own limit (what the adapter sends as
//! `max_tokens`), so the bound holds whatever the model writes.

use bardo_domain::{Metered, Money, Provider, RateTable, TextRequest, UiLanguage};

use crate::guide::GuideExcerpt;
use crate::help::request::{
    HelpCall, HelpSent, MAX_LOOK_SECTIONS, MAX_LOOK_WORDS, excerpt_block, places_of_unit,
    sent_place,
};
use crate::{Catalog, Guide};

/// Tokens of what the request carries besides its text: the schema's
/// framing, the message structure.
const OVERHEAD_TOKENS: u64 = 600;
/// The input size at which the quick model's rate rises: its prices hold
/// for prompts up to 100,000 tokens.
pub const QUICK_MODEL_RATE_RISES_AT: u64 = 100_000;

/// Tokens of `text` in `language`, counted high: each character outside
/// ASCII (an accent, an emoji, a letter of another script) as a token of
/// its own, and the rest at 3.5 characters a token in en-US and 3 in
/// pt-BR. The real-key checks refine the factors.
pub fn tokens_of(language: UiLanguage, text: &str) -> u64 {
    let (ascii, other) = text.chars().fold((0u64, 0u64), |(ascii, other), c| {
        if c.is_ascii() {
            (ascii + 1, other)
        } else {
            (ascii, other + 1)
        }
    });
    other
        + match language {
            UiLanguage::EnUs => (ascii * 2).div_ceil(7),
            UiLanguage::PtBr => ascii.div_ceil(3),
        }
}

/// Tokens of what `request` sends: its instructions, prompt and schema.
pub fn request_tokens(language: UiLanguage, request: &TextRequest) -> u64 {
    let schema = match &request.format {
        bardo_domain::TextFormat::Json { schema } => schema.as_str(),
        _ => "",
    };
    tokens_of(language, &request.instructions)
        + tokens_of(language, &request.prompt)
        + tokens_of(language, schema)
        + OVERHEAD_TOKENS
}

/// The most tokens `request` lets the model write, thought included: the
/// limit the adapter sends.
pub fn output_limit(request: &TextRequest) -> u64 {
    u64::from(bardo_ai::claude::max_tokens(
        request.effort,
        request.answer_tokens,
    ))
}

/// What a question can use: its first call, and the largest second call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HelpEstimate {
    pub first: Metered,
    pub second: Metered,
}

fn call(language: UiLanguage, request: &TextRequest, more_input: u64) -> Metered {
    Metered {
        input_tokens: request_tokens(language, request) + more_input,
        output_tokens: output_limit(request),
        ..Metered::default()
    }
}

impl HelpEstimate {
    /// The estimate of the question `sent`.
    pub fn of(guide: &Guide, texts: &Catalog, sent: &HelpSent) -> Self {
        let language = sent.language;
        let first = sent.request(guide, HelpCall::First);
        // The second call: the request as sent after the look, so its own
        // words count, with the largest look and the places it brings.
        let second = sent.request(guide, HelpCall::Second);
        Self {
            first: call(language, &first, 0),
            second: call(language, &second, largest_look(guide, texts, sent)),
        }
    }

    /// The most the question can cost on `model`'s rates: both calls, each
    /// at its largest. `None` when the model has no rate.
    pub fn bound(&self, rates: &RateTable, model: &str) -> Option<Money> {
        let first = rates.price(Provider::Claude, model, &self.first)?;
        let second = rates.price(Provider::Claude, model, &self.second)?;
        Some(first.saturating_add(second))
    }

    /// The largest request of the two.
    pub fn largest_input(&self) -> u64 {
        self.first.input_tokens.max(self.second.input_tokens)
    }
}

/// The most tokens a second look can add to `sent`. Each section not
/// sent yet costs its excerpt and the lines of the places it would bring
/// that were not sent (the places a look brings are among those its
/// sections bring one by one). No look costs more than the largest such
/// costs, as many as a look may name; nor more than the costliest words,
/// as many as a look may hold, taken by their cost per word (the
/// fractional knapsack, which no set of whole sections can pass), sections
/// of no words first and whole. The smaller of the two bounds it.
fn largest_look(guide: &Guide, texts: &Catalog, sent: &HelpSent) -> u64 {
    let language = sent.language;
    let costs: Vec<(u64, usize)> = guide
        .pages()
        .iter()
        .flat_map(|page| {
            page.sections
                .iter()
                .map(move |section| GuideExcerpt::of(page, Some(section)))
        })
        .filter(|unit| unit.words <= MAX_LOOK_WORDS && !sent.was_sent(&unit.source()))
        .map(|unit| {
            let mut places = places_of_unit(guide, &unit);
            places.sort_by_key(|place| place.code());
            places.dedup();
            let places: u64 = places
                .into_iter()
                .filter(|place| sent.sent_place(&place.code()).is_none())
                .map(|place| tokens_of(language, &sent.place_line(&sent_place(texts, place))))
                .sum();
            (
                tokens_of(language, &excerpt_block(&unit)) + places,
                unit.words,
            )
        })
        .collect();

    let mut by_size: Vec<u64> = costs.iter().map(|(tokens, _)| *tokens).collect();
    by_size.sort_unstable_by(|a, b| b.cmp(a));
    let largest: u64 = by_size.into_iter().take(MAX_LOOK_SECTIONS).sum();

    let (empty, mut worded): (Vec<_>, Vec<_>) =
        costs.into_iter().partition(|(_, words)| *words == 0);
    let mut densest: u64 = empty.iter().map(|(tokens, _)| *tokens).sum();
    // Costliest per word first, without division.
    worded.sort_by(|(a_tokens, a_words), (b_tokens, b_words)| {
        (b_tokens * *a_words as u64).cmp(&(a_tokens * *b_words as u64))
    });
    let mut room = MAX_LOOK_WORDS;
    for (tokens, words) in worded {
        if room == 0 {
            break;
        }
        if words <= room {
            densest += tokens;
            room -= words;
        } else {
            densest += (tokens * room as u64).div_ceil(words as u64);
            room = 0;
        }
    }
    // The heading before the looked sections.
    let heading = tokens_of(language, "\nThe sections your second look asked for:\n");
    heading + largest.min(densest)
}
