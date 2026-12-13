# Claude plan fixtures

What a stand-in `claude` (`standin/main.rs`) answers in the Claude
plan tests (`tests/claude_code.rs`, #547, ADR-0060), one folder a
scenario: `version.txt` for `claude --version`, `auth-status.json` (and
`auth-status.exit`) for `claude auth status`, and `run.jsonl` for a `-p`
run with `--output-format stream-json`, with the stand-in's directives
(`#read-stdin`, `#sleep`, `#child`, `#exit`) between the events.

Written on 2026-12-13 from Claude Code's documentation (*CLI reference*,
*Authentication*, *Run Claude Code programmatically*, and the Agent SDK's
TypeScript reference for `SDKSystemMessage`, `SDKAssistantMessage`,
`SDKRateLimitEvent` and `SDKResultMessage`), because recording them needs
a signed-in Claude plan. The fields of `claude auth status` other than
`authMethod`, `configDirectory` and `loginExpiresAt` are not documented;
Bardo reads `email` when it is there and nothing else. The real-plan
checks of the regression pass (#233) record the real answers; replace
these with them.

| Scenario | What it shows |
| --- | --- |
| `signed-in` | Version 2.1.318, a `claude.ai` sign-in with its end date, a tiny run that answers `OK`. |
| `not-signed-in` | `authMethod: none`, exit code 1. |
| `api-key` | `authMethod: api_key`: Claude Code would bill a key. |
| `old-version` | 2.1.300, under the minimum. |
| `not-claude-code` | A program that does not print a version. |
| `key-in-use` | A run whose `system/init` reports a saved Console key (`/login managed key`): ended before its request. |
| `limit-refused` | A refused `rate_limit_event` and a result with status 429. |
| `dies` | A run that ends with exit code 1 and no result. |
| `tree` | A run that starts a child of its own and never ends. |
| `silent` | A run that never says how it would bill. |
