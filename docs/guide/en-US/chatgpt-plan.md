---
id: chatgpt-plan
title: Use your ChatGPT plan
group: getting-started
---

# Use your ChatGPT plan

If you pay for a ChatGPT plan, its usage can pay for Bardo's text written by OpenAI, instead of dollars from an [OpenAI key](api-keys.md#providers). Bardo signs in to the plan with OpenAI's own **Sign in with ChatGPT**, in your browser: you type your password at OpenAI, never in Bardo. The plan writes text only: pictures, voices and research keep their own providers.

<a id="sign-in"></a>
## Sign in

In [Settings › API keys](bardo:go/settings/keys), under **Plans you sign in to**, the **ChatGPT plan** field ([show me](bardo:show/settings/keys#chatgpt-plan-card)) has **Sign in**:

1. Click **Sign in**. Your browser opens OpenAI's sign-in page.
2. Sign in to the ChatGPT account whose plan should pay, and choose **Allow** for everything Bardo asks for. Bardo needs the use of your plan; without it, nothing is kept and the field says so.
3. Come back to Bardo. The field shows **Signed in as** your account.

The sign-in is kept in Windows Credential Manager, never in Bardo's database, its settings export, a backup, the diagnostics or a log. Bardo renews it by itself while you use it. To sign in to another account, sign out first.

<a id="check"></a>
## Check

**Check** asks OpenAI which models the plan offers and sends one tiny request (a one-word answer), so you know the plan answers before anything relies on it. When Bardo starts it only reads the models, which uses none of your plan. If OpenAI no longer accepts the sign-in, the field asks you to **Sign in again**.

<a id="on-its-own"></a>
## Work Bardo does on its own

**Let Bardo use this plan while it works on its own** starts off. Off, the plan is used only for work you start or continue yourself. On, it is also used for a run ahead's later steps, for jobs picked up again after a restart and by the background agent. OpenAI asks for your yes to that, so Bardo never turns it on for you.

<a id="route"></a>
## The OpenAI route

In [Settings › API keys](bardo:go/settings/keys), under the plans, **OpenAI route** ([show me](bardo:show/settings/keys#openai-route)) says which way Bardo's text goes when OpenAI writes it (the text provider chosen in [who does the AI work](ai-providers.md#text)):

- **API key**, the default: the OpenAI API, paid in dollars from your OpenAI key.
- **ChatGPT plan**: your plan's usage, at no charge in Bardo. It can be picked once you are signed in; until then the field says so.

The choice is kept after Bardo restarts, and the key stays saved either way. With the plan first:

- every text feature writes on the plan with your main model: ideas, scripts, scene plans, the scene chat, checks, titles, translations and Ask Bardo;
- answers Bardo asks for in a set shape (JSON) go to the plan too. If the plan doesn't take one, the job stops and says so, as on a plan limit below;
- research on the web still uses the OpenAI API key, paid in dollars, and needs one saved: the plan doesn't take the limits a research is held to;
- in [Costs](bardo:go/costs), plan runs cost nothing in dollars; under the month's total, a line says how many ran and what the same text would have cost on the API;
- Bardo changes route by itself only where you turned a [switch](#switches) on.

<a id="switches"></a>
## When a route can't pay

Under **OpenAI route**, **When a route can't pay** has two switches. Both are off until you turn them on:

- **When the plan's limit is reached, use the API key**: a request your plan refuses (its usage limit, or a request it doesn't take) goes to your OpenAI key instead, paid in dollars, after Bardo's usual price estimate and budget check. If the budget doesn't cover it, the job stops and says why.
- **When the API credits run out, use the ChatGPT plan**: a request the API refuses because your credits or spending limit are used up is written on your plan instead.

A switch only moves a request that was **refused**: nothing was written and nothing was billed. It covers that request and the rest of its job; the next job starts on the first route again. A **rate limit** never switches.

<a id="limit"></a>
## When the plan's limit is reached

OpenAI doesn't say when a ChatGPT plan's limit resets. With the switch off, a job the limit stops says so in the [jobs panel](jobs.md#retry) and offers **Use the API key for this job** and **See ChatGPT usage**, which opens OpenAI's page on using your plan in other apps. Your usage is under **Settings › Usage** in ChatGPT. Run the job again once the plan has room.

A job you didn't start or continue yourself (one picked up again after a restart) is not sent on the plan unless [Work Bardo does on its own](#on-its-own) is on. It stops with nothing sent and nothing moved to your key, and offers **Allow it and try again**, which turns that setting on and runs the job again.

<a id="sign-out"></a>
## Sign out

**Sign out** removes the sign-in from this computer and tells OpenAI to end it. If OpenAI can't be reached, Bardo still signs out here and says so: then open ChatGPT's settings and disconnect Bardo from your connected apps.
