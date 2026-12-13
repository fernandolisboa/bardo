# ADR-0060: Claude text can run on the user's own plan through their Claude Code

- Status: Accepted (2026-12-13, with slice #547)
- Date: 2026-12-12
- Issue: #545 (tracking #544)
- Spec: `docs/spec/claude-plan.md`
- Builds on: ADR-0028 (a provider plan without a key), ADR-0031 (streamed answers), ADR-0034 (a stopped job gives up its request), ADR-0037 (web research behind a port), ADR-0058 (run ahead)

## Context

Bardo writes all its text through the Claude API with the user's key, billed in dollars. Users who pay for a Claude plan (Pro, Max, Ultra) have usage included in it that Bardo cannot spend. Plans with API credits (Max, Ultra, Team, since 2026-10-07) can already pay Bardo's API route with a key from their linked Console organization; that needs no change and covers part of the need, but not the plan's own usage.

What Anthropic documents, checked on 2026-12-12:

- The help center article on using Claude Code with a Pro or Max plan (support.claude.com, article 15036540) says that the Agent SDK, `claude -p` and third-party app usage signed in with a plan draw from the plan's limits (updates of 2026-06-15 and 2026-10-07).
- Claude Code's *Legal and compliance* page reserves subscription OAuth for ordinary use of Claude Code and Anthropic's apps. Developers may not offer a Claude.ai sign-in in their own apps, route requests through Free, Pro, Max or Ultra credentials on behalf of their users, or collect, store or intermediate Claude.ai credentials or tokens. The same page says this does not prevent an end user from signing in to the unmodified Claude Code binary with their own plan. Advertised limits assume ordinary, individual use, and Anthropic may enforce these rules without notice. The page also says developers building products, including with the Agent SDK (whose command line `claude -p` is), should use API keys, and that running Claude Code inside a product offered to others requires the Commercial Terms. The help article's 2026-06-15 update says an announced change to Agent SDK plan usage was paused, not dropped.
- `claude -p` takes the request on standard input as stream-json (image blocks included), emits events and a final result with token usage, takes a JSON Schema for structured output, and reports plan limits as `rate_limit_event` (status `allowed`, `allowed_warning` or `rejected`, reset time, use). `claude auth status` answers in JSON with the sign-in method. `--bare` ignores the plan sign-in; `--safe-mode` turns off the user's customizations (CLAUDE.md, memory, plugins, hooks, MCP) and keeps it. Several credentials outrank the plan sign-in (API key and token variables, profiles, federation, a Console key saved by `/login`); the `system/init` event says which one a run uses (`apiKeySource`).

Other ways were set aside: calling the API with Claude Code's OAuth token is what the terms forbid; embedding the Agent SDK's Python or TypeScript package would put a runtime in Bardo and still drive the same program; asking the user to paste a `claude setup-token` token into Bardo would make Bardo keep a Claude credential.

## Decision

1. **A plan route through the user's own Claude Code.** A `crates/ai` adapter implements `TextGenerator` (and, if its slice confirms it, `WebResearcher`) by running the user's installed Claude Code once per request with `claude -p`, as the user would in a terminal. `Provider::ClaudePlan` (code `claude-plan`) stands for it, a provider without a key listed under **Plans you sign in to** (as ADR-0028).
2. **Bardo never touches the sign-in, and only the plan pays.** The user signs in to Claude Code with Claude Code. Bardo reads `claude auth status`, accepts only a plan sign-in (`claude.ai` or `oauth_token`), and never reads, copies, keeps or sends a Claude credential. It runs the program unmodified and ships none of it. Each run drops the variables that outrank the plan sign-in and ends before sending the request unless its `system/init` reports `apiKeySource: none`.
3. **Isolated, tool-less runs.** Each run starts with no window, in a Job Object that kills it when closed, from an empty folder Bardo owns; the request goes in on standard input and the instructions and schema in files, never on the command line. It replaces Claude Code's system prompt, runs in safe mode with auto memory off, loads no MCP server, skill or command, gives no built-in tool (research names WebSearch and WebFetch only), answers no permission prompt and keeps no session. Same model and effort as the API route. At most two run at once.
4. **The user picks which route comes first, and the switch each way.** The API key stays the default. A route-aware generator in `crates/app` holds both adapters; a checked plan counts as a saved Claude key (as ADR-0028), and the answer says which provider wrote it, so Costs records the right one. A switch moves a refused request (nothing written, nothing billed) to the other route for the rest of that job only: from the API key to the plan when the credit balance is used up (not on a rate limit), from the plan to the key when the plan's limit is reached. `ProviderFailure` gains the reason that tells these apart and a plan limit's reset time. Both switches are off by default; without them the job's failure offers the other route for that job. Moving to the key spends money, so it is never done without that setting or that click, and it passes the usual estimate and budget check first; a lost answer is never sent again on either route.
5. **Plan runs cost US$ 0 in Costs.** They are recorded with their tokens and model under the Claude plan at no charge, so dollar budgets do not count them, with their value at API rates shown beside. Claude Code's own `total_cost_usd` is not used. The plan's limit windows, as reported, are shown on the card and in Costs.
6. **Tested with a stand-in.** Adapter tests run a test binary that replays recorded event streams; checks on a real plan go to the regression pass.

## Consequences

- A user with a plan can write Bardo's text from its usage, and choose the order of the two routes; with neither switch on, nothing changes for a user who does not opt in.
- The route depends on a program Bardo does not control: a new Claude Code version can change flags or events. A minimum version is checked, the card's **Check** proves a run works, and unknown events are ignored.
- Starting a process per request adds a second or two to each text call; two runs at a time at most.
- Pictures and research follow the API route's behaviour only as far as the recorded runs show; research may stay on the key.
- The use is the user's own, on their own computer, through Anthropic's program and sign-in. That it is allowed is Bardo's reading of the documents above (the end user signing in to the unmodified program), not a statement of Anthropic's; the developer sentence and the paused rule are the risk that Anthropic reads it otherwise or changes it. Heavy unattended use (run ahead) may also go past what Anthropic calls ordinary, individual use. The route is opt-in and the key remains for all of these. Making Bardo available to other people (#148), or a change to those pages, reopens this decision.
