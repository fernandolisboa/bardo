# Claude plan fixtures

What a stand-in `claude` (`standin/main.rs`) answers in the Claude
plan tests (`tests/claude_code.rs`, #547, ADR-0060), one folder a
scenario: `version.txt` for `claude --version`, `auth-status.json` (and
`auth-status.exit`) for `claude auth status`, and `run.jsonl` for a `-p`
run with `--output-format stream-json`, with the stand-in's directives
(`#read-line`, `#read-stdin`, `#sleep`, `#child`, `#exit`) between the events.

Written on 2026-12-13 from Claude Code's documentation (*CLI reference*,
*Authentication*, *Run Claude Code programmatically*, and the Agent SDK's
TypeScript reference for `SDKSystemMessage`, `SDKAssistantMessage`,
`SDKRateLimitEvent` and `SDKResultMessage`), because recording them needs
a signed-in Claude plan. The fields of `claude auth status` other than
`authMethod`, `configDirectory` and `loginExpiresAt` are not documented;
Bardo reads `email` when it is there and nothing else. The real-plan
checks of the regression pass (#233) record the real answers; replace
these with them.

Recorded on 2026-12-13 from Claude Code 2.1.346 with no sign-in and no
request sent (only the `initialize` control request, which costs
nothing): `system/init` is not sent until a user message arrives, so it
cannot stop a key before it pays; the answer to `initialize` carries an
`account` with `apiProvider` (`firstParty`, `bedrock`, ...),
`apiKeySource` when a key would pay (`ANTHROPIC_API_KEY`, ...) and
`tokenSource` (`none`, `CLAUDE_CODE_OAUTH_TOKEN`, ...). The runs below
answer it first, in that shape; the `tokenSource` of a `/login` plan
sign-in (`claude.ai` here) is written, not recorded. `claude auth status`
also says `loggedIn` and `apiProvider`.

| Scenario | What it shows |
| --- | --- |
| `signed-in` | Version 2.1.354, a `claude.ai` sign-in with its end date, a tiny run that answers `OK`. |
| `not-signed-in` | `authMethod: none`, exit code 1. |
| `api-key` | `authMethod: api_key`: Claude Code would bill a key. |
| `old-version` | 2.1.300, under the minimum. |
| `not-claude-code` | A program that does not print a version. |
| `key-in-use` | A run whose `initialize` answer reports a saved Console key (`/login managed key`): ended before its request. |
| `cloud` | A run whose `initialize` answer names Bedrock: ended before its request. |
| `limit-refused` | A refused `rate_limit_event` and a result with status 429. |
| `dies` | A run that ends with exit code 1 and no result. |
| `tree` | A run that starts a child of its own and never ends. |
| `silent` | A run that never answers `initialize`. |

Written on 2026-12-13 for the text written on the plan (#548), in the
same shape, from the same documentation; the real-plan checks (#233)
record them:

| Scenario | What it shows |
| --- | --- |
| `write-prose` | Text written as partial deltas, the assistant message with its usage, and a `success` result. |
| `write-json` | A JSON answer read from the result's `structured_output`, not from the text. |
| `json-missing` | A JSON request whose result has no `structured_output`: an unreadable answer. |
| `cut-short` | A result with `stop_reason: max_tokens`: cut at the token limit. |
| `schema-failed` | A result with `stop_reason: schema_enforcement_failed`: the answer never matched its schema (Claude 5.6). |
| `sign-in-expired` | An error result with status 401 after the request was written. |
| `model-missing` | An error result with status 404 for the model asked for. |
| `writing-slowly` | A run that sleeps after its first delta, for the stop and idle watches. |

Written on 2026-12-13 for the plan's limits (#549), from the Agent SDK's
TypeScript reference for `SDKRateLimitEvent` (`status`, `resetsAt`,
`utilization`, `errorCode`, `canUserPurchaseCredits`,
`hasChargeableSavedPaymentMethod`, `overageEnabled`); the real-plan
checks (#233) record them:

| Scenario | What it shows |
| --- | --- |
| `limit-warning` | `write-prose` with an `allowed_warning` event at 87% and `overageEnabled`: the text is written and the warning kept. |
| `credits-required` | A refused event with `errorCode: credits_required` and no reset time: the plan's included usage is gone until usage credits are bought. |
