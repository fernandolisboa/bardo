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
| Web research | The `web_search` tool of the Responses API: allowed domains, the pages opened (`web_search_call` with `search`, `open_page`, `find_in_page`), citations, the full list of sources on request. US$ 10 per 1,000 calls plus the tokens read. | **In**, if the recorded answers give the pages back (as ADR-0037 asks). |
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
| Narration | `gemini-3.8-flash-tts` and `gemini-3.8-flash-lite-tts` (Interactions API): 30 named voices and a larger library, style per turn, Portuguese among 100+ languages, voices designed from a description or replicated from a consent recording. WAV out. US$ 9 per million audio tokens through 2026. **No word timings.** | **In**, last, with timings taken from the transcriber below. Named voices only at first. |
| Speech to text | `gemini-transcribe-1`: word timings in verbatim mode, up to 8 hours a request, 93 languages. About US$ 0.0032 a minute. | **In.** |
| Music | `lyria-3.5`, full songs at US$ 0.08 each, and `lyria-3-clip-preview`, 30 seconds at US$ 0.04. Instrumental and length are asked for in the prompt, not set; every track carries a SynthID watermark. | **In**, with Bardo fitting the length. |
| A plan | No route a desktop app like Bardo may use (below). The plan's monthly Cloud credits pay the key route. | **Out** as a route; the credits are explained in the guide. |

Left out on purpose, whatever the providers offer: realtime and live voice models (Bardo holds no conversation), embeddings, Google's decision and agent models (the decision engine is JEV alone; research stays behind `WebResearcher`), forced alignment (neither offers it; ElevenLabs keeps it).

## What OpenAI and Google allow for a plan (checked 2026-12-13)

### ChatGPT plan

- OpenAI's developer pages describe **ChatGPT plan usage** as an optional capability of *Sign in with ChatGPT* "for open-source and locally hosted apps": the user signs in with OpenAI in the browser, and the app sends "eligible Responses API requests" billed to the user's plan. Paid or remotely hosted apps are sent to an interest form instead. Eligible users are ChatGPT Plus and Pro subscribers.
- The flow for such an app needs no approval step, client secret or partner key: OpenID Connect with PKCE on a loopback address (`http://127.0.0.1:<port>/auth/callback`, never `localhost`), a first sign-in with `client_id=dynamic_agent_client`, a host id the app chooses and keeps (`ext_agent_host_id`), and the app's own name as `agent_name_hint`; OpenAI answers with a client id issued for that account. Scopes: `openid profile email` and, for plan usage, `offline_access resource.invoke chatgpt.tokens.use.direct`, with `resource=https://api.openai.com/v1`.
- Requests go to `POST https://api.openai.com/v1/responses` with the access token, always with `store: false` and `stream: true`. The preview refuses some fields (`max_output_tokens`, `temperature`, `metadata`, `previous_response_id` among them) and some tools: **image generation**, file search, code interpreter, hosted MCP. Text, pictures and files go in when the model takes them. Web search is "subject to model and account/workspace policy". Audio, the transcription API and the Files API are not served.
- The *Sign in with ChatGPT Terms* (effective 2026-11-04) ask of the app: its own name and no impersonation; tokens only from OpenAI's sign-in flow, kept locally and under the user's control; requests from the user's own computer, for the signed-in user only; **express consent before background use**; the plan used only for the connected app, never as general API access for other tools; no charge to the user for using their plan; no pooling or sharing between users. OpenAI may suspend an app's access.
- A used-up plan answers `subscription_sharing_usage_limit_exceeded` (429), with no reset time: OpenAI's page says to pause, point the user to ChatGPT's usage page, and not to infer a reset. A plan that cannot be used answers `subscription_sharing_user_not_eligible` (403).
- **Bardo's reading**, not OpenAI's word: Bardo runs only on the user's computer, is free, and its source is public; that is the locally hosted case the pages open without an approval step. Its repository carries no open-source licence, and the pages do not say whether "open-source" asks for one; the capability is a preview and may change. So the route is opt-in, the OpenAI key always stays, and the decision is reopened if Bardo is offered to other people (#148) or OpenAI's pages change.
- **Pictures on the plan: no.** Plan usage refuses the image generation tool. Codex can draw on a plan, but OpenAI documents that for its interactive sessions only and points batches to an API key; driving the user's Codex for pictures would rest on undocumented behaviour. OpenAI's pictures use the key.
- Why not the user's Codex for text, as Claude Code is used for Claude (ADR-0060): OpenAI offers apps a sign-in made for this, with its own terms; running `codex exec` signed in with ChatGPT is documented for the user's own scripts, and for automation OpenAI's page says an API key is the right default.

### Google AI plan

- Google runs a **pilot** (2026-12-09 to 2027-01-09) that lets personal Google AI Ultra subscribers use Gemini 4 in **seven listed coding agents**. Its page says that using unlisted apps, unofficial plugins or proxies is prohibited and "may result in permanent loss of access to this feature", gives no way for an app to apply, and excludes Pro and Plus plans. It serves no picture generation, speech or search grounding.
- The Antigravity command line (which replaced Gemini CLI for plan subscribers on 2026-06-18) may be run unmodified in headless mode, but its terms (Section 6) and FAQ forbid using its sign-in in other software and repurposing it "as a raw model proxy for an external agent loop" or inference backend. Writing Bardo's scripts through it is that use. A violation may suspend the user's Antigravity access.
- So **Bardo builds no Google plan route.** What a plan does give: Google AI Pro and Ultra include monthly Google Cloud credits (US$ 10, 40 or 100) that the subscriber claims in AI Studio and that pay Gemini API requests made with a paid key. Saved as Bardo's Gemini key, that key spends them on everything Bardo asks of Google, with no code. The guide says so beside the key.
- The decision is reopened if Google opens its plan to apps like Bardo. The page is read again after the pilot ends (a note on #560).

## Principles

- **The user chooses; the defaults stay.** Each kind of work has one setting naming its provider (and model, where there are several). Until the user changes it, it is what Bardo does today.
- **No provider takes over from another by itself.** A text provider that fails, is out of credit or lacks its key fails the job with its reason; Bardo does not send the request to another provider. Templates are tuned on one model, a paid request would be paid twice, and the user chose who writes. The only switch is between the two routes of the same provider (key and plan), and only as the user set it.
- **Either route first, each switch a separate yes.** For OpenAI's text the user chooses which route comes first (key or ChatGPT plan) and, separately, whether the other takes over in each direction. Both switches are off by default. Moving to the key spends money, so it never happens without that setting or a click on the failed job (as ADR-0060 §4).
- **A plan only the way its provider provides for.** Bardo signs in to the ChatGPT plan through OpenAI's own flow, keeps its tokens in Windows Credential Manager, and sends only its own requests. It never asks for a ChatGPT password, reads another program's sign-in, or lends the plan to another tool.
- **Same jobs, same rules.** The provider is behind the existing ports, so features and templates do not change: budgets, estimates, stop, one paid request sent once, provenance, review before use.
- **What was written says who wrote it.** The provider and model that answered travel back with every answer, to Costs and to the provenance the screens show.

## Vocabulary

Each slice adds its terms to `docs/CONTEXT.md` when it lands.

| Term | Meaning |
| --- | --- |
| **Text provider** | Who writes Bardo's text: Claude (the default), OpenAI or Google. One setting for all text tasks, with that provider's main and quick model. |
| **Research provider** | Who researches on the web. Follows the text provider unless the user sets it apart, or its slice found that provider cannot give its pages back. |
| **Picture model** | The model that draws, from the catalog of every picture provider with a saved key; a default in Settings and a choice per channel, as clip models have. |
| **OpenAI** | `Provider::OpenAi` (code `openai`): OpenAI's API with the user's key. |
| **ChatGPT plan** | `Provider::ChatGptPlan` (code `chatgpt-plan`): the user's ChatGPT Plus or Pro plan, reached through *Sign in with ChatGPT*. A provider without a key, under **Plans you sign in to**. |
| **OpenAI route** | How Bardo reaches OpenAI for text: the *API key* (the default) or the *ChatGPT plan*; the route that comes first, and the route switch each way (as the Claude route of ADR-0060). |
| **Transcription provider**, **Music provider**, **Narration provider** | ElevenLabs (the default) or Google, for each of the three. |

## How it works

### Text by OpenAI and Google

- Two adapters in `crates/ai` implement `TextGenerator`:
  - **OpenAI**: the Responses API, streamed. Instructions go in `instructions`, pictures as image inputs before the prompt, `TextFormat::Json` as a strict JSON schema (the port already asks for every property required and no others, which is what strict mode accepts). `TextEffort` maps to the model's reasoning effort; `answer_tokens` sizes the room as on Claude.
  - **Google**: the Gemini API's streamed content generation, on `Provider::Gemini`'s key. System instruction, inline pictures, a JSON schema for `TextFormat::Json`, `TextEffort` as the thinking level.
- Both honour `Stop` as the Claude adapter does (ADR-0034): a request given up after it left fails as a lost answer, one never sent as `Unreachable`. Both read what was used (input, output, cached and reasoning tokens) for Costs, and are watched by the idle watch (`crates/ai/src/idle.rs`).
- Failures use the reasons the Claude plan's third slice adds to `ProviderFailure` (#549): a rate limit, credit used up, a missing or refused key, a model the key cannot use, a prompt too long, an answer cut short. Bardo adds no retry beyond what the Claude route has.
- Models. `TextModel::Main` and `TextModel::Quick` resolve per provider:

  | Provider | Main (default first) | Quick |
  | --- | --- | --- |
  | Claude | as today | as today |
  | OpenAI | `gpt-6.2-sol`, `gpt-6.3-astra` | `gpt-6-luna` |
  | Google | `gemini-4-neon`, `gemini-4-carbon` | `gemini-3.5-flash-lite` |

  The user picks the main model where there are two. A model a provider retires is mapped to its replacement at read time, as retired clip models are.
- **The seam.** The route-aware generator of the Claude plan (`crates/app`, #548) becomes the one place that decides who answers a text request: it holds every text adapter, reads the text provider setting, then that provider's route. It returns the provider and model that answered, as #548 already makes it do, so jobs record Costs under the right provider. Wherever a feature asks whether a Claude key is saved, it asks whether the **chosen** text provider can answer (its key saved, or its plan checked); the missing-key notices name that provider.
- **Templates.** Bardo's prompts and templates stay one set. What a provider writes with them is judged in the QA pass (below), not assumed. A template that a provider needs worded differently gets a variant in its own issue.

### Research by OpenAI and Google

- Two adapters implement `WebResearcher`. OpenAI's uses `web_search` with the request's allowed domains and asks for the sources list; Google's uses Google Search grounding and URL context. Each counts searches and pages against the research's limits, ends the run at a limit, and builds `ResearchNotes::pages` from what the provider reports it opened and cited.
- ADR-0037's rule holds: research is reviewed before use, and its pages must be real. If a provider's recorded answers cannot give back which pages it read, that provider is not offered for research and the setting says *Research stays with Claude*; that is the slice's call, written in its PR.
- The estimate shown before a research uses that provider's prices for searches and tokens.

### The ChatGPT plan

- **Sign in.** Settings › API keys › **Plans you sign in to** gets a **ChatGPT plan** card with **Sign in**. Bardo opens OpenAI's page in the browser and listens on the loopback address, as it does for networks (`BrowserSignIn`); the user signs in and consents there. Before the browser opens, the card says what Bardo will use the plan for and asks one thing: **Let Bardo use this plan while it works on its own** (run ahead, the background agent, queued jobs), off by default, which is the express consent OpenAI's terms ask for background use. Without it, plan requests are sent only for jobs the user started in that session.
- **What Bardo keeps.** The host id, the issued client id, the access token, the rotating refresh token and the ID token, in Windows Credential Manager, per profile. Never in the database, a settings export, a backup, a diagnostics file or a log. **Disconnect** forgets them.
- **Check.** After a sign-in, and when Bardo starts, the card makes one tiny request on the plan (a one-word answer from the quick model). It shows *Connected* with the account's name, or the reason: not eligible, consent missing the plan scope (with **Sign in again**), unreachable.
- **A plan request** is the OpenAI text adapter with the plan's token and the preview's rules: `store: false`, `stream: true`, history sent whole, none of the refused fields. A request the preview refuses for a capability (`subscription_sharing_unsupported_capability`) fails naming the capability; it is not sent again unchanged.
- **Tokens.** Bardo refreshes the access token before it ends and replaces the whole set at once. A refresh that OpenAI refuses for good (revoked, reused, expired) forgets the tokens and turns the card to *Sign in again*; a network failure keeps them.
- **Limits.** `subscription_sharing_usage_limit_exceeded` is a **plan limit** without a reset time: the job fails saying the plan's usage is used up for now, with a link to ChatGPT's usage page, and offers **Use the API key for this job** (with its price) and **Try again**. Bardo does not guess a reset.
- **Route and switches**, as the Claude route: Settings › AI › **OpenAI route** names which comes first, and has **When the API credits run out, use the ChatGPT plan** and **When the plan's limit is reached, use the API key**, both off. A switch is for the request that was refused before anything was written and for the rest of that job; the next job starts on the first route again. Moving to the key passes the usual estimate and budget check first. Run ahead follows the switches as set and stops otherwise.
- **Research on the plan** is tried by the plan slice with `web_search`; where the plan refuses it, research uses the OpenAI key and the card says so.
- **Costs.** A plan request is recorded under the ChatGPT plan with its tokens and model at US$ 0, with its value at API rates beside it, as Claude plan runs are.

### Pictures

- `ImageGenerator` gains what `ClipGenerator` has: `provider()`, `models()` (the default first) and `retired()`. The app holds one generator per picture provider.
- **Catalog.** Google: Nano Banana 2 (`gemini-3.1-flash-image`, the default, as today), Nano Banana 3 (`gemini-nano-banana-3`), Nano Banana Pro (`gemini-3-pro-image`). OpenAI: GPT Image 2.6 Sunburst and Flare, each at a quality the catalog fixes per entry (a *standard* and a *fine* entry rather than six levels). Each entry has its price row in `rates.toml` and says how many reference pictures it takes.
- **OpenAI adapter.** A request without references goes to `/v1/images/generations`, one with references (a cast member's portrait, a product photo, a style board) to `/v1/images/edits` with the pictures in the order the prompt numbers them. The size is the closest allowed size to the frame's shape (multiples of 16); Bardo fits the result to the frame as it does today. Usage is read from the answer's tokens. A refusal by moderation is a failure that names it; an organization that is not verified is a missing-key failure with the step to take.
- **Choice.** Settings › AI › **Picture model** sets the default; a channel may set its own, as it does for clips. Every picture job (scenes, portraits, product shots, thumbnails, backdrops) draws with the model in force and records it. A feature that depends on a model's behaviour (the reference shots of ADR-0029, the product in use of ADR-0042) lists the models it accepts and says so when the chosen one is not among them, falling back to the default with a notice.
- No route switch and no plan for pictures.

### Speech to text and music by Google

- **Transcription.** An adapter implements `SpeechTranscriber` with `gemini-transcribe-1` in verbatim mode, giving each word with its time, on the Gemini key. Settings › AI › **Transcription** chooses ElevenLabs (default) or Google. Captures, the footage map and the checks that read speech use the chosen one.
- **Music.** An adapter implements `MusicGenerator` with `lyria-3.5`. ADR-0015 holds: the track is instrumental (said in the request, and a track that comes back with lyrics text is refused before review) and as long as the narration. Lyria takes its length from the prompt and does not promise it, so the adapter asks for the length and Bardo fits what arrives: a longer track is cut at the narration's end with a fade; a track shorter than the narration by more than a few seconds is shown as *shorter than the video* in review, and the user decides. The music step's provider choice sits beside **Generate**, with each provider's price. Tracks carry Google's SynthID watermark; the review says so.

### Narration by Google

- `VoiceRef::PROVIDERS` gains `Provider::Gemini`: a persona's voice may be one of Gemini's named voices. `VoiceLibrary` for Google lists them; the voice preview plays the provider's sample or a paid sample as today.
- An adapter implements `SpeechSynthesizer` with `gemini-3.8-flash-tts`: it reads the text with the persona's voice and presets (style as the speech's style line), turns the WAV into the MP3 the port returns with the bundled ffmpeg, and builds the `Alignment` by transcribing its own audio with `gemini-transcribe-1` and matching the heard words to the text it read. A read whose words cannot be matched to the text (a skipped or added word) fails the part, as a failed read does today; both calls are in the estimate and in Costs.
- The narration provider is the provider of the persona's voice; there is no separate setting. Cloned voices, voice changing and isolation stay with ElevenLabs. Voices designed or replicated at Google are not in this work.
- This slice is the last: it is the largest, and Bardo's narration works without it.

### Costs, keys and privacy

- `Provider::OpenAi` has a key (Settings › API keys, with its step-by-step setup screen and a key check on `GET /v1/models`), rates and a budget. `Provider::ChatGptPlan` has neither key nor rates and no dollar budget, like the Claude plan.
- `rates.toml` gains a row for every model above, each with the date it was read. Google's text, transcription, speech and music are billed under `Provider::Gemini`.
- The privacy policy gains OpenAI as a recipient of what the user sends it (text, pictures), and Google's new uses (text, speech, audio); each slice that first sends a new kind of data to a provider bumps the policy version.
- An OpenAI key and the ChatGPT plan's tokens are secrets like the others: Credential Manager, last four characters on screen at most, redacted from diagnostics.

## Screens

- **Settings › API keys**: an **OpenAI** key card; under **Plans you sign in to**, the **ChatGPT plan** card (sign in, the background-use consent, *Connected* or the reason, **Check**, **Disconnect**). The Gemini card's help says what the key now pays for and how a Google AI plan's credits reach it.
- **Settings › AI**: **Text** (provider, main model), **Research** (follows text, or its own), **OpenAI route** (first route and the two switches, disabled with their reason until the plan is connected), **Picture model**, **Transcription**. Each choice shows only providers that can answer, and says what is missing for the others.
- **Channel**: picture model, beside the clip model.
- **Music step**: provider beside **Generate**.
- **Narrators**: Google's voices in the voice picker, grouped by provider.
- **Costs**: the new providers; plan requests at US$ 0 with their *API value*.
- **Jobs**: a plan limit with its two actions; a used-up key offering the plan; which provider and route wrote the answer.
- The guide gets a page *Choose who does the AI work* and a page *Use your ChatGPT plan*, in pt-BR and en-US, with numbered steps for the OpenAI key and the plan sign-in, what each provider is used for, the Google AI plan credits, and what the providers' terms say; the tours light the new cards and settings. Every screen works in every interface style and theme.

## Not in scope

- Video, narration, transcription or music from OpenAI; a Google plan route; pictures on a plan (reasons above).
- A provider taking over from another by itself.
- Choosing a provider per task or per video (one text provider for all text; a channel's picture model is the only narrower choice). A later issue may add it where a need shows.
- Voices designed or cloned at Google; realtime voice; embeddings; Google's or OpenAI's research agents.
- The decision engine: JEV only.
- Bardo for other people (#148): reopens the ChatGPT plan decision.

## Testing

- Adapter tests replay recorded answers through the existing transport fixtures (`.http` files): for each new adapter a success, a JSON answer, pictures in, a streamed answer stopped half-way, each failure reason, a moderation refusal. The ChatGPT sign-in is tested against a stand-in authorization server on the loopback address, with the refresh and the refusals.
- No real key or plan per slice. What needs a real OpenAI key or a ChatGPT plan goes to the QA pass.
- **The QA pass (ADR-0059, `docs/spec/ai-qa.md`) covers the new providers**; that spec's *Providers added after the audit* section says how:
  - every new call kind gets a cassette (written from the docs first, captured by the capture run);
  - the capture run gains an OpenAI key and the new Google calls, about US$ 3 to 5 more;
  - journeys run each choice (text by each provider, a picture by each provider, transcription, music and narration by Google) on recordings;
  - *live-judgment* checks ask of each text provider what they ask of Claude on the tasks a video is built on (script, scene plan, dossier check), since the templates were tuned on Claude;
  - the ChatGPT plan's sign-in on OpenAI's page and a real plan request are on the manual remainder (one short session), and its tokens' shapes join the secret gate.

## Slices

Filed as sub-issues of #560 once this spec is accepted. They run after the Claude plan slices (#547 to #550) and before the QA pass. Slices marked *(draws nothing)* touch only `crates/ai` and `crates/domain` and may run beside interface work; the others share Settings and run one at a time, in this order.

1. **OpenAI text adapter** *(draws nothing)*. `Provider::OpenAi` in the domain with its rates; `TextGenerator` over the Responses API: prose, JSON, pictures, streaming, stop, failures, usage.
2. **Gemini text adapter** *(draws nothing)*. `TextGenerator` over the Gemini API on the Gemini key; rates.
3. **Research adapters** *(draws nothing)*. `WebResearcher` for OpenAI and for Google, limits counted, pages read back; or the recorded reason a provider is not offered.
4. **Picture models** *(draws nothing)*. `ImageGenerator::provider`, `models`, `retired`; the OpenAI pictures adapter; Google's newer models in the catalog; rates.
5. **Google transcription and music adapters** *(draws nothing)*. `SpeechTranscriber` with Gemini Transcribe; `MusicGenerator` with Lyria and the length fit.
6. **The OpenAI key and the text provider choice.** The key card with setup steps and check; Settings › AI › Text and Research; the generator that decides who answers; missing-key checks by chosen provider; Costs and provenance by provider; privacy policy; guide page and tour. Needs 1 to 3 and #548.
7. **The ChatGPT plan: sign in and check.** `Provider::ChatGptPlan`, the card, the loopback sign-in with the issued client, tokens in Credential Manager, refresh, the background-use consent, the tiny check, disconnect; guide page and tour. Needs 6 and #547.
8. **Text on the ChatGPT plan, the route and its switches.** Plan requests, the plan limit failure and its actions, the OpenAI route setting with both switches, run ahead, Costs at US$ 0 with *API value*, research on the plan or the reason it stays on the key. Needs 7 and #549.
9. **Picture model choice.** Settings default and channel choice, every picture job on the model in force, the accepted-models notices, guide and tour. Needs 4 and 6.
10. **Transcription and music by Google in the app.** The Transcription setting, the music step's provider, the review notices, guide. Needs 5.
11. **Narration by Google.** Google voices for a persona, the speech adapter with timings from the transcriber, estimate and Costs, guide. Needs 10.
12. **QA coverage.** The cassettes, capture rows, journeys, *live-judgment* checks, manual items and secret-gate shapes above, added to the QA tickets they belong to (#530, #535, #538, #540, #543); done when the pass can run every new choice.
