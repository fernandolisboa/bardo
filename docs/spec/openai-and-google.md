# OpenAI and Google spec

- Status: Proposed. Defaults chosen on 2026-12-13; each slice may revisit its own details before it starts, and reads the provider's pages again on its day.
- Date: 2026-12-13
- Parent issue: #560 (its body links it to the PRD, #4); this spec: #561
- Builds on: the Claude plan (ADR-0060, `docs/spec/claude-plan.md`: routes, the switch each way, plan runs at US$ 0), a provider plan without a key (ADR-0028), streamed answers (ADR-0031), a stopped job gives up its request (ADR-0034), web research behind a port (ADR-0037), generated music (ADR-0015), paid calls are sent once (ADR-0030), the clip model catalog with retired models (`ClipGenerator::models`, `retired`), costs and budgets, run ahead (ADR-0058), the regression pass on Windows CI (ADR-0059)
- Decision record: ADR-0061 (`docs/adr/0061-each-kind-of-ai-work-has-a-provider-the-user-chooses.md`)

## Goal

Bardo's text is written by Claude, its pictures are drawn by one Google model, and its narration, transcription and music come from ElevenLabs. OpenAI and Google both offer more than Bardo uses, and a user may already pay one of them: an OpenAI or Gemini key with credit, a ChatGPT plan, a Google AI plan.

This work lets the user choose, for each kind of AI work, **which provider does it**, among the ones that really offer it today, and lets OpenAI's text run on the user's **ChatGPT plan** the way OpenAI itself provides for. Every integration is an adapter behind the domain interface that already exists (`TextGenerator`, `WebResearcher`, `ImageGenerator`, `SpeechTranscriber`, `MusicGenerator`, `SpeechSynthesizer`). Nothing changes for a user who chooses nothing: Claude writes, Nano Banana 2 draws, ElevenLabs speaks.

## What the providers offer (read on 2026-12-13)

From the providers' own pages. Model ids and prices are what the pages showed that day.

### OpenAI

| Kind of work | What exists | Verdict |
| --- | --- | --- |
| Text | Responses API (`POST /v1/responses`). `gpt-6.3-astra` (US$ 8 / 40 per million tokens in / out), `gpt-6.2-sol` (2 / 10), `gpt-6.1-terra` (1 / 5), `gpt-6-luna` (0.10 / 0.50). Picture input, JSON by schema, streamed answers, reasoning effort. | **In.** |
| Web research | The `web_search` tool of the Responses API: allowed domains, the pages opened (`web_search_call` with `search` and, on reasoning models, `open_page` and `find_in_page`), citations, the full list of sources on request. One cap for all tool calls of a response (`max_tool_calls`). US$ 10 per 1,000 calls plus the tokens read. | **In**, if its slice shows the pages come back and the limits hold (as ADR-0037 asks). |
| Pictures | `gpt-image-2.6-sunburst` (detail) and `gpt-image-2.6-flare` (fast), through the Images API (`/v1/images/generations`, `/v1/images/edits` with several reference pictures). Free sizes (multiples of 16, sides up to 3840, ratio 1:3 to 3:1), quality `low` to `max`, PNG, JPEG or WebP. US$ 30 per million image tokens out. The organization may need *API Organization Verification* first. | **In.** |
| Video | The Sora models and the Videos API were **shut down on 2026-09-24**, with no replacement. | **Out**: nothing to call. |
| Narration | `gpt-4o-mini-tts`, `tts-1`, `tts-1-hd`: all three **shut down on 2027-01-06**; the replacement is a realtime voice model that the speech endpoint does not serve. No word timings in the answer. | **Out**: weeks of life left, and Bardo's captions need timings. |
| Speech to text | `gpt-transcribe` (US$ 0.0045 a minute). Word timings are documented only for `whisper-1`, which **shuts down on 2027-02-26**. | **Out**: Bardo needs each word's time. |
| Music | None. | **Out.** |
| A plan | *Sign in with ChatGPT* with **ChatGPT plan usage** (below). | **In**, for text. |

### Google

| Kind of work | What exists | Verdict |
| --- | --- | --- |
| Text | Gemini API. `gemini-4-carbon` (US$ 4 / 20), `gemini-4-neon` (3 / 15), `gemini-4-hydrogen` (1.50 / 7.50, has a free tier), `gemini-3.5-flash-lite` (0.30 / 2.50). Picture input, JSON by schema, streamed answers, thinking levels. On the Gemini key Bardo already saves. | **In.** |
| Web research | Grounding with Google Search (5,000 requests a month free across the models, then US$ 14 per 1,000) and URL context (billed as input tokens). | **In**, on the same condition as OpenAI's. |
| Pictures | Already used (`gemini-3.1-flash-image`, Nano Banana 2, about US$ 0.067 a 1K picture). New since: `gemini-nano-banana-3` (about US$ 0.034 a 1K picture), `gemini-nano-banana-2.1`, `gemini-3-pro-image` (Nano Banana Pro). Imagen is shut down. | **In**: the newer models join the choice. |
| Video | Already used (`gemini-omni-1.2-flash`). Veo is not in the Gemini API. | Nothing to add. |
| Narration | `gemini-3.8-flash-tts` and `gemini-3.8-flash-lite-tts` (Interactions API): 30 named voices and a larger library, style per turn, Portuguese among 100+ languages, voices designed from a description or replicated from a consent recording. WAV out. US$ 18 per million audio tokens from 2027-01-01 (9 until then). **No word timings.** | **In**, last, with timings taken from the transcriber below. Named voices only at first. |
| Speech to text | `gemini-transcribe-1`: word timings in verbatim mode, up to 8 hours a request, 93 languages. About US$ 0.0032 a minute. | **In.** |
| Music | `lyria-3.5`, songs of "a couple of minutes" at US$ 0.08 each, and `lyria-3-clip-preview`, 30 seconds at US$ 0.04. Instrumental and length are asked for in the prompt, not set; the answer carries the song's structure and lyrics as text; every track carries a SynthID watermark. | **In** for videos a track can cover, with Bardo fitting the length. |
| A plan | No route a desktop app like Bardo may use (below). The plan's monthly Cloud credits pay the key route. | **Out** as a route; the credits are explained in the guide. |

Left out on purpose, whatever the providers offer: realtime and live voice models (Bardo holds no conversation), embeddings, Google's decision and agent models (the decision engine is JEV alone; research stays behind `WebResearcher`), forced alignment (neither offers it; ElevenLabs keeps it).

## What OpenAI and Google allow for a plan (checked 2026-12-13)

### ChatGPT plan

- OpenAI's developer pages describe **ChatGPT plan usage** as an optional capability of *Sign in with ChatGPT*: the user signs in with OpenAI in the browser, and the app sends "eligible Responses API requests" billed to the user's plan. The quickstart says plan usage is open to "all open-source partners and selected private clients" and that "eligible ChatGPT Plus and Pro users" can use their plan in participating apps; the overview says its pages "explain ChatGPT plan usage for open-source and locally hosted apps" and sends paid or remotely hosted apps to an interest form.
- The flow those pages give an open-source app "needs neither a client secret nor a partner API key": OpenID Connect with PKCE on a loopback address (`http://127.0.0.1:<port>/auth/callback`, never `localhost`), a first sign-in with `client_id=dynamic_agent_client`, a host id the app chooses and keeps (`ext_agent_host_id`, one per computer, always the same) and the app's own name as `agent_name_hint`; OpenAI answers with a client id issued for that account. Scopes: `openid profile email` and, for plan usage, `offline_access resource.invoke chatgpt.tokens.use.direct`, with `resource=https://api.openai.com/v1`. The pages name no application or review before that first sign-in; that none is needed is what the flow implies, not a sentence of theirs.
- Requests go to `POST https://api.openai.com/v1/responses` with the access token, always with `store: false` and `stream: true`; `GET /v1/models` lists the models the account may use. The preview refuses these fields: `background`, `conversation`, `max_output_tokens`, `max_tool_calls`, `metadata`, `moderation`, `multi_agent`, `prompt`, `prompt_cache_retention`, `safety_identifier`, `temperature`, `top_logprobs`, `top_p`, `truncation`, `user`, and `previous_response_id` over HTTP; system-role message items (instructions go in `instructions`); and these tools: **image generation**, file search, code interpreter, computer use, hosted MCP. Text, pictures and files go in when the model takes them. Web search is "subject to model and account/workspace policy". Audio, the transcription API and the Files API are not served. The pages do not mention JSON by schema.
- The *Sign in with ChatGPT Terms* (effective 2026-11-04) ask of the app: its own name and no impersonation; tokens only from OpenAI's sign-in flow, kept locally and under the user's control; requests from the user's own computer, for the signed-in user only; **express consent before background use**; the plan used only for the connected app, never as general API access for other tools; no charge to the user for using their plan; no pooling or sharing between users; compliance with the applicable licence and OpenAI's usage policies. OpenAI may suspend an app's access.
- Limits and refusals, from the *Errors and recovery* page: `subscription_sharing_usage_limit_exceeded` (429) carries no reset time, and the page says not to assume the whole plan is empty (a limit of the app's own may apply) nor to infer a reset, and to point the user to ChatGPT's usage page; it can also arrive as `response.failed` after the answer began. `subscription_sharing_user_not_eligible` (403): the plan cannot be used by this user, do not retry. `subscription_sharing_unsupported_capability` (400): a field, tool or model the plan refuses. `subscription_sharing_usage_unavailable` and `subscription_sharing_user_unavailable` (503): try later. `subscription_sharing_invalid_user` (401) and a refused refresh: sign in again, only once the refusal is final. A request may also be refused before the stream with a bare 401, 403 (a region OpenAI does not serve, among others) or 503. A Plus plan's five-hour limit is shared by every app the user connected.
- **Bardo's reading**, not OpenAI's word: Bardo runs only on the user's computer, is free, and its source is public; the flow above is open to such an app without anyone's approval. Two things could make that wrong. The repository carries no open-source licence, and the pages do not say whether "open-source" asks for one. The capability is a preview and may change. So the route is opt-in, the OpenAI key always stays, the plan slice (7) starts only once the repository's owner has either given the source an open-source licence or has OpenAI's answer that none is needed, and the decision is reopened if Bardo is offered to other people (#148) or OpenAI's pages change.
- **Pictures on the plan: no.** Plan usage refuses the image generation tool. Codex can draw on a plan, but OpenAI documents that for its interactive sessions only and points batches to an API key; driving the user's Codex for pictures would rest on undocumented behaviour. OpenAI's pictures use the key.
- Why not the user's Codex for text, as Claude Code is used for Claude (ADR-0060): OpenAI offers apps a sign-in made for this, with its own terms; running `codex exec` signed in with ChatGPT is documented for the user's own scripts, and for automation OpenAI's page says an API key is the right default.

### Google AI plan

- Google runs a **pilot** ("fixed 30-day pilot", through 2027-01-09) that lets personal Google AI Ultra subscribers use `gemini-4-neon`, `gemini-4-carbon`, `gemini-4-hydrogen` and `gemini-3.5-flash-lite` in **seven listed coding agents**. Its page says that using unlisted apps, unofficial plugins or proxies is prohibited and "may result in permanent loss of access to this feature", gives no way for an app to apply, and excludes Pro and Plus plans. It serves no picture generation, speech, search grounding, file search or research agent.
- Plan subscribers also have the Antigravity command line. Its terms (Section 6) and FAQ **permit** running the unmodified program in headless mode and "calling it as a tool or subagent from another harness". They **forbid** using its entitlements or credentials (OAuth tokens) in other software, and "repurposing the Antigravity harness to act as a raw model proxy for an external agent loop or inference backend". A violation may suspend the user's Antigravity access, with an appeal, and does not touch the rest of the Google account.
- **Bardo's reading**, not Google's word: Bardo would run that program once per text request, with no tools, only to get the model's answer. That looks more like the *inference backend* the terms forbid than like the *tool or subagent* they permit, and Google's pages do not settle it. With Anthropic the matching use is named as allowed in a help article (ADR-0060); here the nearest sentence forbids. The pilot, the one way Google offers a plan to other apps, is closed to Bardo and to Pro and Plus subscribers.
- So **Bardo builds no Google plan route.** What a plan does give: Google AI Pro and Ultra include monthly Google Cloud credits (US$ 10, 40 or 100; the primary subscriber of a personal account claims them in AI Studio, and each grant lasts twelve months) that pay Gemini API requests made with a paid key. Saved as Bardo's Gemini key, that key spends them on everything Bardo asks of Google, with no code. The guide says so beside the key.
- The decision is reopened if Google opens its plan to apps like Bardo, or says that a use like Bardo's of the command line is permitted. The pages are read again after the pilot ends (a note on #560).

## Principles

- **The user chooses; the defaults stay.** Each kind of work has one choice naming its provider (and model, where there are several): a setting for text, research, pictures and transcription, the music step's own choice for music, the persona's voice for narration. Until the user changes it, it is what Bardo does today.
- **No provider takes over from another by itself.** A text provider that fails, is out of credit or lacks its key fails the job with its reason; Bardo does not send the request to another provider. Templates are tuned on one model, a paid request would be paid twice, and the user chose who writes. This holds for every kind of work: a job that cannot run with the chosen provider or model says why and offers the user another for that job, with its price; it never picks one. The only switch is between the two routes of the same provider (key and plan), and only as the user set it.
- **Either route first, each switch a separate yes.** For OpenAI's text the user chooses which route comes first (key or ChatGPT plan) and, separately, whether the other takes over in each direction. Both switches are off by default. Moving to the key spends money, so it never happens without that setting or a click on the failed job (as ADR-0060 §4).
- **A plan only the way its provider provides for.** Bardo signs in to the ChatGPT plan through OpenAI's own flow, keeps its tokens in Windows Credential Manager, and sends only its own requests. It never asks for a ChatGPT password, reads another program's sign-in, or lends the plan to another tool.
- **Same jobs, same rules.** The provider is behind the existing ports, so features and templates do not change: budgets, estimates, stop, one paid request sent once, provenance, review before use.
- **What was written says who wrote it.** The provider and model that answered travel back with every answer, to Costs and to the provenance the screens show.

## Vocabulary

Each slice adds its terms to `docs/CONTEXT.md` when it lands.

| Term | Meaning |
| --- | --- |
| **Text provider** | Who writes Bardo's text: Claude (the default), OpenAI or Google. One setting for all text tasks, with that provider's main and quick model. |
| **Research provider** | Who researches on the web: Claude (the default) or a provider its slice showed fit for it. A setting of its own; it is never changed by the text provider's. |
| **Picture model** | The model that draws, from the catalog of every picture provider with a saved key; a default in Settings and a choice per channel, as clip models have. |
| **OpenAI** | `Provider::OpenAi` (code `openai`): OpenAI's API with the user's key. |
| **ChatGPT plan** | `Provider::ChatGptPlan` (code `chatgpt-plan`): the user's ChatGPT Plus or Pro plan, reached through *Sign in with ChatGPT* (OpenAI names Plus and Pro as eligible). A provider without a key, under **Plans you sign in to**. |
| **OpenAI route** | How Bardo reaches OpenAI for text: the *API key* (the default) or the *ChatGPT plan*; the route that comes first, and the route switch each way (as the Claude route of ADR-0060). |
| **Transcription provider**, **Music provider**, **Narration provider** | ElevenLabs (the default) or Google, for each of the three: a setting, the music step's choice, and the provider of the persona's voice. |

## How it works

### Text by OpenAI and Google

- Two adapters in `crates/ai` implement `TextGenerator`:
  - **OpenAI**: the Responses API, streamed. Instructions go in `instructions`, pictures as image inputs before the prompt, `TextFormat::Json` as a strict JSON schema (the port already asks for every property required and no others, which is what strict mode accepts). `TextEffort` maps to the model's reasoning effort; `answer_tokens` sizes the room (`max_output_tokens`) as on Claude.
    Its slice (#565) found on 2026-12-13: OpenAI keeps no response (`store: false`), and the request asks for explicit prompt caching with no breakpoint, which OpenAI documents as no caching: since the GPT-5.6 models, implicit caching bills the tokens it writes at 1.25 times the input price, and Bardo's requests are seldom sent twice within the cache's life (as found for Claude on 2026-11-12). The quick model's lowest effort is `low`, the least that `gpt-6.2-sol` and `gpt-6.3-astra` take. A 429 for credit, spend or usage used up (`credit_balance_exhausted`, `*_spend_limit_exceeded`, `insufficient_quota`) is a limit never waited on; a rate limit, `slow_down` and a 503 `server_is_overloaded` are waited on as Claude's are. The models' rows are in `rates.toml` as comments until `Provider::OpenAi` exists (slice 6), which uncomments them.
  - **Google**: the Gemini API's streamed content generation, on `Provider::Gemini`'s key. System instruction, inline pictures, a JSON schema for `TextFormat::Json`, `TextEffort` as the thinking level.
- Both honour `Stop` as the Claude adapter does (ADR-0034): a request given up after it left fails as a lost answer, one never sent as `Unreachable`. Both read what was used for Costs: `TokenUsage` gains cached input tokens, which both providers price apart, and reasoning tokens count as output, as they are billed. Both are watched by the idle watch (`crates/ai/src/idle.rs`).
- Failures are the kinds `ProviderFailure` has today (a refused key, a refused request, a prompt too long, an answer cut short, unreachable, a lost answer), with the reasons the Claude plan's third slice adds (#549) to tell a rate limit from credit used up. Bardo adds no retry beyond what the Claude route has.
- Models. `TextModel::Main` and `TextModel::Quick` resolve per provider:

  | Provider | Main (default first) | Quick |
  | --- | --- | --- |
  | Claude | as today | as today |
  | OpenAI | `gpt-6.2-sol`, `gpt-6.3-astra` | `gpt-6-luna` |
  | Google | `gemini-4-neon`, `gemini-4-carbon` | `gemini-3.5-flash-lite` |

  The user picks the main model where there are two; on the ChatGPT plan the choice is narrowed to the models the account lists. A model a provider retires is mapped to its replacement at read time, as retired clip models are.
- **The seam.** The route-aware generator of the Claude plan (`crates/app`, #548) becomes the one place that decides who answers a text request: it holds every text adapter, reads the text provider setting, then that provider's route. It returns the provider and model that answered, as #548 already makes it do, so jobs record Costs under the right provider. Wherever a feature asks whether a Claude key is saved, it asks whether the **chosen** text provider can answer (its key saved, or its plan checked); the missing-key notices name that provider.
- **Templates.** Bardo's prompts and templates stay one set. What a provider writes with them is judged in the QA pass (below), not assumed. A template that a provider needs worded differently gets a variant in its own issue.

### Research by OpenAI and Google

- Two adapters implement `WebResearcher`. OpenAI's uses `web_search` with the request's allowed domains and asks for the sources list; Google's uses Google Search grounding and URL context. Each builds `ResearchNotes::pages` from what the provider reports it opened and cited.
- A provider is offered for research only if its slice shows, on recorded answers, both things ADR-0037 rests on:
  - **The pages come back**: which pages the run read and cites, so the review shows real sources.
  - **The limits hold**: `ResearchLimits` promises that a run cannot pass its searches, pages and page size, so its cost has a ceiling (`WebResearcher::ceiling`). The cap must be the provider's own, sent with the request: ending a run from Bardo's side would pay for an answer nobody gets. OpenAI offers one cap for all tool calls (`max_tool_calls`, searches and pages together) and a context size, not a page-size cap; the slice maps the limits onto them and prices the ceiling from that, or finds that it cannot. Google's caps are for its slice to find.
- A provider that fails either is not offered: the **Research** setting lists it as unavailable with the reason. Research is a setting of its own, Claude by default; choosing a text provider does not change it, and a research with no key for its provider is a missing-key notice, as today.
- The estimate shown before a research names the provider and uses its prices for searches and tokens.

### The ChatGPT plan

- **Sign in.** Settings › API keys › **Plans you sign in to** gets a **ChatGPT plan** card with **Sign in**. It works as the Higgsfield plan's does (`PlanSignIn`, ADR-0028 §3): the browser opens OpenAI's page, Bardo listens on the loopback address, the user signs in and consents there. The port changes for what OpenAI does differently: the client id is not registered first but issued in the answer to the first sign-in, the request carries a `nonce` and the host id, the callback path is fixed, and the ID token is verified (signature, issuer, audience, nonce) with the `state` and the granted scopes before anything is kept. A later sign-in uses the saved client id and refuses an answer for another one.
- **Working on its own.** Before the browser opens, the card says what Bardo will use the plan for and asks one thing: **Let Bardo use this plan while it works on its own**, off by default: the express consent OpenAI's terms ask for background use. A request is the user's own when it belongs to a job the user started or continued by hand since Bardo was opened. Everything else is Bardo on its own: the steps a run ahead takes after the one the user started, a job the queue picks up again after a restart, the background agent. Without the consent such a request is not sent on the plan: it fails before anything leaves, as *The ChatGPT plan may not be used while Bardo works on its own*, with **Allow it** and **Use the API key for this job**. That failure is not a plan limit and never moves the job to the key by a switch.
- **What Bardo keeps.** The host id (one per installation, in the settings), and per profile in Windows Credential Manager: the issued client id, the access token, the rotating refresh token, and the ID token OpenAI asks to be sent back at the next sign-in. They are split over as many credentials as Credential Manager's 2,560-byte limit needs. Never in the database, a settings export, a backup, a diagnostics file or a log. **Disconnect** revokes the refresh token at OpenAI and forgets them all.
- **Check.** After a sign-in and when Bardo starts, the card reads the granted scopes and lists the account's models (`GET /v1/models`), which writes nothing and uses none of the plan: *Connected* with the account's name, or the reason. **Check**, pressed by the user, also sends one tiny request (a one-word answer from the quick model), since OpenAI's page says only a finished answer proves the plan can be used.
- **A plan request** is the OpenAI text adapter with the plan's token and the preview's rules: `store: false`, `stream: true`, history sent whole, none of the refused fields. So on the plan the answer's room cannot be set (`max_output_tokens` is refused): a long answer is only as long as the model's own limit allows, and one cut short fails as it does on the key. JSON by schema is not mentioned for the plan: the slice confirms it on a recorded answer, and if the plan refuses it, JSON requests go to the key under the same rules as a plan limit (the switch if it is on, the offer on the failed job otherwise).
- **Tokens.** Bardo refreshes the access token before it ends, one refresh at a time across its processes, and replaces the whole set at once. A refresh that OpenAI refuses for good (revoked, reused, expired) forgets the tokens and turns the card to *Sign in again*; a network failure keeps them.
- **Refusals.**

  | OpenAI answers | Bardo |
  | --- | --- |
  | `subscription_sharing_usage_limit_exceeded`, before any text | A **plan limit** without a reset time: *The ChatGPT plan refused this for its usage limit*, a link to ChatGPT's usage page, **Use the API key for this job** (with its price) and **Try again**. Bardo names no reset and does not say the plan is empty. |
  | The same, after text began | A lost answer (ADR-0034): recorded with what the stream counted, never sent again on either route. |
  | `subscription_sharing_user_not_eligible` | The card and the job say the plan cannot be used by this account; no retry, no new sign-in. |
  | `subscription_sharing_unsupported_capability` | The job fails naming the field, tool or model; never sent again unchanged. |
  | `subscription_sharing_usage_unavailable`, `subscription_sharing_user_unavailable`, a bare 503 | Unreachable, with the retries the key route has. |
  | `subscription_sharing_invalid_user`, a bare 401, a refused scope | One refresh, then *Sign in again* on the card; the job fails as a missing sign-in. |
  | A bare 403 | Not allowed, with OpenAI's reason when it gives one (a region it does not serve, for one). |

- **Route and switches**, as the Claude route: Settings › AI › **OpenAI route** names which comes first, and has **When the API credits run out, use the ChatGPT plan** and **When the plan's limit is reached, use the API key**, both off. A switch is for the request that was refused before anything was written and for the rest of that job; the next job starts on the first route again. Moving to the key passes the usual estimate and budget check first. Run ahead follows the switches as set and stops otherwise. The plan limit reason of #549 carries a reset time for Claude and none here.
- **Research is not run on the plan** while the preview refuses `max_tool_calls`: without the provider's own cap the limits of a research cannot hold. Research by OpenAI uses the key whatever the OpenAI route says; the setting and the estimate shown before each research say so, with the price, and that estimate is the user's yes.
- **Costs.** A plan request is recorded under the ChatGPT plan with its tokens and model at US$ 0, with its value at API rates beside it, as Claude plan runs are.

### Pictures

- `ImageGenerator` gains what `ClipGenerator` has: `provider()`, `models()` (the default first) and `retired()`; `ImageRequest` gains the model to draw with, as `ClipRequest` has. The app holds one generator per picture provider.
- **Catalog.** Google: Nano Banana 2 (`gemini-3.1-flash-image`, the default, as today), Nano Banana 3 (`gemini-nano-banana-3`), Nano Banana Pro (`gemini-3-pro-image`). OpenAI: GPT Image 2.6 Sunburst and Flare, each at a quality the catalog fixes per entry (a *standard* and a *fine* entry rather than six levels). Each entry has its price row in `rates.toml` and says how many reference pictures it takes.
- **OpenAI adapter.** A request without references goes to `/v1/images/generations`, one with references (a cast member's portrait, a product photo, a style board) to `/v1/images/edits` with the pictures in the order the prompt numbers them. The size is the closest allowed size to the frame's shape (multiples of 16); Bardo fits the result to the frame as it does today. Usage is read from the answer's tokens. A refusal by moderation is a failure that names it; an organization that is not verified is a missing-key failure with the step to take.
- **Choice.** Settings › AI › **Picture model** sets the default; a channel may set its own, as it does for clips. Every picture job (scenes, portraits, product shots, thumbnails, backdrops) draws with the model in force and records it. A feature that depends on a model's behaviour (the reference shots of ADR-0029, the product in use of ADR-0042) lists the models it accepts. When the model in force is not among them the job does not start: it says which models the feature accepts and offers to draw with one of them for this job, with its price. Bardo never draws with a model the user did not choose or accept.
- No route switch and no plan for pictures.

### Speech to text and music by Google

- `SpeechTranscriber`, `SpeechSynthesizer` and `SpeechAligner` gain `provider()`, as `MusicGenerator` has, so the app picks the adapter of the chosen provider and Costs records under it.
- **Transcription.** An adapter implements `SpeechTranscriber` with `gemini-transcribe-1` in verbatim mode, giving each word with its time, on the Gemini key. Settings › AI › **Transcription** chooses ElevenLabs (default) or Google. Captures, the footage map and the checks that read speech use the chosen one.
- **Music.** An adapter in `crates/ai` implements `MusicGenerator` with `lyria-3.5`: it asks for an instrumental track of the request's length and returns the audio with the structure text Lyria sends. The rest is the app's, with the media crate:
  - **Length.** ADR-0015 wants the track as long as the narration; Lyria takes a length from the prompt and makes songs of a couple of minutes. So Lyria is offered at the music step only for a narration no longer than a length its slice sets from recorded answers (three minutes to start with: every Short, no Long); above it the choice is shown disabled with that reason. A track that arrives longer than the narration is cut at its end with a fade; one shorter by more than a few seconds goes to review marked *shorter than the video*, and the user decides.
  - **Instrumental.** Lyria's answer always carries structure text; sung lines in it mean vocals. Such a track is already paid for, so it is not thrown away: it goes to review marked *may have vocals*, and cannot be chosen until the user has listened to it.
  - **Rights.** ADR-0015 rests on the provider's licence for monetized videos. The slice reads Google's terms for Lyria's output on its day; if they do not allow that use, Lyria is not offered and the slice says why.
  - The music step's provider choice sits beside **Generate**, with each provider's price. A track is priced per track, a new meter in `rates.toml`. Tracks carry Google's SynthID watermark; the review says so.

### Narration by Google

- `VoiceRef::PROVIDERS` gains `Provider::Gemini`: a persona's voice may be one of Gemini's named voices. `VoiceLibrary` for Google lists them; the voice preview plays the provider's sample or a paid sample as today.
- Three pieces, composed in `crates/app` as the `SpeechSynthesizer` for Google voices (the adapters crate has neither ffmpeg nor a second adapter to call):
  1. a speech adapter in `crates/ai` reads the text with `gemini-3.8-flash-tts`, the persona's voice and its presets (as the style line), and returns WAV;
  2. the media crate turns it into the MP3 the port returns;
  3. the Google transcriber hears that audio, and the app builds the `Alignment` from it.
- **Timings.** `Alignment` times each character; a transcriber times each word. The heard words are matched to the words of the text read, each matched word's time is spread evenly over its characters, and spaces and punctuation take the gaps between words. Numbers, abbreviations and names are heard differently than written, so the match tolerates what the capture's speech check already tolerates (its score of heard against script); an unmatched stretch takes its time from the matched words around it. A part whose score falls below the limit fails with what both calls used recorded as billed, and is not read again by itself.
- **What changes in the port.** `Speech` reports what was used as `Metered` (ElevenLabs counts characters; Google counts text tokens in and audio tokens out, and the transcription's audio), in place of `billed_characters`. The longest text of one request (`max_chars`) is set by the slice from Google's limits; the text before and after a part is not sent, since Gemini has no field for it, so parts are cut at paragraph ends where they can be.
- The narration provider is the provider of the persona's voice; there is no separate setting. The estimate shown before a narration counts both calls. Cloned voices, voice changing and isolation stay with ElevenLabs. Voices designed or replicated at Google are not in this work.
- This slice is the last: it is the largest, and Bardo's narration works without it.

### Costs, keys and privacy

- `Provider::OpenAi` has a key (Settings › API keys, with its step-by-step setup screen and a key check on `GET /v1/models`), rates and a budget. A new provider is a card in Settings and in a project's keys, a line in backups and settings files, and texts in both languages: it arrives with the slice that draws them (6), not with the adapters. `Provider::ChatGptPlan` has neither key nor rates and no dollar budget, like the Claude plan.
- `rates.toml` gains a row for every model above, each with the date it was read. Google's text, transcription, speech and music are billed under `Provider::Gemini`.
- The privacy policy gains OpenAI as a recipient of what the user sends it (text, pictures), and Google's new uses (text, speech, audio); each slice that first sends a new kind of data to a provider bumps the policy version.
- An OpenAI key and the ChatGPT plan's tokens are secrets like the others: Credential Manager, last four characters on screen at most, redacted from diagnostics.

## Screens

- **Settings › API keys**: an **OpenAI** key card; under **Plans you sign in to**, the **ChatGPT plan** card (sign in, the background-use consent, *Connected* or the reason, **Check**, **Disconnect**). The Gemini card's help says what the key now pays for and how a Google AI plan's credits reach it.
- **Settings › AI**: **Text** (provider, main model), **Research** (its own provider), **OpenAI route** (first route and the two switches, disabled with their reason until the plan is connected), **Picture model**, **Transcription**. Each choice shows only providers that can answer, and says what is missing for the others.
- **Channel**: picture model, beside the clip model.
- **Music step**: provider beside **Generate**.
- **Narrators**: Google's voices in the voice picker, grouped by provider.
- **Costs**: the new providers; plan requests at US$ 0 with their *API value*.
- **Jobs**: a plan limit with its two actions; a used-up key offering the plan; which provider and route wrote the answer.
- The guide gets a page *Choose who does the AI work* and a page *Use your ChatGPT plan*, in pt-BR and en-US, with numbered steps for the OpenAI key and the plan sign-in, what each provider is used for, the Google AI plan credits, and what the providers' terms say; the tours light the new cards and settings. Every screen works in every interface style and theme.

## Not in scope

- Video, narration, transcription or music from OpenAI; a Google plan route; pictures or research on a plan (reasons above).
- A provider taking over from another by itself.
- Choosing a provider per task or per video (one text provider for all text; a channel's picture model is the only narrower choice). A later issue may add it where a need shows.
- Voices designed or cloned at Google; realtime voice; embeddings; Google's or OpenAI's research agents.
- The decision engine: JEV only.
- Bardo for other people (#148): reopens the ChatGPT plan decision.

## Testing

- Adapter tests replay recorded answers through the existing transport fixtures (`.http` files): for each new adapter a success, a JSON answer, pictures in, a streamed answer stopped half-way, each failure reason, a moderation refusal. The ChatGPT sign-in is tested against a stand-in authorization server on the loopback address, with the refresh and each refusal.
- No real key or plan per slice. What needs a real OpenAI key or a ChatGPT plan goes to the QA pass.
- **The QA pass (ADR-0059, `docs/spec/ai-qa.md`) covers the new providers**; that spec's *Providers added after the audit* section says how:
  - every new call kind gets a cassette, written from its slice's fixtures and captured by the capture run;
  - the capture run gains an OpenAI key and the new Google calls, about US$ 4 to 7 more;
  - journeys run each choice (text by each provider, a picture by each provider, transcription, music and narration by Google) on recordings;
  - *live-judgment* checks ask of each text provider what they ask of Claude on the tasks a video is built on (script, scene plan, dossier check), since the templates were tuned on Claude;
  - the ChatGPT plan's sign-in on OpenAI's page and a real plan request are on the manual remainder (one short session), and its tokens' shapes join the secret gate.
- Each slice writes its fixtures as slices do today. Where the QA pass's cassette format (#530) and check catalog (#531) are already on `main`, the slice also adds its cassettes and checks there; where they are not, slice 12 does it for the slices before it.

## Slices

Filed as sub-issues of #560 once this spec is accepted. They run after the Claude plan slices (#547 to #550) and before the QA pass. Slices marked *(no screen)* change no screen, text or setting, so they may run beside interface work; among themselves, and for the others, the order below holds.

1. **OpenAI text adapter** *(no screen)*. `TextGenerator` over the Responses API in `crates/ai`: prose, JSON, pictures, streaming, stop, failures, usage with cached tokens. Takes a key; `Provider::OpenAi` arrives with slice 6.
2. **Gemini text adapter** *(no screen)*. `TextGenerator` over the Gemini API on the Gemini key; rates.
3. **Research adapters** *(no screen)*. `WebResearcher` for OpenAI and for Google: pages read back, limits mapped onto the provider's own caps and the ceiling priced; or the recorded reason a provider is not offered.
4. **Picture models** *(no screen)*. `ImageGenerator::provider`, `models`, `retired` and the request's model, with the one existing model wired through unchanged; the OpenAI pictures adapter; Google's newer models in the catalog; rates.
5. **Google transcription and music adapters** *(no screen)*. `provider()` on the speech ports; `SpeechTranscriber` with Gemini Transcribe; `MusicGenerator` with Lyria (the request and the answer only; the fit is slice 10's); Google's terms for Lyria's output read.
6. **The OpenAI key and the text provider choice.** `Provider::OpenAi` with its rates and budget; the key card with setup steps and check; Settings › AI › Text and Research; the generator that decides who answers; missing-key checks by chosen provider; Costs and provenance by provider; privacy policy; guide page and tour. Needs 1 to 3 and #548.
7. **The ChatGPT plan: sign in and check.** `Provider::ChatGptPlan`, the card, the sign-in with the issued client, tokens in Credential Manager, refresh, the consent to work on its own, the checks, disconnect with revocation; guide page and tour. Needs 6 and #547, and the licence question under *What OpenAI and Google allow* settled.
8. **Text on the ChatGPT plan, the route and its switches.** Plan requests, the refusals table, the plan limit failure and its actions, the OpenAI route setting with both switches, requests Bardo may not send on its own, run ahead, Costs at US$ 0 with *API value*. Needs 7 and #549.
9. **Picture model choice.** Settings default and channel choice, every picture job on the model in force, the accepted-models offer, guide and tour. Needs 4 and 6.
10. **Transcription and music by Google in the app.** The Transcription setting; the music step's provider with the length it is offered for, the fit, the review marks, the per-track price; guide. Needs 5.
11. **Narration by Google.** Google voices for a persona, the speech adapter, the composed synthesizer with timings from the transcriber, `Speech`'s usage, estimate and Costs, guide. Needs 10.
12. **QA coverage.** The cassettes, capture rows, journeys, *live-judgment* checks, manual items and secret-gate shapes above, added to the QA tickets they belong to (#530, #531, #535, #538, #540, #543); done when the pass can run every new choice.
