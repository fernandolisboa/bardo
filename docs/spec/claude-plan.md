# Claude plan spec

- Status: Accepted (slice 1, #547, 2026-12-13; research settled by slice 4, #550, 2026-12-14). Defaults chosen on 2026-12-12; each slice may revisit its own details before it starts.
- Date: 2026-12-12
- Parent issue: #544 (its body links it to the PRD, #4); this spec: #545
- Builds on: the Claude text generator (`crates/ai/src/claude.rs`, streamed answers of ADR-0031), web research (ADR-0037), the Higgsfield plan (ADR-0028: a provider without a key, *Plans you sign in to*), costs and budgets, a stopped job gives up its request (ADR-0034), run ahead (ADR-0058)
- Decision record: ADR-0060 (`docs/adr/0060-claude-text-can-run-on-the-users-own-plan-through-their-claude-code.md`)

## Goal

Every text task in Bardo (themes, scripts, scene plans, the scene chat, Ask Bardo, dossier research, checks) is written by Claude through the Claude API, paid in dollars from a key. A user who already pays for a Claude plan (Pro, Max, Ultra) has usage included in it that Bardo cannot reach today. The **Claude plan route** lets Bardo write that text through the user's own installed and signed-in **Claude Code**, so it draws from the plan's usage instead of the API balance. The API key stays, as the route the user falls back to.

## What Anthropic allows (checked 2026-12-12)

- The help center article *Using Claude Code with your Pro or Max plan* (support.claude.com, article 15036540) says, in its updates of 2026-06-15 and 2026-10-07, that the Agent SDK, `claude -p` and third-party app usage signed in with a plan draw from the plan's limits. The 2026-06-15 update says an announced change to Agent SDK usage was *paused*, not dropped: this can change.
- Claude Code's *Legal and compliance* page says subscription OAuth is meant for ordinary use of Claude Code and Anthropic's own apps; that developers may not offer a Claude.ai sign-in in their own apps, route requests through Free, Pro, Max or Ultra credentials on behalf of their users, or collect, store or intermediate Claude.ai credentials or session tokens; and that this does not prevent an end user from signing in to the unmodified Claude Code binary with their own plan. It also says the advertised limits assume ordinary, individual use, and that Anthropic may enforce these rules without notice.
- The same page says that developers building products, "including those using the Agent SDK", should use API key authentication (`claude -p` is the Agent SDK's command line), and that running Claude Code inside a product offered to others requires Anthropic's Commercial Terms.
- **Bardo's reading**, not Anthropic's word: Bardo is the user's own tool on the user's own computer, and the plan route only runs the program the user installed and signed in to, for that user, as the user could in a terminal; that is the end-user case the page leaves open, not a product offered to others. The developer sentence is the residual risk: Anthropic may read an app that drives `claude -p` on a plan differently, change the paused rule, or enforce without notice. So the route is opt-in, the API key always stays, and the decision is reopened if Bardo is offered to other people (#148) or Anthropic's pages change. Anthropic's page names a contact for questions about permitted use.
- What Bardo therefore never does: offer a Claude sign-in, read, copy or keep Claude Code's tokens, call the API with them, modify or ship Claude Code, or run it for anyone but the user at the computer. The user installs Claude Code and signs in to it themselves; Bardo runs that unmodified program as the user would in a terminal.
- A shortcut that needs no code: Max, Ultra and Team plans include monthly API credits since 2026-10-07 (same article), spent with a key from the Claude Console organization linked to the plan. Saved as Bardo's Claude key, that key pays from those credits through the existing route. The guide says so next to the route's setting.

## Principles

- **Off until the user turns it on.** The API key stays the default route. The user picks the plan route in Settings, after Bardo has found Claude Code and read that it is signed in to a plan.
- **Either one first.** The user chooses which route comes first and whether the other takes over when the first one cannot pay: a user with API credits in their plan spends those first through the key and moves to the plan's usage when they run out; another starts on the plan and keeps the key for when its limit is reached.
- **Bardo never touches the sign-in.** Signing in and out happens in Claude Code (`claude auth login`, `/login`). Bardo only asks `claude auth status` and reads the answer.
- **Never money without a yes.** Bardo never moves from the plan to the API key unless the user turned that on. Without it, a plan that runs out stops the job, says when the limit resets, and offers *Use the API key for this job*.
- **Same jobs, same rules.** The route is behind the `TextGenerator` and `WebResearcher` ports, so features and templates do not change. What does change is said under *The seam* below: which route answered travels back with the answer, and a checked plan counts as a saved Claude key.
- **Nothing of the user's setup leaks in.** Bardo's runs load none of the user's Claude Code settings, hooks, MCP servers, plugins, skills, CLAUDE.md or memory, and give Claude no tool unless the task needs one.
- **Only the plan pays.** A run that would be billed to anything but the plan (a key, a Console login, a profile, a cloud provider) is refused before it sends anything.

## Vocabulary

Each slice adds its terms to `docs/CONTEXT.md` when it lands.

| Term | Meaning |
| --- | --- |
| **Claude route** | How Bardo reaches Claude for text: the *API key* (the default) or the *Claude plan*. One setting for all text tasks, naming the route that comes first. |
| **Route switch** | The other route taking over a job when the first one cannot pay: the API key's credit balance is used up, or the plan's limit is reached. Off by default, one setting for each direction. |
| **Claude plan** | `Provider::ClaudePlan` (code `claude-plan`): the user's own Claude plan, reached through their own Claude Code. A provider without a key, shown under **Plans you sign in to** like the Higgsfield plan. |
| **Claude Code** | Anthropic's command-line program, installed and signed in by the user. Bardo finds it, checks its version and sign-in, and runs it once per text request. |
| **Plan run** | One run of `claude -p` for one text request or one research. |
| **Plan limit** | The plan's usage windows (a five-hour window and a weekly one) as Claude Code reports them: allowed, warning, or refused until a reset time. |

## How it works

### Finding Claude Code

1. Settings › Keys and plans › **Plans you sign in to** gets a **Claude plan** card. It looks for Claude Code on `PATH` (`claude.exe`, then `claude.cmd`) and in the native installer's folder (`%USERPROFILE%\.local\bin`), lists every installation it finds, and uses the first. **Which Claude Code is used is always the user's choice**: the card always offers **Choose file…**, whether or not anything was found (several installations, or one kept off `PATH`). A chosen file wins over detection, is saved in the profile and survives a restart; **Use the one found automatically** clears it. A chosen file that is gone, or that does not answer as Claude Code, shows on the card and is never replaced silently by another one. Bardo looks again each time the API keys tab opens.
2. **Check** runs `claude --version` and `claude auth status` (JSON), both with exactly the environment a plan run gets (below). The minimum version is 2.1.354, the first that knows Claude Opus 5.6 (`loginExpiresAt` needs 2.1.318, `overageEnabled` 2.1.295, `--permission-prompts` 2.1.259); below it the card says to run `claude update`. It reads `authMethod`:
   - `claude.ai` or `oauth_token`: signed in to a plan; the card shows *Signed in* and, when the answer has it, the account and the sign-in's end date (`loginExpiresAt`).
   - `none`: the card says to run `claude auth login` in a terminal, with the steps.
   - `api_key`, `api_key_helper` or `third_party`: Claude Code would bill a key or a cloud provider, not the plan; the route cannot be turned on, and the card says why.
3. **Check** then makes one tiny plan run (a one-word answer at the lowest effort) with the isolation below, so a refused plan, an old version or a blocked network shows on the card and not in a job.
4. The route can be picked once a check passed. The check runs again when Bardo starts and before the first plan run of a session; a failed check turns the route's jobs into a clear *Claude plan unavailable* failure with the card's reason.
5. Slice 1 (#547) settles: each check step runs only once the one before allows it (an old version reads no sign-in; a sign-in that is not a plan makes no run); what a check found is kept for the session and speaks only for the file it checked; the tiny run uses the quick model at the lowest effort with `--max-turns 1`; a run waits at most 60 seconds for the answer to its `initialize` control request before it is given up with nothing written (Claude Code 2.1.346, recorded with no request sent, emits `system/init` only once a user message arrives, so `initialize` is what says who pays before anything is sent); and a run whose Job Object the system refuses is ended at once rather than run without one. Slice 2 (#548) adds the checks at start-up (with the plan first) and before a session's first plan run; they share the card's per-file answer, so a check made at start-up is the one the first run reads. Not in a settings file: the chosen file is a path on this computer.

### A plan run

Bardo starts Claude Code with no window (`CREATE_NO_WINDOW`), inside a Windows Job Object set to kill its processes when the job closes (so a `claude.cmd` launcher's child, or a run left by a Bardo that crashed, never keeps spending usage), from a folder of its own that holds nothing (under the data home). It never puts the user's text or a schema on the command line (Windows limits its length, and `cmd.exe` re-parses a batch launcher's arguments): the request is written to standard input as one stream-json user message and standard input is closed; the instructions and the schema go in files Bardo writes for the run and removes after. Bardo reads standard output until the process exits.

| Flag | Why |
| --- | --- |
| `-p --input-format stream-json --output-format stream-json --verbose` | The request in as a user message (its pictures as image blocks), events out as they happen: progress, usage, limits, the result. |
| `--include-partial-messages` | Text as it is written, for the progress the API route shows (ADR-0031). |
| `--system-prompt-file <file>` | The request's instructions replace Claude Code's own system prompt. |
| `--model <id>` and `--effort <level>` | The same model and effort the API route sends (`claude::model_id`, `claude::effort_settings`). |
| `--json-schema` | A `TextFormat::Json` request: the answer is read from `structured_output`; a run that ends without it fails as an unreadable answer, as on the API route. Claude Code produces it through its own structured-output tool and may retry it, so a JSON request is not held to one turn. The docs show the schema inline only. Slice 2 (#548) found no other form on Claude Code 2.1.346: `--json-schema` refuses a path or `@path` as "not valid JSON", and the `initialize` control request accepts a `jsonSchema` field silently, even when it is not JSON, so it cannot be relied on. So the schema, and only the schema, goes inline on the command line: it is Bardo's own text, never the user's, at most 24,000 bytes. A batch launcher (`claude.cmd`) would put it through `cmd.exe`'s parser, so a JSON request with one is refused with a reason that asks for `claude.exe`, and moves to the API key where the user turned that switch on, as a plan limit does; prose still runs through it. |
| `--tools ""` | No built-in tool for writing (the structured-output tool is Claude Code's own and stays); research stays on the API key (below), so no plan run is given a tool. |
| `--safe-mode`, `--strict-mcp-config`, `--disable-slash-commands`, and `CLAUDE_CODE_DISABLE_AUTO_MEMORY=1` | None of the user's CLAUDE.md, rules, memory, plugins, hooks, MCP servers (connectors included), skills or commands. Safe mode keeps the sign-in, unlike `--bare`. |
| `--permission-mode dontAsk --permission-prompts none` | Nothing waits on a prompt nobody can answer. |
| `--no-session-persistence` | Bardo's requests do not fill the user's Claude Code history. |
| `--max-turns` | A small cap for writing (3, room for a structured-output retry). |

`--bare` is not used: Anthropic documents that bare mode ignores the plan sign-in. The environment of the run drops every variable that outranks the plan sign-in or moves the requests elsewhere: `ANTHROPIC_API_KEY`, `ANTHROPIC_AUTH_TOKEN`, `ANTHROPIC_BASE_URL`, `ANTHROPIC_PROFILE`, `ANTHROPIC_FEDERATION_RULE_ID`, `ANTHROPIC_ORGANIZATION_ID` and the `CLAUDE_CODE_USE_*` provider switches; it keeps `CLAUDE_CONFIG_DIR`, so Claude Code finds the user's sign-in. `CLAUDE_CODE_MAX_OUTPUT_TOKENS` is set from `claude::max_tokens`. A sign-in kept in a file (a Console key saved by `/login`, a federation profile) cannot be dropped this way, so every run first sends the `initialize` control request on standard input and reads the `account` of its answer: it ends at once, before the request is written, unless `apiProvider` is `firstParty` and `apiKeySource` is missing or `none` (the plan's sign-in; a cloud provider set in Claude Code's own settings is caught here too); that run fails as *Claude plan unavailable*, with nothing billed.

What the check must confirm on a real plan, and the slice records as fixtures: that the run uses the plan with these flags (the `initialize` answer's `account` has `apiProvider: firstParty` and no `apiKeySource`, and `system/init` says `apiKeySource: none`), that no CLAUDE.md or memory of the user's reaches the request, that image blocks are accepted on standard input, how the schema is passed and how a JSON answer streams (as structured-output deltas, not text), and which events carry the limits.

### Stop, failures and retries

- **Stop.** A job that is cancelled ends the run (its Job Object is closed). The answer is given up as a lost answer (`AnswerLost`) once the request was written to the run, as `Unreachable` before; the plan counts what was written, and Costs records it at no charge.
- **Failures** are read from the assistant message's `error`, the `system/api_retry` events, and the `result` event (`is_error`, `api_error_status`, `errors`, `terminal_reason`) with the exit code:
  - `authentication_failed`, `oauth_org_not_allowed`, `account_on_hold`: a missing key, with the card's reason.
  - `rate_limit`, `billing_error`, and a `rate_limit_event` with status `rejected`: a **plan limit**: `LimitReached` with its reason (slice 3, #549).
  - `model_not_found` (a plan without the model): the job says which model the plan lacks.
  - `invalid_request` (a prompt too long, a picture refused) and `max_output_tokens`: as the API route reads the same errors.
  - `overloaded` and `server_error` are retried by Claude Code itself (shown as *retrying*) and then fail as unreachable.
  - A run that fails at start-up (version, sign-in, flags) sent nothing and fails as `Unreachable`; a run that exits without a `result` after the request was written fails as a lost answer.
  Bardo adds no retry of its own beyond what the API route has.
- **Time.** A run that writes nothing for 5 minutes is ended, as the API route's idle watch does (`crates/ai/src/idle.rs`).
- **Several at once.** At most 2 plan runs at a time, through a new limiter in the adapter: a request waiting for its turn honours `Stop` and is not counted by the idle watch.

### Plan limits and the route switch

- Each `rate_limit_event` is kept for the session: status, reset time and use (`utilization`) when given. The event does not say which window (five-hour or weekly) it is about, so Bardo shows only what it says: *Plan limit: 62% used, resets at 17:40*.
- `allowed_warning`: the run goes on; a notice says the plan is near its limit and when it resets.
- `rejected`: the job fails as a **plan limit**, naming the reset time. With `errorCode: credits_required` the plan's included usage is gone until the user buys usage credits in their Claude account; the failure says so instead of naming a reset. Its failure offers **Use the API key for this job** (with its price, as any paid text call shows) and **Try again after the reset**. The setting **When the plan's limit is reached, use the API key** (off by default) makes that choice ahead of time; a run ahead (ADR-0058) uses it as set and stops otherwise.
- The other way round: with the API key first, a request the API refuses because the credit balance is used up (`billing_error`, or a credit balance message) is sent again on the plan when **When the API credits run out, use the Claude plan** is on (off by default; it spends no money) and the plan's last check passed. A rate limit of the API does not switch: it passes by itself. Without the setting the failure offers **Use the Claude plan for this job**.
- A switch is for the request that failed and the rest of that job; the next job starts on the first route again, so credits added to the API or a reset plan are used again without the user changing anything. A request is switched only when the first route refused it before writing anything (nothing billed); a lost answer is never sent again on the other route. A switch to the key goes through the same price estimate and budget check as any paid text call before it is sent; a budget that would be passed stops the job as it does today.
- A plan with usage credits turned on may bill past its limit. Claude Code reports it (`overageEnabled`) only with a warning; the card then says so. Bardo does not turn it on or off.
- `ProviderFailure` carries the reason of a `LimitReached` failure since slice 3 (`LimitReason`: an API rate limit, API credits used up, a plan limit with its reset time when given, usage credits required). The API adapter reads `rate_limit_error` and status 429 as the rate limit, and `billing_error`, status 402 and a credit balance message as credits used up.
- Slice 3 (#549) settles:
  - **What may move.** Only a failure that is `LimitReached`, carries a reason and billed nothing moves to the other route: a plan limit or required usage credits to the key, used-up API credits to the plan. A rate limit, a lost answer and anything billed stay where they failed. A request moves at most once, and a job never moves back.
  - **Per job.** The route a job settled on (by a switch, or by the user's click) lasts until the job's run ends; it is kept for the thread that runs the job, so a text call a job makes from another thread starts on the first route. The click's choice and which route wrote a job are kept in memory for the session, not in the database: after a restart a retry starts on the first route.
  - **Before a switch to the key.** The request's own price estimate is checked against Claude's monthly budget, a missing rate and the video's cap; a video without a format of its own is held to the default format's cap. A refusal leaves the request on the plan's failure and says why the key was not used. The in-flight note of the call moves to the route that will be billed, so Costs records it under the right provider.
  - **Before a switch to the plan.** The Claude Code in use must pass its check (the session's answer, or a check made then); a check that fails leaves the API's failure.
  - **The failure a job shows.** A job stopped by one of these limits fails as *plan limit*, *usage credits required* or *API credits used up* rather than the general limit; the plan limit's reset time rides at the head of the failure's detail (`[resets <unix seconds>] `) and is not shown as text. **Use the API key for this job** shows a price only for jobs whose remaining calls Bardo knows before they run, and asks like any retry when a budget would be reached. **Try again after the reset** queues the job for one minute after the reset (at once when no reset time is known or it has passed).
  - **The limit shown.** The latest `rate_limit_event` of the session, from a run or a check, is what the card and Costs say, until its reset time passes. A check that failed on a plan limit counts as settled only while that limit holds; after its reset the next run checks again.
  - **Run ahead** (ADR-0058) is not built yet; its jobs will go through the same generator, so they follow the switches and stop the same way.

### Costs

- A plan run is recorded under the Claude plan with its tokens (input, output, cache) and its model, at US$ 0: the plan is paid by the month, so its runs do not count against the dollar budgets. The line also shows what the same tokens would cost on the API (Claude's rates in the rate table), labelled *API value*.
- `total_cost_usd` from Claude Code is not used: Anthropic documents it as a client-side estimate.
- A job that moved to the API key records that part under Claude, as today.

### Research

Planned: dossier and theme research (ADR-0037) on the plan with `--tools "WebSearch,WebFetch" --allowedTools "WebSearch,WebFetch"`, its limits counted from the run's tool calls, the pages read from the tool results. **Slice 4 (#550) decided against it: research on the web stays on the API key whatever the route.** No real plan run could be recorded for the slice, so the call rests on what Claude Code's own tools reference documents (checked 2026-12-14), which is enough to settle it:

- **A summary, not the page.** For most pages Claude does not see the page's text: it asks a question about it, and a separate model call (by default a subagent on the model the `haiku` alias names) reads the page and sends back an answer. The research's notes would then rest on a second model's reading that nothing in the run can check against the page, while the dossier (ADR-0055/0056) sorts each claim into fact, myth or fiction by its source, and a product sheet's claims are reviewed against the page they name (ADR-0037 §7).
- **Not the research's limits.** The API route sends `max_uses` and `max_content_tokens` with the tools, so a run cannot pass them and its ceiling holds. Claude Code has no per-run fetch limit and no page-size limit a run can be given; its only search cap (`CLAUDE_CODE_MAX_WEB_SEARCHES_PER_SESSION`, per turn in `-p` runs) counts WebSearch calls, and one call may run up to eight backend searches, so neither it nor counting tool calls bounds the searches; the most a page is read up to is Claude Code's own (about 48,000 characters by the subagent, 100,000 by WebFetch), not the research's 20,000 tokens. Ending the run when a count is reached would also end it before the model writes its notes, so a research that reaches its limits would be lost, not cut short.
- **Fetched by the program on the user's computer.** WebFetch is a tool of the Claude Code running on the user's computer (with a domain safety check of its own), not a server tool of the API: the addresses a model picked would be opened from there, unlike the API route, where the provider fetches them.

So, whatever the route and the switches say: a research is sent only with a saved Claude API key (the checked plan never stands in for it, `KeyOnlyResearch` in `crates/app`), research entry points ask for a saved key (`saved_key_state_for`), a research that fails on a limit offers no other route and is not moved by a switch, and a job that still has research to pay for is not offered *Use the Claude plan for this job* (the research would fail again on the used-up key). The **When the API credits run out, use the Claude plan** switch still moves such a job's text, as it moves any text request; its next research then fails on the key as before. With the plan first, the Claude plan card says *Research on the web still uses your Claude API key*, as a warning when no key can be used. The guide says the same. Reopen it if Claude Code gains limits a run can be given and a way to hand Claude a page's text, and a recorded plan run (#233) shows sources read back as the API route reads them.

### The seam

- The ports keep their signatures. `generate_until` and `research_until` take a key; on the plan route the app passes the plan's placeholder, as ADR-0028 §1 does: a checked plan counts as a saved Claude key wherever a feature asks whether one is saved, so missing-key checks, model menus and Ask Bardo work unchanged.
- A route-aware generator in `crates/app` holds both adapters, follows the route order and the switches, and is what the features get in place of the Claude generator. It returns the provider that answered with the text (`GeneratedText` and `ResearchNotes` gain the provider; a failure's billed use says it too), so the jobs record Costs under the right provider instead of a hard-coded `Provider::Claude`. Slice 2 moves those records to the returned provider.

## Screens

- **Settings › Keys and plans › Plans you sign in to › Claude plan**: where Claude Code was found, its version, *Signed in* or what to do, the latest plan limit, **Check**, and the help link. No sign-in or sign-out button: those are Claude Code's.
- **Settings › Who does the work › Claude route** (slice 2 put it under the Claude plan card; since #906 the routes stand together, and the plan's row links to them): which comes first, *API key* or *Claude plan*, and the two switches, **When the API credits run out, use the Claude plan** and **When the plan's limit is reached, use the API key** (both off). The plan options are disabled with their reason until a check passed.
- **Costs**: plan runs at US$ 0 with their *API value*, and the plan limit line.
- **Jobs**: a plan limit failure with its two actions; a used-up API balance offers the plan; a switched job says which route wrote it.
- The guide gets a page *Use your Claude plan*, in pt-BR and en-US, with numbered steps to install Claude Code and sign in, the API credits shortcut, and what Anthropic's terms say; the tour lights the card and the setting.

## Not in scope

- Any other way to reach a plan: Claude.ai tokens, the Agent SDK in-process, a browser session.
- Plans of other providers for text (Gemini, ChatGPT).
- A plan route for images, voice or video: Claude writes text only.
- Bardo for other people (#148): the route is for the user's own plan on their own computer; making Bardo available to others reopens this decision.

## Testing

- Adapter tests run a stand-in `claude` (a small test binary in the workspace) that replays recorded event streams: success, JSON answer, pictures, partial text, limit warning, limit refusal, expired sign-in, old version, research with its tool calls, a run that dies.
- No real plan runs per slice. What needs a signed-in plan went on the regression pass (#233, #239) as checks; new ones go in `e2e/qa/checks.toml`, and what needs a person's own plan in `e2e/qa/manual.toml` (`docs/spec/ai-qa.md`).

## Slices

In order; each depends on the one before.

1. **Find and check Claude Code.** `Provider::ClaudePlan`, the card with **Check** (find, version, `auth status`, one tiny run), the stand-in `claude` for tests, guide page and tour step. No route yet.
2. **Write text on the plan.** The plan-run adapter behind `TextGenerator`: prose, JSON, pictures, partial text, stop, failures, idle watch, two at a time; the route-aware generator and the provider it returns; the **Claude route** setting (which comes first, no switch yet); Costs at US$ 0 with *API value*. Research on the web stays on the API key until slice 4: with the plan first it still needs a key saved, and the plan's stand-in key is refused before anything is sent.
3. **Plan limits and the route switch.** The failure reasons in `ProviderFailure`, limit events kept and shown (card, Costs), the warning notice, the plan limit failure with **Use the API key for this job**, a used-up API balance with **Use the Claude plan for this job**, and the two switch settings; run ahead follows them.
4. **Research on the plan.** `WebResearcher` on the plan with WebSearch and WebFetch, limits counted, pages read back; or the recorded reason it stays on the API key. Done in #550 as the second: research stays on the API key (see *Research*).
