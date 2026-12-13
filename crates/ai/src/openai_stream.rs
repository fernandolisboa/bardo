//! Reads a Responses API answer as OpenAI streams it (server-sent events).
//!
//! As with Claude's stream (`claude_stream`), the reader never fails: it
//! reports how far the answer got and how it ended, and the adapter decides
//! what that means. A response is whole once one of its three ends arrives
//! (`response.completed`, `response.incomplete`, `response.failed`), each of
//! which carries the response with its status, why it ended and what it
//! used.

use std::io::Read;

use bardo_domain::TokenUsage;
use serde_json::Value;

use crate::sse::Events;

/// A stream larger than this is not an answer: 128,000 output tokens in
/// the smallest events the API sends stay well below it.
pub const MAX_STREAM_BYTES: u64 = 64 * 1024 * 1024;

/// How a stream ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StreamEnd {
    /// One of the response's ends arrived, whatever its status.
    Complete,
    /// The API ended the stream with an `error` event, with its code (or
    /// its type when it has none) and its message.
    Failed { code: String, message: String },
    /// The stream stopped before the answer did: the connection dropped,
    /// went silent, or sent something unreadable.
    Broken(String),
}

/// What a streamed answer said, as far as it got.
#[derive(Debug, Clone, PartialEq)]
pub struct StreamedAnswer {
    /// The model that answers, as the response names it.
    pub model: Option<String>,
    /// Whether anything of an answer arrived: the response was created, or
    /// a part of one came although its start could not be read.
    pub began: bool,
    /// The answer's text so far, in order.
    pub text: String,
    /// What the model said instead of an answer, when it declined.
    pub refusal: String,
    /// The response's status at its end: `completed`, `incomplete` or
    /// `failed`; `None` before an end arrived.
    pub status: Option<String>,
    /// Why an incomplete response stopped (`max_output_tokens`,
    /// `content_filter`).
    pub incomplete_reason: Option<String>,
    /// The error of a failed response: its code and message.
    pub error: Option<(String, String)>,
    /// What the response used, as its end counts it. A stream that stops
    /// before its end has no count: the API sends it only there.
    pub usage: TokenUsage,
    /// Whether an end carried a count.
    pub counted: bool,
    /// The output items the end carried, in order: reasoning, messages,
    /// and the calls of the tools OpenAI ran (a web research reads its
    /// searches and pages from them). Empty before an end arrived.
    pub output: Vec<Value>,
    pub end: StreamEnd,
}

impl StreamedAnswer {
    /// An answer of which nothing arrived, ended as `end` says.
    pub fn unstarted(end: StreamEnd) -> Self {
        Self {
            model: None,
            began: false,
            text: String::new(),
            refusal: String::new(),
            status: None,
            incomplete_reason: None,
            error: None,
            usage: TokenUsage::default(),
            counted: false,
            output: Vec::new(),
            end,
        }
    }

    /// Whether generation began, so the request is billed even though the
    /// answer may not have arrived whole.
    pub fn started(&self) -> bool {
        self.began
    }

    /// Reads a response object, as an end event carries it or as a
    /// response that was not streamed comes whole.
    pub fn read_response(&mut self, response: &Value) {
        self.began = true;
        if let Some(model) = response["model"].as_str().filter(|model| !model.is_empty()) {
            self.model = Some(model.to_owned());
        }
        if let Some(status) = response["status"].as_str() {
            self.status = Some(status.to_owned());
        }
        if let Some(reason) = response["incomplete_details"]["reason"].as_str() {
            self.incomplete_reason = Some(reason.to_owned());
        }
        let error = &response["error"];
        if error.is_object() {
            self.error = Some((
                error["code"].as_str().unwrap_or_default().to_owned(),
                error["message"].as_str().unwrap_or_default().to_owned(),
            ));
        }
        if read_usage(&response["usage"], &mut self.usage) {
            self.counted = true;
        }
        // The output the end carries is the answer as written; what the
        // deltas brought is only kept when it carries none.
        let (text, refusal) = output_text(&response["output"]);
        if !text.is_empty() {
            self.text = text;
        }
        if !refusal.is_empty() {
            self.refusal = refusal;
        }
        if let Some(output) = response["output"]
            .as_array()
            .filter(|items| !items.is_empty())
        {
            self.output = output.clone();
        }
    }
}

/// The text and the refusal of a response's output: every message's
/// `output_text` and `refusal` parts, in order. Reasoning items carry
/// neither.
fn output_text(output: &Value) -> (String, String) {
    let mut text = String::new();
    let mut refusal = String::new();
    let parts = output
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| item["type"] == "message")
        .filter_map(|item| item["content"].as_array())
        .flatten();
    for part in parts {
        match part["type"].as_str() {
            Some("output_text") => text.push_str(part["text"].as_str().unwrap_or_default()),
            Some("refusal") => refusal.push_str(part["refusal"].as_str().unwrap_or_default()),
            _ => {}
        }
    }
    (text, refusal)
}

/// Reads what a response used: the tokens sent (those read back from the
/// prompt cache among them) and written (reasoning among them, which is
/// billed as output). False when there is no count.
pub(crate) fn read_usage(usage: &Value, into: &mut TokenUsage) -> bool {
    let (Some(input), Some(output)) = (
        usage["input_tokens"].as_u64(),
        usage["output_tokens"].as_u64(),
    ) else {
        return false;
    };
    let cached = usage["input_tokens_details"]["cached_tokens"]
        .as_u64()
        .unwrap_or(0);
    *into = TokenUsage {
        input_tokens: input,
        cached_input_tokens: cached.min(input),
        output_tokens: output,
    };
    true
}

/// The events that end a response.
const ENDS: [&str; 3] = [
    "response.completed",
    "response.incomplete",
    "response.failed",
];

/// Reads the events of `body` until the response ends, the API reports an
/// error, or the stream breaks.
pub fn read(body: impl Read) -> StreamedAnswer {
    let mut answer = StreamedAnswer::unstarted(StreamEnd::Complete);
    answer.end = read_into(&mut answer, body);
    answer
}

fn read_into(answer: &mut StreamedAnswer, body: impl Read) -> StreamEnd {
    for event in Events::new(body.take(MAX_STREAM_BYTES)) {
        let event = match event {
            Ok(event) => event,
            Err(error) => return StreamEnd::Broken(error.to_string()),
        };
        let named = !event.name.is_empty();
        let data: Value = match serde_json::from_str(&event.data) {
            Ok(data) => data,
            // A path may add events of its own, but this may as well be a
            // part of the answer that did not arrive whole: an error after
            // it does not open the stream.
            Err(_) if !named => {
                answer.began = true;
                continue;
            }
            Err(error) => {
                return StreamEnd::Broken(format!("unreadable {} event: {error}", event.name));
            }
        };
        // Every event says its type in its data too; a stream that lost
        // the names on its way is read by the data.
        let kind = if named {
            event.name.as_str()
        } else {
            data["type"].as_str().unwrap_or_default()
        };
        match kind {
            "response.created" | "response.in_progress" | "response.queued" => {
                answer.began = true;
                if let Some(model) = data["response"]["model"]
                    .as_str()
                    .filter(|model| !model.is_empty())
                {
                    answer.model = Some(model.to_owned());
                }
            }
            "response.output_text.delta" => {
                answer.began = true;
                answer
                    .text
                    .push_str(data["delta"].as_str().unwrap_or_default());
            }
            "response.refusal.delta" => {
                answer.began = true;
                answer
                    .refusal
                    .push_str(data["delta"].as_str().unwrap_or_default());
            }
            end if ENDS.contains(&end) => {
                answer.read_response(&data["response"]);
                return StreamEnd::Complete;
            }
            "error" => {
                // The fields are the event's own; a path may nest them as
                // an error body does.
                let error = if data["error"].is_object() {
                    &data["error"]
                } else {
                    &data
                };
                let code = error["code"]
                    .as_str()
                    .or(error["type"].as_str().filter(|kind| *kind != "error"))
                    .unwrap_or("error");
                return StreamEnd::Failed {
                    code: code.to_owned(),
                    message: error["message"].as_str().unwrap_or_default().to_owned(),
                };
            }
            // Items added and done, reasoning summaries, keep-alives and
            // event types added later carry nothing Bardo reads, but say
            // that the response is under way.
            _ if kind.starts_with("response.") => answer.began = true,
            _ => {}
        }
    }
    StreamEnd::Broken("the stream ended before the answer did".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    const CREATED: &str = "event: response.created\n\
        data: {\"type\":\"response.created\",\"response\":{\"id\":\"resp_1\",\"status\":\"in_progress\",\
        \"model\":\"gpt-6.2-sol-2026-11-20\",\"output\":[],\"usage\":null},\"sequence_number\":0}\n\n";

    fn delta(text: &str) -> String {
        format!(
            "event: response.output_text.delta\n\
             data: {{\"type\":\"response.output_text.delta\",\"item_id\":\"msg_1\",\"output_index\":1,\
             \"content_index\":0,\"delta\":{}}}\n\n",
            serde_json::to_string(text).unwrap()
        )
    }

    fn completed(text: &str) -> String {
        format!(
            "event: response.completed\n\
             data: {{\"type\":\"response.completed\",\"response\":{{\"id\":\"resp_1\",\"status\":\"completed\",\
             \"model\":\"gpt-6.2-sol-2026-11-20\",\"output\":[{{\"type\":\"reasoning\",\"summary\":[]}},\
             {{\"type\":\"message\",\"content\":[{{\"type\":\"output_text\",\"text\":{}}}]}}],\
             \"usage\":{{\"input_tokens\":1200,\"input_tokens_details\":{{\"cached_tokens\":1024,\"cache_write_tokens\":0}},\
             \"output_tokens\":300,\"output_tokens_details\":{{\"reasoning_tokens\":250}},\"total_tokens\":1500}}}}}}\n\n",
            serde_json::to_string(text).unwrap()
        )
    }

    #[test]
    fn a_whole_answer_has_its_text_model_and_usage() {
        let stream = format!(
            "{CREATED}{}{}{}",
            delta("Hel"),
            delta("lo"),
            completed("Hello")
        );
        let answer = read(stream.as_bytes());
        assert_eq!(answer.end, StreamEnd::Complete);
        assert_eq!(answer.text, "Hello");
        assert_eq!(answer.status.as_deref(), Some("completed"));
        assert_eq!(answer.model.as_deref(), Some("gpt-6.2-sol-2026-11-20"));
        assert!(answer.counted);
        assert_eq!(
            answer.usage,
            TokenUsage {
                input_tokens: 1200,
                cached_input_tokens: 1024,
                output_tokens: 300,
            },
            "reasoning is inside the output count"
        );
    }

    #[test]
    fn the_end_s_output_wins_over_the_deltas() {
        let stream = format!("{CREATED}{}{}", delta("Hel"), completed("Hello"));
        assert_eq!(read(stream.as_bytes()).text, "Hello");
    }

    #[test]
    fn a_stream_cut_after_the_answer_began_is_broken_without_a_count() {
        let stream = format!(
            "{CREATED}{}event: response.output_text.delta\ndata: {{\"de",
            delta("Hel")
        );
        let answer = read(stream.as_bytes());
        assert!(matches!(answer.end, StreamEnd::Broken(_)));
        assert!(answer.started());
        assert_eq!(answer.text, "Hel");
        assert!(!answer.counted);
    }

    #[test]
    fn an_error_event_ends_the_stream_with_its_code() {
        let stream = "event: error\ndata: {\"type\":\"error\",\"code\":\"server_is_overloaded\",\
            \"message\":\"Overloaded\",\"param\":null,\"sequence_number\":0}\n\n";
        let answer = read(stream.as_bytes());
        assert!(!answer.started());
        assert_eq!(
            answer.end,
            StreamEnd::Failed {
                code: "server_is_overloaded".into(),
                message: "Overloaded".into()
            }
        );
    }

    #[test]
    fn events_without_names_are_read_by_their_data() {
        let stream = format!(
            "{}{}",
            CREATED.replace("event: response.created\n", ""),
            completed("Hi").replace("event: response.completed\n", "")
        );
        let answer = read(stream.as_bytes());
        assert_eq!(answer.end, StreamEnd::Complete);
        assert_eq!(answer.text, "Hi");
    }

    #[test]
    fn a_count_larger_than_what_was_sent_is_bounded() {
        let mut usage = TokenUsage::default();
        assert!(read_usage(
            &serde_json::json!({"input_tokens": 10, "input_tokens_details": {"cached_tokens": 40}, "output_tokens": 2}),
            &mut usage
        ));
        assert_eq!(usage.cached_input_tokens, 10);
        assert!(!read_usage(&Value::Null, &mut usage));
    }
}
