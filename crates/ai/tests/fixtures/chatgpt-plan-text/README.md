# ChatGPT plan text fixtures

Raw HTTP responses that the ChatGPT plan's text tests
(`tests/chatgpt_plan_text.rs`, #572) replay instead of calling the
Responses API on a ChatGPT plan's token.

Written on 2026-12-14 from OpenAI's *Sign in with ChatGPT* pages
(developers.openai.com/siwc: *Preview limitations*, *Models and inference*,
*Errors and recovery*) and the Responses API's streaming shapes, because
recording them needs a real ChatGPT plan. The real-plan session (#233)
checks them against a real account; the QA pass's capture run records
them for real (ADR-0059).

A plan answer streams as a key's does (`../openai/README.md`); a plan
request carries no `max_output_tokens` and no cache rule, so the
responses echo none.

- `plan-prose.http`, `plan-json.http`: a prose answer and a structured
  (JSON by schema) answer. OpenAI's pages do not say whether the plan
  takes `text.format`; `plan-json.http` is the answer if it does, and
  `plan-unsupported-format.http` the refusal if it does not. Which one a
  real plan gives is a real-plan check.
- `plan-usage-limit.http`: `subscription_sharing_usage_limit_exceeded`
  (429) before any answer: a plan limit with no reset time.
- `plan-usage-limit-at-start.http`: the same as a `response.failed`
  event before any text.
- `plan-usage-limit-midway.http`: the same after text began: a lost
  answer.
- `plan-not-eligible.http`: `subscription_sharing_user_not_eligible`
  (403).
- `plan-unsupported-format.http`, `plan-unsupported-model.http`:
  `subscription_sharing_unsupported_capability` (400) with `error.param`
  naming the answer's format, and a model.
- `plan-usage-unavailable.http`, `plan-user-unavailable.http`,
  `plan-bare-503.http`: the plan unavailable for now (503).
- `plan-invalid-user.http`, `plan-bare-401.http`: the sign-in refused
  (401), structured and bare.
- `plan-bare-403.http`: a region OpenAI does not serve, bare.
- `plan-scope-not-authorized.http`: `chatpass_v2_scope_not_authorized`
  (403).
- `plan-invalid-authorization-context.http`:
  `chatpass_v2_invalid_authorization_context` (403).
- `plan-rate-limit.http`, `plan-bare-429.http`: a rate limit (429), coded
  and bare. A bare 429 is read as a rate limit, never as the usage limit:
  waited on and tried again, and never moved to the key by a switch.
- `plan-route-not-supported.http`:
  `subscription_sharing_route_not_supported` (403).
