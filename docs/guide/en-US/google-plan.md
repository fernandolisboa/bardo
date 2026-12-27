---
id: google-plan
title: Use your Google AI plan
group: getting-started
---

# Use your Google AI plan

If you pay for a Google AI plan (Pro or Ultra), its usage can pay for Google's text instead of your [Gemini key](api-keys.md#providers). Bardo reaches the plan only through the **Antigravity command line** (`agy`), Google's own program, installed and signed in on this computer by you. Bardo never signs in for you, never reads the program's sign-in and never changes its settings: it finds the program, checks it, and runs it as you could in a terminal.

This is opt-in, and it comes with a risk you should read first: see [What Google's terms say](#terms). Set up and check the plan below, then choose it as the [Google route](#route). Until you do, your Gemini key keeps paying for Google's text.

<a id="card"></a>
## The Google AI plan card

In [Settings › Keys and plans](bardo:go/settings/keys), under **Plans you sign in to**, the **Google AI plan** field ([show me](bardo:show/settings/keys#google-plan-card)) shows:

- which Antigravity command line Bardo uses, and whether it **found** it or **you chose** it;
- its version, the Gemini models your plan lists, and your plan's quota: what is left of each part and when it fills again, as far as the program says;
- whether AI credits are on in Antigravity's settings (Bardo's runs turn them off for themselves);
- what Google's terms say, with the box to tick;
- **Check**, which reads all of that again and, once the box is ticked, makes one tiny run (a one-word answer from the lightest effort of a Gemini model) with every tool denied, so you know the plan answers before anything relies on it. The program sends its own long instructions with every run, so even that run uses a little of the plan;
- **Choose file…**, which checks the file you pick at once (with the box ticked, that check makes its tiny run too), and **Use the one found automatically** once you chose one.

There is no sign-in or sign-out button: those belong to the Antigravity command line.

The card says why the plan can't be used when:

- the version is older than **1.5.22**: run `agy update`;
- the program isn't signed in: see [Sign in to your plan](#sign-in);
- Antigravity's settings send its requests to a Gemini key (`modelProvider`) or it signed in with a Google Cloud project (`gcp`): its runs would be billed there, not to your plan;
- your plan lists none of the Gemini models Bardo writes with;
- a run didn't show every tool denied: Bardo stops it and won't use the plan.

<a id="route"></a>
## The Google route

In [Settings › Who does the work](bardo:go/settings/work), **Google route** ([show me](bardo:show/settings/work#google-route)) says which way Bardo's text goes while Google writes it (see [Who writes the text](ai-providers.md#text)):

- **Gemini key**, the default: the Gemini API, paid in dollars from your Gemini key.
- **Google AI plan**: your plan's quota, through the Antigravity command line of the card. It can be picked once the terms' box is ticked and a **Check** passed; until then the field says so.

The choice is kept when Bardo restarts, and your key stays saved either way. With the plan first:

- text on a main model writes on the plan, whether a Gemini key is saved or not: ideas, scripts, scene plans, the scene chat, checks, titles and translations;
- pictures, voices, transcription and music by Google always use the Gemini key: the plan writes text only;
- a request that carries pictures, or that asks for a model your plan doesn't list (the quick model, when the program lists none, as it doesn't today: Ask Bardo on its quick model and the media review use it), is one the plan **can't take**: nothing is sent, and it goes to your key under the same rules as a plan limit (see [When a route can't pay](#switches));
- Bardo checks the program again before the first run of each session. If that check doesn't pass, the job stops with the card's reason and nothing is sent;
- each run sends the request only once the program showed every tool denied, and Bardo stops a run in which a tool ran anyway, uses nothing of it and won't use the plan again until a new **Check** passes;
- at most two plan runs go at a time; cancelling a job ends its run and every program the run started;
- in [Costs](bardo:go/costs), plan runs cost nothing in dollars; under the month's total, a line says how many ran and what the same text would cost at the Gemini API's rates;
- each run stays in Antigravity's saved conversations, as [What Google's terms say](#terms) explains;
- Bardo changes route by itself only where you turned a [switch](#switches) on; otherwise a job the plan's quota stops says so and offers your key for that job.

Unticking the terms' box puts the Gemini key first again and turns the switch to the plan off.

<a id="switches"></a>
## When a route can't pay

Under **Google route**, **When a route can't pay** has two switches, one for each direction. Both are off until you turn them on, and neither depends on the other:

- **When the plan's limit is reached, use the Gemini key**: a request your plan refuses, or can't take, goes to your Gemini key instead, paid in dollars. Bardo first makes its usual price estimate and budget check; if the budget doesn't cover it, the job stops and says why.
- **When the Gemini key's credit runs out, use the Google AI plan**: a request the Gemini API refuses because your key's prepaid credit is used up is written on your plan, at no charge in dollars. The plan must be ready as for the route.

A switch only ever moves a request that was **refused**: nothing was written and nothing was billed. An answer that got lost on the way, or that the quota cut off after text came, is never asked again on the other route. The switch covers that request and the rest of its job; the next job starts on the first route again. A Gemini API **rate limit** or its daily request quota never switches: it passes by itself.

With a switch off, Bardo doesn't change route in that direction. The job stops, its line in the [jobs panel](jobs.md#retry) says what stopped it, and it offers:

- on the plan's quota: **Use the Gemini key for this job**, with its price when Bardo can tell it, and **Try again after the reset**, which runs the job again on the plan once the quota has filled again (at once when the program didn't say when);
- on a request the plan can't take: **Use the Gemini key for this job**;
- when the Gemini key's credit ran out: **Use the Google AI plan for this job**.

Each button moves only that job. When the plan's quota stops a run, Bardo reads the quota again, so the card shows what is left and when it fills again.

<a id="terms"></a>
## What Google's terms say

Read this before you tick the box. Google's Antigravity terms (antigravity.google/terms) allow running the unmodified command line in headless mode, including calling it from another program. They forbid using its sign-in anywhere else, changing or bypassing the program, and turning it into a raw model proxy for another program's agent loop or inference backend.

Bardo runs your own unmodified program, once per text request, with every tool denied, for you alone. That is Bardo's reading, not Google's word: Google could read this use as an inference backend. If it does, what is at stake is your Antigravity access, which Google may suspend with an appeal path; the terms say your Google account is otherwise untouched. Your Gemini key always stays as the other way.

What Bardo sends is an Antigravity Interaction. Google may use it to improve its products, and its employees and contractors may read it, unless you changed that in Antigravity's settings. Each run also stays in Antigravity's saved conversations (`agy conversations list` shows them, `agy conversations clean` removes them). Don't send what you wouldn't want a reviewer to see.

This is for personal Google accounts. With a business (Gemini for business) or Google Cloud account, other terms apply: read them first.

Tick **I read this and want Bardo to use my Google AI plan** to go on. Bardo keeps the day you ticked it; untick it to stop Bardo using the plan.

<a id="install"></a>
## Install the Antigravity command line

1. Open **PowerShell**.
2. Install the command line with the command on Google's download page ([antigravity.google/download](https://antigravity.google/download)). It puts `agy.exe` in `%LOCALAPPDATA%\agy\bin`.
3. Run `agy --version`. Bardo needs version **1.5.22** or later; on an older one, run `agy update`.
4. In Bardo, open [Settings › Keys and plans](bardo:go/settings/keys): the **Google AI plan** field says where it found the program.

Bardo looks on `PATH` and in `%LOCALAPPDATA%\agy\bin`, and uses the first `agy.exe` it finds.

<a id="sign-in"></a>
## Sign in to your plan

1. In the terminal, run `agy`.
2. Sign in with the Google account of your plan in the browser that opens.
3. Close `agy` (**Ctrl+C**).
4. Back in Bardo, tick the box under [What Google's terms say](#terms) and click **Check** on the **Google AI plan** field. It says *Checked* once a tiny run answered from your plan.

Sign in with your Google account, not with a Google Cloud project: with a project, the runs would be billed to it and Bardo won't use the program.
