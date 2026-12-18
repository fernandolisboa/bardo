//! OpenAI's text on the user's ChatGPT plan (#572, ADR-0061 decisions 4
//! and 5, `docs/spec/openai-and-google.md`, *The ChatGPT plan*).
//!
//! The OpenAI text adapter's request and reading (`openai.rs`), sent with
//! the access token of the plan's sign-in (#571) and the preview's rules,
//! as OpenAI's *Preview limitations* and *Models and inference* pages give
//! them (read again on 2026-12-14): `store: false` and `stream: true`,
//! the instructions in `instructions` (never a system message item), and
//! none of the fields the plan refuses. So the answer's room is not set
//! (`max_output_tokens` is refused): a long answer is as long as the
//! model's own limit allows, and one cut short fails as it does on the
//! key. Nor is the cache rule sent: the pages do not name it.
//!
//! JSON by schema (`text.format`) is not named by those pages either. It is
//! sent; a plan that refuses it answers `subscription_sharing_unsupported_
//! capability` naming the field, which reads as [`LimitReason::PlanCannotTake`]:
//! the request goes to the key under the rules of a plan limit (the switch
//! if the user turned it on, the offer on the failed job otherwise).
//!
//! Refusals follow OpenAI's *Errors and recovery* page (read again on
//! 2026-12-14); see [`plan_refused`]. Like the key's, a request that left is
//! never sent again by itself (ADR-0030), and one stopped by its job is
//! given up (ADR-0034).
//!
//! The route is behind `bardo_app`'s `CHATGPT_PLAN_ROUTE_ON` (on since
//! #590): nothing constructs this adapter in a build that turns it off.

use bardo_domain::{
    ApiKey, GeneratedText, LimitReason, Provider, ProviderFailure, ProviderFailureKind, Stop,
    TextRequest,
};
use serde_json::Value;

use crate::http::{HttpRequest, HttpResponse, Transport, UreqTransport};
use crate::idle::Watched;
use crate::openai::{
    Answered, PaidRules, detail, error_code, read_answer, response_body, send_paid_by,
};
use crate::retry::{Backoff, Sleeper, thread_sleeper};

/// The usage-limit code: never waited on, never sent again.
pub const USAGE_LIMIT: &str = "subscription_sharing_usage_limit_exceeded";
/// A field, tool, model or input the plan does not take.
pub const UNSUPPORTED: &str = "subscription_sharing_unsupported_capability";
/// OpenAI's help page on using the plan in other apps, which says where
/// ChatGPT shows each app's usage (*Settings › Usage*) and its limits:
/// what the plan limit's failure points to (read on 2026-12-14).
pub const USAGE_PAGE: &str =
    "https://help.openai.com/en/articles/20001542-using-your-chatgpt-plan-in-other-apps-and-sites";

/// Codes that tell the request to come back later: the plan keeps the
/// sign-in, and the key route's retries apply.
const TRY_LATER: [&str; 2] = [
    "subscription_sharing_usage_unavailable",
    "subscription_sharing_user_unavailable",
];

/// Codes after which the request is not sent again: the usage limit, and
/// every refusal that sending the same body cannot lift.
const NEVER_WAIT: [&str; 7] = [
    USAGE_LIMIT,
    UNSUPPORTED,
    "subscription_sharing_user_not_eligible",
    "subscription_sharing_route_not_supported",
    "subscription_sharing_invalid_user",
    "chatpass_v2_scope_not_authorized",
    "chatpass_v2_invalid_authorization_context",
];

/// Whether an error body is OpenAI speaking: its structured error, or the
/// bare `{"detail": ...}` the plan's admission answers with before a
/// stream opens.
fn plan_own_words(body: &Value) -> bool {
    crate::openai::own_words(body) || body["detail"].is_string()
}

const PLAN_RULES: PaidRules = PaidRules {
    own_words: plan_own_words,
    never_wait: &NEVER_WAIT,
};

/// What the plan's answers are recorded under: no money, with their value
/// at OpenAI's API rates beside it.
const REPORTED_AS: Provider = Provider::ChatGptPlan;

/// The plan's request for `request`, to `model`, with the plan's access
/// token.
pub fn plan_request(
    api_url: &str,
    token: &ApiKey,
    request: &TextRequest,
    model: &str,
) -> Result<HttpRequest, ProviderFailure> {
    let body = response_body(request, model)?;
    Ok(HttpRequest::post_json(
        format!("{}/responses", api_url.trim_end_matches('/')),
        body.to_string(),
    )
    .header("authorization", format!("Bearer {}", token.expose()))
    .header("accept", "text/event-stream"))
}

/// What a refusal of the plan means (*Errors and recovery*, read on
/// 2026-12-14):
///
/// | OpenAI answers | Bardo |
/// | --- | --- |
/// | the usage limit | a plan limit with no reset time |
/// | a rate limit, coded or a bare 429 | waited on as the key's is; never switched |
/// | a field it does not take, when it is the answer's format | the key, under the plan limit's rules |
/// | any other field, tool or model it does not take | not allowed, naming it |
/// | the plan not usable by this account | not allowed, no retry |
/// | its sign-in refused, or a bare 401 | the sign-in refused: one refresh, then *Sign in again* |
/// | usage or user unavailable, a bare 503 | the plan down for now, with the key's retries |
/// | a scope or route refused, a bare 403 | not allowed, with OpenAI's reason |
pub fn plan_refused(response: &HttpResponse) -> ProviderFailure {
    let body: Value = serde_json::from_str(&response.body).unwrap_or(Value::Null);
    refusal(
        response.status,
        &error_code(&body),
        body["error"]["message"]
            .as_str()
            .or(body["detail"].as_str())
            .unwrap_or_default(),
        body["error"]["param"].as_str().unwrap_or_default(),
    )
    .by(REPORTED_AS)
}

fn refusal(status: u16, code: &str, message: &str, param: &str) -> ProviderFailure {
    let said = detail(message, || format!("HTTP {status}"));
    let named = if code.is_empty() { "-" } else { code };
    let plain = |kind, what: &str| ProviderFailure::new(kind, format!("{what} ({named}: {said})"));
    match (status, code) {
        (_, USAGE_LIMIT) => plain(
            ProviderFailureKind::LimitReached,
            "the ChatGPT plan refused this for its usage limit; see Settings › Usage in ChatGPT",
        )
        .limited(LimitReason::PlanLimit { resets_at: None }),
        (_, UNSUPPORTED) if param == "text" || param.starts_with("text.") => plain(
            ProviderFailureKind::LimitReached,
            &format!("the ChatGPT plan does not take {param}"),
        )
        .limited(LimitReason::PlanCannotTake),
        (_, UNSUPPORTED) => plain(
            ProviderFailureKind::NotAllowed,
            &format!(
                "the ChatGPT plan does not take {}",
                if param.is_empty() {
                    "part of this request"
                } else {
                    param
                }
            ),
        ),
        (_, "subscription_sharing_user_not_eligible") => plain(
            ProviderFailureKind::NotAllowed,
            "the ChatGPT plan cannot be used by this account",
        ),
        (_, "subscription_sharing_invalid_user") | (401, _) => plain(
            ProviderFailureKind::Rejected,
            "OpenAI refused the ChatGPT plan's sign-in",
        ),
        (_, code) if TRY_LATER.contains(&code) => plain(
            ProviderFailureKind::ProviderDown,
            "the ChatGPT plan cannot be used for now",
        ),
        (503, _) => plain(
            ProviderFailureKind::ProviderDown,
            "the ChatGPT plan cannot be used for now",
        ),
        (403, _) => plain(
            ProviderFailureKind::NotAllowed,
            "OpenAI did not allow the ChatGPT plan's request",
        ),
        (429, _) => plain(ProviderFailureKind::LimitReached, "OpenAI is busy")
            .limited(LimitReason::RateLimit),
        (500..=599, _) => plain(ProviderFailureKind::ProviderDown, "OpenAI failed"),
        _ => plain(
            ProviderFailureKind::Unexpected,
            "OpenAI refused the ChatGPT plan's request",
        ),
    }
}

/// The plan's text answer: the key's reading, with what a plan's stream
/// may say in place of a response (a usage limit before any text is a
/// plan limit; after text began it is a lost answer, recorded with what
/// the stream counted and never sent again).
fn plan_answer(
    answer: crate::openai_stream::StreamedAnswer,
    asked: &str,
) -> Result<GeneratedText, ProviderFailure> {
    use crate::openai_stream::StreamEnd;
    let plan_error = match &answer.end {
        StreamEnd::Failed { code, message } if is_plan_code(code) => {
            Some((code.clone(), message.clone()))
        }
        _ => match (answer.status.as_deref(), &answer.error) {
            (Some("failed"), Some((code, message))) if is_plan_code(code) => {
                Some((code.clone(), message.clone()))
            }
            _ => None,
        },
    };
    if let Some((code, message)) = plan_error {
        let wrote_nothing = answer.text.is_empty() && answer.refusal.is_empty();
        let failure = if wrote_nothing {
            let status = if code == USAGE_LIMIT { 429 } else { 400 };
            refusal(status, &code, &message, "")
        } else {
            // After text began: a lost answer, never sent again on either
            // route (ADR-0034).
            ProviderFailure::new(
                ProviderFailureKind::AnswerLost,
                format!(
                    "the ChatGPT plan stopped the answer midway ({code}: {})",
                    detail(&message, String::new)
                ),
            )
        };
        let failure = if answer.counted {
            failure.billed(
                answer.model.clone().unwrap_or_else(|| asked.to_owned()),
                answer.usage.into(),
            )
        } else {
            failure
        };
        return Err(failure.by(REPORTED_AS));
    }
    match read_answer(answer, asked) {
        Ok(written) => Ok(GeneratedText {
            provider: REPORTED_AS,
            ..written
        }),
        Err(failure) => Err(failure.by(REPORTED_AS)),
    }
}

fn is_plan_code(code: &str) -> bool {
    code.starts_with("subscription_sharing_") || code.starts_with("chatpass_")
}

/// Writes text on the ChatGPT plan over HTTPS, with the plan's access
/// token in place of a key.
pub struct ChatGptPlanText<T = Watched<UreqTransport>> {
    transport: T,
    api_url: String,
    backoff: Backoff,
    sleep: Sleeper,
}

impl ChatGptPlanText {
    pub fn new() -> Self {
        use crate::openai::OpenAiTextGenerator as Key;
        Self::with_transport(Watched::new(
            UreqTransport::for_streams(Key::CONNECT, Key::FIRST_ANSWER, Key::WHOLE_ANSWER),
            Key::SILENCE,
        ))
    }
}

impl Default for ChatGptPlanText {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Transport> ChatGptPlanText<T> {
    pub fn with_transport(transport: T) -> Self {
        Self {
            transport,
            api_url: crate::chatgpt_plan::API_URL.to_owned(),
            backoff: Backoff::default(),
            sleep: thread_sleeper(),
        }
    }

    /// Replaces how the adapter waits between retries.
    pub fn with_sleeper(mut self, sleep: Sleeper) -> Self {
        self.sleep = sleep;
        self
    }

    pub fn transport(&self) -> &T {
        &self.transport
    }

    /// Writes `request` on the plan with `model`, the user's main model
    /// for a main-model task (the quick model's tasks name it themselves),
    /// with `token`, the plan's access token.
    pub fn write(
        &self,
        model: &str,
        token: &ApiKey,
        request: &TextRequest,
        stop: &Stop,
    ) -> Result<GeneratedText, ProviderFailure> {
        let http = plan_request(&self.api_url, token, request, model)?;
        match send_paid_by(
            &self.transport,
            &self.backoff,
            &self.sleep,
            &http,
            stop,
            &PLAN_RULES,
        )
        .map_err(|failure| failure.by(REPORTED_AS))?
        {
            Answered::Answer(answer) => plan_answer(*answer, model),
            Answered::Refused(response) => Err(plan_refused(&response)),
        }
    }
}
