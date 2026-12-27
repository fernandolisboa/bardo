---
id: api-keys
title: Your API keys
group: getting-started
place: settings/keys
tour: keys
---

# Your API keys

Bardo has no AI of its own and no account to sign up for. It works with your accounts at each provider, through API keys you create there and save once in [Settings › API keys](bardo:go/settings/keys). You pay each provider directly, at its own prices. [Show me the tab](bardo:tour/keys).

<a id="providers"></a>
## Which provider does what

- **Claude** writes scripts, titles, descriptions, video ideas, scene plans and the prompts for image and video models. You need it for the script, the scenes, the ideas and the post texts.
- **Claude plan** can pay for Claude's text from the usage of your Claude plan (Pro, Max or Ultra), through the Claude Code you install and sign in to yourself. It takes no key ([Use your Claude plan](claude-plan.md)).
- **OpenAI** can write all of Bardo's text instead of Claude, and research on the web, with your OpenAI API key. You need it only if you pick it under [Who does the AI work](ai-providers.md).
- **ElevenLabs** narrates, lists your voices (clones included) and composes the video's music. You need it for the narration and the persona voices, and for music only if you generate it in Bardo (a paid ElevenLabs plan).
- **Gemini** makes scene images (Nano Banana) and video clips (Gemini Omni Flash), can write all of Bardo's text instead of Claude if you pick it under [Who does the AI work](ai-providers.md), and reads narration with Google's voices ([Narration voices](ai-providers.md#narration-voices)). You need it for the scene images and to draw a persona's [look](personas.md#look), and for clips only if you use Google's models.
- **Higgsfield** makes video clips through the models it offers. You need it only for clips, if you pick its models.
- **Higgsfield plan** makes video clips paid from the credits of your higgsfield.ai plan instead of an API key. You sign in to it in the browser ([below](#higgsfield-plan)).
- **Kling** makes video clips straight from Kling's own models (Kling 4.0, 4.0 Flash, 3.0, 3.0 Omni, 2.6 and 2.5 Turbo), and performed clips with Kling 3.0 Motion Control ([Performance capture](capture.md#kling)). You need it only if you pick its models.
- **BytePlus ModelArk** makes video clips straight from ModelArk's Seedance models (Seedance 2.6, 2.6 Flash, 2.5, 2.5 Flash and 2.0, with the scene's references), and performed clips with Seedance 2.5, whose final finishes the approved draft. You need it only if you pick its models. Its field takes the ModelArk key and an object storage bucket of yours for the take's files.
- **TypeSafe (JEV)** is the decision engine: it ranks video ideas and scores cut suggestions. You need it to rank ideas and suggest cuts.
- **YouTube Data API** gives niche research and public video statistics. You need it for research and your posts' public numbers.
- **Firecrawl** gives a dossier's research [leads](dossier-settings.md#index-leads) from its two free indexes: research papers and US government publications. It is optional, its free plan is enough and the lookups use no credits; without the key, research works as it always has.

You do not need every key on day one. A screen that needs a missing key says so. Clips are optional: a scene without a clip keeps its still image.

<a id="plans"></a>
## Plans you sign in to

Below the keys, **Plans you sign in to** lists the plans that pay from what you already pay for, with no API key. The **Higgsfield plan** pays clips from your higgsfield.ai credits; Bardo signs in to it in the browser ([below](#higgsfield-plan)). The **Claude plan** ([show me](bardo:show/settings/keys#claude-plan-card)) is for Claude's text, through the Claude Code you install and sign in to yourself: its field shows which Claude Code Bardo uses, its version and its sign-in, and **Check** proves a tiny run answers from your plan. Under it, **Claude route** ([show me](bardo:show/settings/keys#claude-route)) picks whether that text is paid by the key or by the plan. Bardo never signs in to it for you ([Use your Claude plan](claude-plan.md)). The **ChatGPT plan** ([show me](bardo:show/settings/keys#chatgpt-plan-card)) is for OpenAI's text: Bardo signs in to it with OpenAI's own **Sign in with ChatGPT** in your browser, and under it **OpenAI route** ([show me](bardo:show/settings/keys#openai-route)) picks whether that text is paid by the OpenAI key or by the plan ([Use your ChatGPT plan](chatgpt-plan.md)). The **Google AI plan** ([show me](bardo:show/settings/keys#google-plan-card)) is for Google's text, through the Antigravity command line (`agy`) you install and sign in to yourself: its field shows which program Bardo uses, its version, models and quota, and what Google's terms say, with a box you tick before **Check** makes its tiny run ([Use your Google AI plan](google-plan.md)).

<a id="higgsfield-plan"></a>
## The Higgsfield plan

Higgsfield sells two separate things: its API, with a dollar balance and a key (the **Higgsfield** field), and the plans on higgsfield.ai, with monthly credits. Bardo can spend the plan's credits on clips through Higgsfield's official MCP server, which Higgsfield's terms open to apps like Bardo. Its field is under **Plans you sign in to**, below the keys.

1. On the **Higgsfield plan** field, click **Sign in**. Bardo opens Higgsfield's page in your browser.
2. Sign in with your higgsfield.ai account and allow Bardo. The page says Bardo is connected; close the tab.
3. The field says **Signed in** and shows your plan and the credits left. After Bardo restarts, **Check credits** reads them again.

Then pick a model marked **Higgsfield plan** for your clips ([Video model](clips.md#model)). Before each clip, Bardo asks Higgsfield what it costs in credits and refuses it when the plan cannot pay. Each clip is sent once: if its answer is lost on the way, Bardo looks for it in your Higgsfield library instead of sending it again, and when the library doesn't list it the scene says to check your library before animating it again. Each clip is recorded in [Costs](bardo:go/costs) at the per-second rates of the plan's models, priced at US$ 0.049 a credit (what a credit costs on the Plus plan). On another plan, edit those rates in Costs.

The sign-in is kept in Windows Credential Manager like a key, and renewed on its own. If Higgsfield stops accepting it, the field says **Sign-in expired**; click **Sign in again**, then retry any clip that stopped for it in [Jobs](jobs.md). **Sign out** forgets it in Bardo; to end Bardo's access at Higgsfield too, remove it in your Higgsfield account.

<a id="ai-providers"></a>
## Who does the AI work

At the top of the tab, **Who does the AI work** picks who writes Bardo's text (Claude, OpenAI or Gemini, with its main model) and, apart, who researches on the web (Claude or OpenAI). Both are Claude until you change them, and a provider can be picked once its key is saved ([Choose who does the AI work](ai-providers.md)).

<a id="decision-engine"></a>
## Decision engine

The **Decision engine** at the top of the tab picks the engine that ranks video ideas on [Themes](themes-ranking.md) and scores [cut suggestions](editor.md) in the editor. The engine calls with its provider's key from this tab, its estimate counts against that provider's budget, and its costs are recorded under that provider.

For now there is one engine, **JEV (TypeSafe)**, so it uses your TypeSafe key. A new choice applies to the next ranking or scoring; a job already queued finishes with the engine it started with. The choice travels in a [settings file](backup.md#settings-file) with your other preferences.

<a id="analysis-limit"></a>
## Analysis limit

The **Analysis limit**, under the decision engine, is the most minutes of one [reference video](styles.md#reference-videos) Bardo analyses when a style is learned: 10 by default, from 1 to 60. Type a number and press Enter; a number outside the range goes to the nearest it can be. A longer video is cut there before anything is sent, and an analysis costs more the longer its excerpt is. Reference videos already added keep the excerpts they have. The limit also shows where a reference video is added, and it travels in a [settings file](backup.md#settings-file).

<a id="step-by-step"></a>
## Step by step for each key

Each provider's **Step by step** opens a screen that walks you through getting that provider's key: where to sign up, which page creates the key (with a link straight to it), what to tick, and what the key looks like. The last step is the provider's own field, so you paste, save and test the key without leaving that screen. **Back** returns to the tab.

The same steps are in [Getting each API key](get-api-keys.md).

<a id="where-kept"></a>
## Where your keys are kept

Keys are kept in Windows Credential Manager, under your Windows account, never in Bardo's database. See [Where your data and keys live](data-and-keys.md#credentials).

Removing a key in Settings deletes it from Credential Manager. To stop a key for good, also revoke it in the provider's own dashboard.

A project can use its own key for a provider instead of the one saved here, with its own budget: see [A project's own keys](project-keys.md).

<a id="masked"></a>
## What Bardo shows of a key

Once saved, a key never shows again: the state beside its provider's name says **Key saved, ending in** its last four characters, so you can tell which key it is. Wherever text leaves the app (the log, error messages, the screen) a saved key is masked, even inside a provider's own message. To change a key, paste the new one and **Replace key**.

<a id="testing"></a>
## Testing a key

**Test key** ([show me](bardo:show/settings/keys#key-test)) makes the cheapest call the provider offers that needs a valid key, and says what it found: the key works, the provider rejected it, it lacks a permission or an enabled API, or a quota or credit balance is blocking it right now. A YouTube Data API test uses 1 unit of your daily quota; a Firecrawl test is one free lookup.

<a id="budgets"></a>
## Costs and budgets

Every generation records what it cost, as the provider reported it, or estimated from the provider's published rate. [Costs](bardo:go/costs) shows what you spent this month, by provider, by channel and by video.

Set a monthly **budget** per provider on the Costs screen. From 80% the navigation, Costs and each video say so, and once a budget is reached, each new job for that provider asks before it starts. Nothing is ever cut off midway. See [Costs and budgets](costs.md#budgets).
