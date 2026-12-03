//! The computed estimate (docs/spec/ask-bardo.md, "The help model, costs
//! and budgets"): what a question can cost, counted from the request Bardo
//! would send, never guessed from earlier questions.
//!
//! The first call is the request as built. The second is the largest one
//! the limits allow after it: the same request with the largest sections
//! a second look could add, and every place those could bring. Each call's
//! output is counted at the most a help call may write
//! ([`MAX_ANSWER_TOKENS`], which the request sends as its limit), so the
//! bound holds whatever the model writes.

use bardo_domain::{Metered, Money, Provider, RateTable, TextRequest, UiLanguage};

use crate::guide::GuideExcerpt;
use crate::help::request::{
    HelpCall, HelpSent, MAX_LOOK_SECTIONS, MAX_LOOK_WORDS, places_of_unit, sent_place,
};
use crate::{Catalog, Guide};

/// The most tokens one help call may write, thought included.
pub const MAX_ANSWER_TOKENS: u64 = 3_000;
/// Tokens of what the request carries besides its text: the schema's
/// framing, the message structure.
const OVERHEAD_TOKENS: u64 = 600;
/// The input size at which the quick model's rate rises: its prices hold
/// for prompts up to 100,000 tokens.
pub const QUICK_MODEL_RATE_RISES_AT: u64 = 100_000;

/// Tokens of `chars` characters of text in `language`: set low in
/// characters per token, so the count is high. The real-key checks refine
/// them.
pub fn tokens_of(language: UiLanguage, chars: usize) -> u64 {
    let chars = chars as u64;
    match language {
        // 3.5 characters a token.
        UiLanguage::EnUs => (chars * 2).div_ceil(7),
        // 3 characters a token: accents and longer words.
        UiLanguage::PtBr => chars.div_ceil(3),
    }
}

/// Tokens of the whole of `request`.
pub fn request_tokens(language: UiLanguage, request: &TextRequest) -> u64 {
    let schema = match &request.format {
        bardo_domain::TextFormat::Json { schema } => schema.chars().count(),
        _ => 0,
    };
    tokens_of(
        language,
        request.instructions.chars().count() + request.prompt.chars().count() + schema,
    ) + OVERHEAD_TOKENS
}

/// What a question can use: its first call, and the largest second call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HelpEstimate {
    pub first: Metered,
    pub second: Metered,
}

fn call(input_tokens: u64) -> Metered {
    Metered {
        input_tokens,
        output_tokens: MAX_ANSWER_TOKENS,
        ..Metered::default()
    }
}

impl HelpEstimate {
    /// The estimate of the question `sent`.
    pub fn of(guide: &Guide, texts: &Catalog, sent: &HelpSent) -> Self {
        let language = sent.language;
        let first = request_tokens(language, &sent.request(guide, HelpCall::First));
        // The second call: the request as sent after the look, so its own
        // words count, with the largest look and the places it brings.
        let second_request = sent.request(guide, HelpCall::Second);
        let second = request_tokens(language, &second_request)
            + tokens_of(language, largest_look_chars(guide, texts, sent));
        Self {
            first: call(first),
            second: call(second),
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

/// The most characters an excerpt of `unit` takes in the prompt.
pub(crate) fn excerpt_chars(unit: &GuideExcerpt) -> usize {
    // The tags, the source, the heading line, and `<` escaped.
    let escaped = |text: &str| text.chars().count() + 3 * text.matches('<').count();
    60 + unit.source().chars().count()
        + escaped(&unit.page_title)
        + unit.section_title.as_deref().map_or(0, escaped)
        + escaped(&unit.markdown)
}

/// The most characters a second look can add to `sent`. Each section not
/// sent yet costs its excerpt and the lines of the places it would bring
/// that were not sent (the places a look brings are among those its
/// sections bring one by one). No look costs more than the largest such
/// costs, as many as a look may name; nor more than the costliest words,
/// as many as a look may hold, taken by their cost per word (the
/// fractional knapsack, which no set of whole sections can pass). The
/// smaller of the two bounds it.
fn largest_look_chars(guide: &Guide, texts: &Catalog, sent: &HelpSent) -> usize {
    let costs: Vec<(usize, usize)> = guide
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
            let places: usize = places
                .into_iter()
                .filter(|place| sent.sent_place(&place.code()).is_none())
                .map(|place| sent.place_line(&sent_place(texts, place)).chars().count())
                .sum();
            (excerpt_chars(&unit) + places, unit.words)
        })
        .collect();

    let mut by_size: Vec<usize> = costs.iter().map(|(chars, _)| *chars).collect();
    by_size.sort_unstable_by(|a, b| b.cmp(a));
    let largest: usize = by_size.into_iter().take(MAX_LOOK_SECTIONS).sum();

    // A section of no words costs its chars whole, first.
    let mut by_density = costs;
    by_density.sort_by(|(a_chars, a_words), (b_chars, b_words)| {
        // b's chars per word against a's, without division.
        (b_chars * (*a_words).max(1)).cmp(&(a_chars * (*b_words).max(1)))
    });
    let mut room = MAX_LOOK_WORDS;
    let mut densest = 0;
    for (chars, words) in by_density {
        if words == 0 {
            densest += chars;
        } else if words <= room {
            densest += chars;
            room -= words;
        } else {
            densest += (chars * room).div_ceil(words);
            break;
        }
    }
    // The heading before the looked sections.
    80 + largest.min(densest)
}
