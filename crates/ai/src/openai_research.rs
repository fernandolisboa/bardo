//! Research on the web with OpenAI's web search tool (#567, ADR-0037,
//! ADR-0061, `docs/spec/openai-and-google.md`).
//!
//! OpenAI runs the tool: the request names `web_search` and the model
//! searches, opens pages and looks inside them within one response. Bardo
//! opens no page itself. What it read comes back as `web_search_call`
//! items (`search` with the sources it consulted, `open_page`,
//! `find_in_page`) and as `url_citation` annotations on the notes.
//!
//! The limits of a research are OpenAI's own caps, sent with the request
//! (read on 2026-12-13):
//!
//! - `max_tool_calls` caps every built-in tool call of the response
//!   together, searches and opened pages alike. OpenAI has no separate cap
//!   for each, so a research may make all its calls as searches or all as
//!   pages: the cap is the research's searches and fetches added up, and
//!   the ceiling counts every one as a billed call.
//! - There is no cap on what one page adds. Web search is limited to a
//!   context of 128,000 tokens whatever the model's window. Read as the
//!   whole of what a step holds, each step reads at most that; read as
//!   what the tool holds from the web, each step reads at most that beside
//!   what was sent and written. The ceiling counts the second, which is
//!   the larger, so it holds under either reading. The tool's
//!   `search_context_size` is left at its default: it sets no number, and
//!   the ceiling does not depend on it.
//! - The request asks for no prompt cache (explicit caching, no
//!   breakpoint), so no cache write is billed; tokens OpenAI still reads
//!   from its cache between steps are recorded as cache reads, and the
//!   ceiling counts every token at the full input price.
//!
//! As with every OpenAI request, the answer is read as it streams, the
//! response is not kept by OpenAI (`store: false`), the request asks for
//! no prompt cache, and a request that left is never sent again by itself
//! (ADR-0030). There is no pause to take up: a response that reaches its
//! cap is made to answer.
//!
//! What comes back is data: the notes are text for another request and
//! for the user to review, the pages are addresses and titles. Nothing a
//! page says is followed here.

use bardo_domain::{
    ApiKey, Metered, PageRead, ProviderFailure, ProviderFailureKind, ResearchLimits, ResearchNotes,
    ResearchRequest, Stop, WebResearcher,
};
use base64::Engine as _;
use serde_json::{Value, json};

use crate::claude_research::one_line;
use crate::http::{HttpRequest, Transport, UreqTransport};
use crate::idle::Watched;
use crate::openai::{
    Answered, CAREFUL_EFFORT, CAREFUL_MAX_TOKENS, MAIN_MODELS, MODEL, OpenAiTextGenerator,
    RESPONSES_URL, read_answer, refused, send_paid, unexpected,
};
use crate::openai_stream::StreamedAnswer;
use crate::retry::{Backoff, Sleeper, thread_sleeper};

/// The tool a research names: the current web search, not the legacy
/// preview, which takes none of the newer settings.
pub const SEARCH_TOOL: &str = "web_search";
/// What the request asks OpenAI to add to each search: the full list of
/// addresses it consulted, of which the notes cite some.
pub const SOURCES: &str = "web_search_call.action.sources";
/// OpenAI's advice for research over several steps is a high effort.
pub const EFFORT: &str = CAREFUL_EFFORT;
/// Room for the reasoning between steps and for the notes. Reasoning is
/// billed as output, so this is the most a research writes.
pub const MAX_TOKENS: u32 = CAREFUL_MAX_TOKENS;
/// The most the web search tool holds of what it found, whatever the
/// model's window (OpenAI's web search guide, read on 2026-12-13).
pub const SEARCH_CONTEXT_TOKENS: u64 = 128_000;

/// OpenAI's one cap over a research's tool calls: its searches and its
/// pages together.
pub fn tool_calls(limits: &ResearchLimits) -> u32 {
    limits.searches.saturating_add(limits.fetches)
}

/// The Responses API request of a research, to `model`.
fn research_request(key: &ApiKey, request: &ResearchRequest, model: &str) -> HttpRequest {
    // Pictures first, each after its label when it has one, then the task.
    let mut content: Vec<Value> = Vec::new();
    for image in &request.images {
        if let Some(label) = image.label.as_ref().filter(|label| !label.is_empty()) {
            content.push(json!({ "type": "input_text", "text": label }));
        }
        content.push(json!({
            "type": "input_image",
            "image_url": format!(
                "data:{};base64,{}",
                image.format.mime(),
                base64::engine::general_purpose::STANDARD.encode(&image.bytes)
            ),
        }));
    }
    content.push(json!({ "type": "input_text", "text": request.prompt }));
    let mut body = json!({
        "model": model,
        "instructions": request.instructions,
        "input": [{ "role": "user", "content": content }],
        "stream": true,
        "store": false,
        "max_output_tokens": MAX_TOKENS,
        "reasoning": { "effort": EFFORT },
        "text": { "format": { "type": "text" } },
        "prompt_cache_options": { "mode": "explicit" },
    });
    // A research allowed no call gets no tool: a cap of none would be
    // the only thing between the model and the web.
    let calls = tool_calls(&request.limits);
    if calls > 0 {
        body["tools"] = json!([{ "type": SEARCH_TOOL }]);
        body["tool_choice"] = json!("auto");
        body["max_tool_calls"] = json!(calls);
        body["include"] = json!([SOURCES]);
    }
    HttpRequest::post_json(RESPONSES_URL, body.to_string())
        .header("authorization", format!("Bearer {}", key.expose()))
}

fn is_tool_call(item: &Value) -> bool {
    item["type"] == "web_search_call"
}

/// The tool calls OpenAI made: each is billed as one, whatever it did and
/// however it ended.
fn calls_made(output: &[Value]) -> u64 {
    output.iter().filter(|item| is_tool_call(item)).count() as u64
}

/// The text parts of the messages among `items`, in order.
fn message_parts(items: &[Value]) -> impl Iterator<Item = &Value> {
    items
        .iter()
        .filter(|item| item["type"] == "message")
        .filter_map(|item| item["content"].as_array())
        .flatten()
        .filter(|part| part["type"] == "output_text")
}

/// The notes: what the messages say after the last tool call. What the
/// model says between its steps is not part of them.
fn notes_text(output: &[Value]) -> String {
    let after_tools = output
        .iter()
        .rposition(is_tool_call)
        .map_or(0, |last| last + 1);
    message_parts(&output[after_tools..])
        .filter_map(|part| part["text"].as_str())
        .collect::<String>()
        .trim()
        .to_owned()
}

/// A page's address as the research read it: OpenAI adds
/// `utm_source=openai` to the addresses it cites, which is not part of the
/// page.
fn page_address(url: &str) -> String {
    let (url, fragment) = match url.split_once('#') {
        Some((url, fragment)) => (url, Some(fragment)),
        None => (url, None),
    };
    let mut address = match url.split_once('?') {
        Some((path, query)) => {
            let kept: Vec<&str> = query
                .split('&')
                .filter(|pair| *pair != "utm_source=openai")
                .collect();
            if kept.is_empty() {
                path.to_owned()
            } else {
                format!("{path}?{}", kept.join("&"))
            }
        }
        None => url.to_owned(),
    };
    if let Some(fragment) = fragment {
        address.push('#');
        address.push_str(fragment);
    }
    address
}

/// The pages a research read: every page it opened or looked inside, and
/// every search source its notes cite or name by its address, each once,
/// in the order they were read; then any page the notes cite that no
/// call names.
fn pages_read(output: &[Value], notes: &str) -> Vec<PageRead> {
    // Citations are taken from every message, those between the steps
    // too: a page the model cited while it worked was read all the same.
    let citations: Vec<(String, &str)> = message_parts(output)
        .filter_map(|part| part["annotations"].as_array())
        .flatten()
        .filter(|annotation| annotation["type"] == "url_citation")
        .filter_map(|annotation| {
            Some((
                page_address(annotation["url"].as_str()?),
                annotation["title"].as_str().unwrap_or_default(),
            ))
        })
        .collect();
    let title_of = |url: &str| {
        citations
            .iter()
            .find(|(cited, _)| cited == url)
            .map_or("", |(_, title)| title)
    };
    let mut pages: Vec<PageRead> = Vec::new();
    let mut add = |url: &str, title: &str| {
        if url.is_empty() {
            return;
        }
        match pages.iter_mut().find(|known| known.url == url) {
            Some(known) => {
                if known.title.is_empty() {
                    known.title = one_line(title);
                }
            }
            None => pages.push(PageRead {
                url: url.to_owned(),
                title: one_line(title),
                // OpenAI does not say when it read a page.
                read_at: None,
            }),
        }
    };
    for item in output.iter().filter(|item| is_tool_call(item)) {
        let action = &item["action"];
        match action["type"].as_str() {
            Some("search") => {
                // A source that is a feed of OpenAI's own (sports,
                // weather, finance) has no address to show.
                let sources = action["sources"].as_array().into_iter().flatten();
                for source in sources.filter(|source| source["type"] == "url") {
                    let named = source["url"].as_str().unwrap_or_default();
                    let url = page_address(named);
                    let cited = citations.iter().any(|(cited, _)| *cited == url);
                    if cited || (!named.is_empty() && notes.contains(named)) {
                        add(&url, title_of(&url));
                    }
                }
            }
            Some("open_page" | "find_in_page") => {
                let url = page_address(action["url"].as_str().unwrap_or_default());
                add(&url, title_of(&url));
            }
            _ => {}
        }
    }
    for (url, title) in &citations {
        add(url, title);
    }
    pages
}

/// What a research's answer means: its notes and pages when it is whole
/// and complete. Every other end says what it used when OpenAI counted
/// it, the calls it made among it.
fn read_research(
    mut answer: StreamedAnswer,
    asked: &str,
) -> Result<ResearchNotes, ProviderFailure> {
    let output = std::mem::take(&mut answer.output);
    let calls = calls_made(&output);
    let model = answer
        .model
        .clone()
        .filter(|model| !model.is_empty())
        .unwrap_or_else(|| asked.to_owned());
    // OpenAI bills every call it made, even when its end counted no
    // tokens. A lost answer is recorded at the usual size instead.
    let with_calls = |mut failure: ProviderFailure| {
        match failure.billed.as_mut() {
            Some(billed) => billed.usage.searches = calls,
            None if calls > 0 && failure.kind != ProviderFailureKind::AnswerLost => {
                failure = failure.billed(
                    model.clone(),
                    Metered {
                        searches: calls,
                        ..Metered::default()
                    },
                );
            }
            None => {}
        }
        failure
    };
    let written = read_answer(answer, asked).map_err(with_calls)?;
    let usage = Metered {
        searches: calls,
        ..Metered::from(written.usage)
    };
    // An answer whose end carried no items is read by its text alone,
    // which may hold what the model said between its steps too.
    let text = if output.is_empty() {
        written.text.trim().to_owned()
    } else {
        notes_text(&output)
    };
    if text.is_empty() {
        return Err(unexpected("the research wrote no notes").billed(written.model, usage));
    }
    let pages = pages_read(&output, &text);
    Ok(ResearchNotes {
        text,
        pages,
        model: written.model,
        usage,
    })
}

/// The most a research within `limits` is billed, `sent` tokens of
/// instructions, prompt and pictures in.
///
/// The model reads what it was sent once to begin and, after every call,
/// reads everything again: what was sent, what the search tool holds (at
/// most its context) and what it wrote so far (at most its room). Every
/// token is counted at the input price, as if none came from OpenAI's
/// cache, and every call is counted as made.
fn ceiling(limits: &ResearchLimits, sent: u64) -> Metered {
    let calls = u64::from(tool_calls(limits));
    let held = sent
        .saturating_add(SEARCH_CONTEXT_TOKENS)
        .saturating_add(u64::from(MAX_TOKENS));
    Metered {
        input_tokens: sent.saturating_add(calls.saturating_mul(held)),
        output_tokens: u64::from(MAX_TOKENS),
        searches: calls,
        ..Metered::default()
    }
}

/// Researches with OpenAI over HTTPS.
pub struct OpenAiWebResearcher<T = Watched<UreqTransport>> {
    transport: T,
    model: &'static str,
    backoff: Backoff,
    sleep: Sleeper,
}

impl OpenAiWebResearcher {
    pub fn new() -> Self {
        use OpenAiTextGenerator as Text;
        Self::with_transport(Watched::new(
            UreqTransport::for_streams(Text::CONNECT, Text::FIRST_ANSWER, Text::WHOLE_ANSWER),
            Text::SILENCE,
        ))
    }
}

impl Default for OpenAiWebResearcher {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Transport> OpenAiWebResearcher<T> {
    pub fn with_transport(transport: T) -> Self {
        Self {
            transport,
            model: MODEL,
            backoff: Backoff::default(),
            sleep: thread_sleeper(),
        }
    }

    /// Researches with `model`, one of [`MAIN_MODELS`]: the user's main
    /// model, whose prices the estimate uses.
    pub fn with_model(mut self, model: &'static str) -> Self {
        debug_assert!(MAIN_MODELS.contains(&model), "{model} is not offered");
        self.model = model;
        self
    }

    /// The model a research is sent to.
    pub fn model(&self) -> &'static str {
        self.model
    }

    /// Replaces how the adapter waits between retries.
    pub fn with_sleeper(mut self, sleep: Sleeper) -> Self {
        self.sleep = sleep;
        self
    }

    pub fn transport(&self) -> &T {
        &self.transport
    }
}

impl<T: Transport> WebResearcher for OpenAiWebResearcher<T> {
    fn ceiling(&self, limits: &ResearchLimits, sent: u64) -> Metered {
        ceiling(limits, sent)
    }

    fn research_until(
        &self,
        key: &ApiKey,
        request: &ResearchRequest,
        stop: &Stop,
    ) -> Result<ResearchNotes, ProviderFailure> {
        let http = research_request(key, request, self.model);
        match send_paid(&self.transport, &self.backoff, &self.sleep, &http, stop)? {
            Answered::Answer(answer) => read_research(*answer, self.model),
            Answered::Refused(response) => Err(refused(&response)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn search(sources: &[&str]) -> Value {
        let sources: Vec<Value> = sources
            .iter()
            .map(|url| json!({ "type": "url", "url": url }))
            .collect();
        json!({ "type": "web_search_call", "id": "ws_1", "status": "completed",
                "action": { "type": "search", "query": "desk lamp reviews", "sources": sources } })
    }

    fn open(url: &str) -> Value {
        json!({ "type": "web_search_call", "id": "ws_2", "status": "completed",
                "action": { "type": "open_page", "url": url } })
    }

    fn message(text: &str, citations: &[(&str, &str)]) -> Value {
        let annotations: Vec<Value> = citations
            .iter()
            .map(|(url, title)| {
                json!({ "type": "url_citation", "start_index": 0, "end_index": 1,
                        "url": url, "title": title })
            })
            .collect();
        json!({ "type": "message", "role": "assistant", "status": "completed",
                "content": [{ "type": "output_text", "text": text, "annotations": annotations }] })
    }

    #[test]
    fn the_cap_is_the_searches_and_pages_added_up() {
        assert_eq!(tool_calls(&ResearchLimits::PRODUCT), 13);
        assert_eq!(
            tool_calls(&ResearchLimits {
                searches: u32::MAX,
                fetches: 1,
                page_tokens: 1
            }),
            u32::MAX
        );
    }

    #[test]
    fn the_ceiling_counts_every_call_and_everything_read_again_after_it() {
        let most = ceiling(&ResearchLimits::PRODUCT, 3_000);
        assert_eq!(most.searches, 13);
        assert_eq!(most.output_tokens, 32_000);
        // Sent once, then after each of 13 calls: sent, the search tool's
        // whole context and all the room to write.
        assert_eq!(most.input_tokens, 3_000 + 13 * (3_000 + 128_000 + 32_000));
        assert_eq!(most.cache_read_tokens, 0);
        assert_eq!(most.cache_write_tokens, 0);
        // With no call allowed only what was sent is read.
        let none = ceiling(
            &ResearchLimits {
                searches: 0,
                fetches: 0,
                page_tokens: 20_000,
            },
            3_000,
        );
        assert_eq!((none.input_tokens, none.searches), (3_000, 0));
    }

    #[test]
    fn the_notes_are_what_was_written_after_the_last_call() {
        let output = [
            message("Let me look for reviews.", &[]),
            search(&["https://reviews.example/lamps"]),
            json!({ "type": "reasoning", "id": "rs_1", "summary": [] }),
            message("## Notes\n\nThe lamp lights a 160 cm desk.\n", &[]),
        ];
        assert_eq!(
            notes_text(&output),
            "## Notes\n\nThe lamp lights a 160 cm desk."
        );
        assert_eq!(notes_text(&[message("No search.", &[])]), "No search.");
        assert_eq!(
            notes_text(&[message("Searching.", &[]), open("https://a.example/")]),
            ""
        );
    }

    #[test]
    fn pages_are_the_opened_ones_and_the_sources_the_notes_use() {
        let notes = "It sells for US$ 89 (https://shop.example/lamp).";
        let output = [
            search(&[
                "https://reviews.example/lamps",
                "https://shop.example/lamp",
                "https://forum.example/t/9",
            ]),
            open("https://lumenarc.example/"),
            json!({ "type": "web_search_call", "id": "ws_3", "status": "completed",
                    "action": { "type": "find_in_page", "pattern": "warranty",
                                "url": "https://lumenarc.example/" } }),
            message(
                notes,
                &[
                    ("https://reviews.example/lamps", "Lamps  compared\n2026"),
                    ("https://lumenarc.example/", "Lumen Arc"),
                    ("https://press.example/arc", "Arc launch"),
                ],
            ),
        ];
        let pages = pages_read(&output, notes);
        let urls: Vec<&str> = pages.iter().map(|page| page.url.as_str()).collect();
        assert_eq!(
            urls,
            [
                "https://reviews.example/lamps",
                "https://shop.example/lamp",
                "https://lumenarc.example/",
                "https://press.example/arc",
            ],
            "the forum page was consulted and not used"
        );
        assert_eq!(pages[0].title, "Lamps compared 2026");
        assert_eq!(pages[1].title, "");
        assert_eq!(pages[2].title, "Lumen Arc");
        assert!(pages.iter().all(|page| page.read_at.is_none()));
        assert_eq!(calls_made(&output), 3);
    }

    #[test]
    fn openai_s_mark_on_a_cited_address_is_not_part_of_the_page() {
        assert_eq!(
            page_address("https://a.example/p?utm_source=openai"),
            "https://a.example/p"
        );
        assert_eq!(
            page_address("https://a.example/p?id=3&utm_source=openai#top"),
            "https://a.example/p?id=3#top"
        );
        assert_eq!(
            page_address("https://a.example/p?utm_source=news"),
            "https://a.example/p?utm_source=news"
        );
        let output = [
            search(&["https://a.example/p"]),
            message(
                "Notes.",
                &[("https://a.example/p?utm_source=openai", "A page")],
            ),
        ];
        let pages = pages_read(&output, "Notes.");
        assert_eq!(pages.len(), 1);
        assert_eq!(
            (pages[0].url.as_str(), pages[0].title.as_str()),
            ("https://a.example/p", "A page")
        );
    }

    #[test]
    fn a_feed_of_openai_s_own_and_a_failed_call_read_no_page() {
        let output = [
            json!({ "type": "web_search_call", "id": "ws_1", "status": "completed",
                    "action": { "type": "search", "query": "weather",
                                "sources": [{ "type": "api", "name": "oai-weather" }] } }),
            json!({ "type": "web_search_call", "id": "ws_2", "status": "failed",
                    "action": { "type": "open_page", "url": null } }),
            message("Nothing could be read.", &[]),
        ];
        assert!(pages_read(&output, "Nothing could be read.").is_empty());
        // Both were calls, and both are billed.
        assert_eq!(calls_made(&output), 2);
    }
}
