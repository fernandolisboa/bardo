//! Reads a Gemini API answer as `streamGenerateContent?alt=sse` streams it.
//!
//! Every event is a `GenerateContentResponse` with no event name: the
//! candidate's text so far comes in pieces, the last piece carries the
//! candidate's `finishReason`, and `usageMetadata` counts what the request
//! used so far (the last count is the whole). A prompt Gemini blocks comes
//! as one event with `promptFeedback.blockReason` and no candidate. Unlike
//! OpenAI's stream there is no closing event: the answer is whole once a
//! finish reason (or a block) arrived and the stream ends.
//!
//! As with the other streams (`claude_stream`, `openai_stream`), the reader
//! never fails: it reports how far the answer got and how it ended, and the
//! adapter decides what that means.

use std::io::Read;
use std::time::Duration;

use bardo_domain::TokenUsage;
use serde_json::Value;

use crate::sse::Events;

/// A stream larger than this is not an answer: 65,536 output tokens in the
/// smallest pieces the API sends stay well below it.
pub const MAX_STREAM_BYTES: u64 = 64 * 1024 * 1024;

/// How a stream ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StreamEnd {
    /// The stream ended after the answer's finish reason, or a block,
    /// arrived.
    Complete,
    /// The API ended the stream with an error in place of an answer, with
    /// its status (`UNAVAILABLE`, `RESOURCE_EXHAUSTED`, ...), its HTTP code,
    /// its message, the wait it asks for and whether a daily quota is
    /// used up.
    Failed {
        status: String,
        code: u16,
        message: String,
        asked_wait: Option<Duration>,
        for_the_day: bool,
    },
    /// The stream stopped before the answer did: the connection dropped,
    /// went silent, or sent something unreadable.
    Broken(String),
}

/// What a streamed answer said, as far as it got.
#[derive(Debug, Clone, PartialEq)]
pub struct StreamedAnswer {
    /// The model that answers, as the answer names it (`modelVersion`).
    pub model: Option<String>,
    /// Whether anything of an answer arrived.
    pub began: bool,
    /// The answer's text so far, in order; thoughts left out.
    pub text: String,
    /// Why the candidate ended (`STOP`, `MAX_TOKENS`, `SAFETY`, ...);
    /// `None` before its last piece arrived.
    pub finish_reason: Option<String>,
    /// What Gemini said of an end other than `STOP`, when it said it.
    pub finish_message: Option<String>,
    /// Why Gemini blocked the prompt, when it did.
    pub block_reason: Option<String>,
    /// What the request used, as the latest count says.
    pub usage: TokenUsage,
    /// Whether a count arrived.
    pub counted: bool,
    pub end: StreamEnd,
}

impl StreamedAnswer {
    /// An answer of which nothing arrived, ended as `end` says.
    pub fn unstarted(end: StreamEnd) -> Self {
        Self {
            model: None,
            began: false,
            text: String::new(),
            finish_reason: None,
            finish_message: None,
            block_reason: None,
            usage: TokenUsage::default(),
            counted: false,
            end,
        }
    }

    /// Whether generation began, so the request is billed even though the
    /// answer may not have arrived whole.
    pub fn started(&self) -> bool {
        self.began
    }

    /// Whether the answer's end arrived: a finish reason or a block.
    pub fn ended(&self) -> bool {
        self.finish_reason.is_some() || self.block_reason.is_some()
    }

    /// Reads one `GenerateContentResponse`, a piece of a stream or an
    /// answer that came whole.
    pub fn read_piece(&mut self, piece: &Value) {
        if let Some(model) = piece["modelVersion"]
            .as_str()
            .filter(|model| !model.is_empty())
        {
            self.model = Some(model.to_owned());
        }
        if read_usage(&piece["usageMetadata"], &mut self.usage) {
            self.counted = true;
        }
        if let Some(reason) = piece["promptFeedback"]["blockReason"].as_str() {
            self.began = true;
            self.block_reason = Some(reason.to_owned());
        }
        let candidate = &piece["candidates"][0];
        if candidate.is_null() {
            return;
        }
        self.began = true;
        let parts = candidate["content"]["parts"]
            .as_array()
            .into_iter()
            .flatten();
        for part in parts.filter(|part| !part["thought"].as_bool().unwrap_or(false)) {
            self.text
                .push_str(part["text"].as_str().unwrap_or_default());
        }
        if let Some(reason) = candidate["finishReason"]
            .as_str()
            .filter(|reason| !reason.is_empty())
        {
            self.finish_reason = Some(reason.to_owned());
        }
        if let Some(message) = candidate["finishMessage"]
            .as_str()
            .filter(|message| !message.trim().is_empty())
        {
            self.finish_message = Some(message.to_owned());
        }
    }
}

/// Reads what a request used: every token sent (those Gemini read back
/// from its implicit cache among them, and those a tool's results added)
/// and every token written (thoughts among them, which are billed as
/// output). False when there is no count.
pub(crate) fn read_usage(usage: &Value, into: &mut TokenUsage) -> bool {
    let Some(prompt) = usage["promptTokenCount"].as_u64() else {
        return false;
    };
    let count = |name: &str| usage[name].as_u64().unwrap_or(0);
    let input = prompt.saturating_add(count("toolUsePromptTokenCount"));
    *into = TokenUsage {
        input_tokens: input,
        // The prompt's count includes what came from the cache.
        cached_input_tokens: count("cachedContentTokenCount").min(input),
        output_tokens: count("candidatesTokenCount").saturating_add(count("thoughtsTokenCount")),
    };
    true
}

/// The details of a Google error (`google.rpc.*`).
fn details(error: &Value) -> impl Iterator<Item = &Value> {
    error["details"].as_array().into_iter().flatten()
}

/// Whether an error says a daily quota is used up (`QuotaFailure` names a
/// `...PerDay...` quota among its violations): it lifts at the day's reset,
/// not after the short wait a rate limit asks for.
pub(crate) fn for_the_day(error: &Value) -> bool {
    details(error)
        .filter_map(|detail| detail["violations"].as_array())
        .flatten()
        .filter_map(|violation| violation["quotaId"].as_str())
        .any(|id| id.contains("PerDay"))
}

/// The wait an error asks for (`RetryInfo.retryDelay`, as `"20s"`).
pub(crate) fn asked_wait(error: &Value) -> Option<Duration> {
    details(error)
        .filter_map(|detail| detail["retryDelay"].as_str())
        .find_map(|delay| delay.trim().strip_suffix('s')?.parse::<f64>().ok())
        .filter(|seconds| seconds.is_finite() && *seconds >= 0.0)
        .and_then(|seconds| Duration::try_from_secs_f64(seconds).ok())
}

/// The error a body carries in place of an answer: `{"error": {"code",
/// "message", "status", "details"}}`.
pub(crate) fn error_of(body: &Value) -> Option<StreamEnd> {
    let error = &body["error"];
    if !error.is_object() {
        return None;
    }
    Some(StreamEnd::Failed {
        status: error["status"].as_str().unwrap_or_default().to_owned(),
        code: error["code"]
            .as_u64()
            .and_then(|code| u16::try_from(code).ok())
            .unwrap_or(0),
        message: error["message"].as_str().unwrap_or_default().to_owned(),
        asked_wait: asked_wait(error),
        for_the_day: for_the_day(error),
    })
}

/// Reads the events of `body` until the stream ends, the API reports an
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
            // What came after the end is not needed.
            Err(_) if answer.ended() => return StreamEnd::Complete,
            Err(error) => return StreamEnd::Broken(error.to_string()),
        };
        let piece: Value = match serde_json::from_str(&event.data) {
            Ok(piece) => piece,
            Err(_) if answer.ended() => return StreamEnd::Complete,
            // Part of an answer that did not arrive whole: what Gemini wrote
            // may be billed.
            Err(error) => {
                answer.began = true;
                return StreamEnd::Broken(format!("unreadable event: {error}"));
            }
        };
        // An error after the answer's end takes nothing away from it.
        if let Some(failed) = error_of(&piece).filter(|_| !answer.ended()) {
            return failed;
        }
        answer.read_piece(&piece);
    }
    if answer.ended() {
        StreamEnd::Complete
    } else {
        StreamEnd::Broken("the stream ended before the answer did".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(text: &str) -> String {
        format!(
            "data: {{\"candidates\":[{{\"content\":{{\"parts\":[{{\"text\":{}}}],\"role\":\"model\"}},\"index\":0}}],\
             \"usageMetadata\":{{\"promptTokenCount\":900,\"totalTokenCount\":900}},\"modelVersion\":\"gemini-4-neon\",\
             \"responseId\":\"r1\"}}\r\n\r\n",
            serde_json::to_string(text).unwrap()
        )
    }

    fn last(text: &str) -> String {
        format!(
            "data: {{\"candidates\":[{{\"content\":{{\"parts\":[{{\"text\":{}}}],\"role\":\"model\"}},\"finishReason\":\"STOP\",\"index\":0}}],\
             \"usageMetadata\":{{\"promptTokenCount\":900,\"cachedContentTokenCount\":512,\"candidatesTokenCount\":40,\
             \"thoughtsTokenCount\":160,\"totalTokenCount\":1100}},\"modelVersion\":\"gemini-4-neon\",\"responseId\":\"r1\"}}\r\n\r\n",
            serde_json::to_string(text).unwrap()
        )
    }

    #[test]
    fn a_whole_answer_has_its_text_model_and_usage() {
        let stream = format!("{}{}", piece("Hel"), last("lo"));
        let answer = read(stream.as_bytes());
        assert_eq!(answer.end, StreamEnd::Complete);
        assert_eq!(answer.text, "Hello");
        assert_eq!(answer.finish_reason.as_deref(), Some("STOP"));
        assert_eq!(answer.model.as_deref(), Some("gemini-4-neon"));
        assert!(answer.counted);
        assert_eq!(
            answer.usage,
            TokenUsage {
                input_tokens: 900,
                cached_input_tokens: 512,
                output_tokens: 200,
            },
            "thoughts are inside the output count"
        );
    }

    #[test]
    fn thoughts_are_not_the_answer() {
        let stream = format!(
            "data: {{\"candidates\":[{{\"content\":{{\"parts\":[{{\"text\":\"pondering\",\"thought\":true}}]}}}}]}}\n\n{}",
            last("Hi")
        );
        assert_eq!(read(stream.as_bytes()).text, "Hi");
    }

    #[test]
    fn a_stream_that_ends_without_a_finish_reason_is_broken_and_began() {
        let answer = read(piece("Hel").as_bytes());
        assert!(matches!(answer.end, StreamEnd::Broken(_)));
        assert!(answer.started());
        assert_eq!(answer.text, "Hel");
        assert!(answer.counted, "the prompt was counted at the start");
    }

    #[test]
    fn a_piece_cut_in_the_middle_breaks_the_stream() {
        let stream = format!("{}data: {{\"candidates\":[{{\"con\n\n", piece("Hel"));
        assert!(matches!(read(stream.as_bytes()).end, StreamEnd::Broken(_)));
    }

    #[test]
    fn an_error_in_place_of_an_answer_ends_the_stream_with_its_status() {
        let stream = "data: {\"error\":{\"code\":503,\"message\":\"The model is overloaded.\",\"status\":\"UNAVAILABLE\"}}\n\n";
        let answer = read(stream.as_bytes());
        assert!(!answer.started());
        assert_eq!(
            answer.end,
            StreamEnd::Failed {
                status: "UNAVAILABLE".into(),
                code: 503,
                message: "The model is overloaded.".into(),
                asked_wait: None,
                for_the_day: false,
            }
        );
    }

    #[test]
    fn a_blocked_prompt_is_an_end() {
        let stream = "data: {\"promptFeedback\":{\"blockReason\":\"PROHIBITED_CONTENT\"},\
            \"usageMetadata\":{\"promptTokenCount\":31,\"totalTokenCount\":31},\"modelVersion\":\"gemini-4-neon\"}\n\n";
        let answer = read(stream.as_bytes());
        assert_eq!(answer.end, StreamEnd::Complete);
        assert_eq!(answer.block_reason.as_deref(), Some("PROHIBITED_CONTENT"));
        assert_eq!(answer.usage.input_tokens, 31);
    }

    #[test]
    fn a_count_larger_than_what_was_sent_is_bounded() {
        let mut usage = TokenUsage::default();
        assert!(read_usage(
            &serde_json::json!({"promptTokenCount": 10, "cachedContentTokenCount": 40}),
            &mut usage
        ));
        assert_eq!(usage.cached_input_tokens, 10);
        assert!(!read_usage(&Value::Null, &mut usage));
    }
}
