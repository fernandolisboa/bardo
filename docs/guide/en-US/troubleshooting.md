---
id: troubleshooting
title: Troubleshooting
group: reference
---

# Troubleshooting

What Bardo's messages mean when something stops, and what to do. A job that stopped shows why on its card in [Jobs](jobs.md#retry), with **Details**; once you fix the cause, **Retry** goes on from where it stopped.

<a id="missing-key"></a>
## A key is missing

A notice that asks for a key means the step needs a provider whose key is not saved yet. **Open Keys and plans**, on the notice, opens that provider's row in [Settings › Keys and plans](bardo:go/settings/keys). Save the key and go back: the notice is gone, and you can do the step again or **Retry** its job. A notice that lacks something else has its button too: **Open Accounts** for an account to connect, **Open About** for the privacy policy, **Open Who does the work** where another provider can do the same step. "The provider rejected the key" means it was saved but is wrong, revoked or lacks a permission: **Test key** says which, and [Testing a key](api-keys.md#testing) says what each answer means.

<a id="budget"></a>
## A budget is reached

**Over budget** before a paid step means it would make a provider reach the monthly budget (your spending limit) you set, or the budget is already used. **Continue anyway** goes on this time only; **Cancel** leaves it. To stop being asked, raise or remove the budget on [Costs](costs.md#budgets). Nothing is ever cut off midway because of a budget.

<a id="quota"></a>
## A quota is used up

"A quota, a rate limit or an empty balance stopped the provider" means the provider is refusing calls for now, not that anything is broken. **Details** has its own words: a plan's credits, for example, say how many the clip needs and how many are left. YouTube's quotas, for the Data API and for uploads, reset daily at midnight Pacific time; research results are kept for seven days, so running again within a week costs none. A provider that runs on credits stops when they run out: add credit in its dashboard. Jobs stopped by a rate limit retry by themselves first; when they give up, **Retry** them later.

<a id="answer-lost"></a>
## A paid request got no answer

"The request was sent, but no answer came back" means Bardo sent a paid request (a script, a scene plan, an image, a narration part, a music track, a clip sent to Google) and the connection dropped, the wait ran out, or Bardo closed (or the computer turned off), before the provider answered or while a long answer was still arriving. The provider may have done the work and charged for it, so Bardo did not send it again by itself: the job stopped after that one request, and [Costs](costs.md#spent) counts an estimate of what it may have cost (for a clip, its price), so budgets and a video's spend cap do not undercount. Check the connection (there is nothing to fix when Bardo was only closed in the middle), look at the provider's usage page if the amount matters, then **Retry** when you are ready; the retry is a new paid request. A request that never left the computer, as when the network is off, costs nothing and is still retried by itself.

A post on X is such a request too, with one difference: before it fails, and again when you **Retry**, Bardo asks X whether the post is there, so a post X already shows is not posted again. See [A post X did not answer](connect-x.md#post-unanswered).

<a id="reconnect"></a>
## An account needs to reconnect

**Reconnect needed** on an account means the network refused to renew Bardo's access: you revoked it, it expired (a Google client in Testing status lasts seven days, a TikTok sign-in a year unused), or, on Instagram, the account is no longer linked to a Page you manage. Until you reconnect it, uploads to it wait and syncs skip its owner numbers. Press **Reconnect** on its card on [Accounts](network-accounts.md#states); for Instagram, generate a new token first.

<a id="upload-limit"></a>
## An upload is held by a limit

**Over the publishing limit** means the network takes only so many posts from apps in a day: Instagram counts posts per 24 hours, TikTok drafts per 24 hours, and YouTube has a daily upload quota per Google project and an upload limit per channel. The upload stays queued, the card says when it goes, and Bardo sends it then by itself (keep Bardo open at that time). Posts sent by other apps count too, so Bardo reads the limit again before it tries. See [Upload states](uploading.md#states).

<a id="out-of-date"></a>
## A render or an export is out of date

**Out of date** on a network's render means the cut or the account's preset changed after the file was made; render again, and the review ticks it for you ([The last file](render.md#last)). **Out of date** on an export means the render or the metadata changed after it; export again ([Out of date](exporting.md#outdated)). Earlier stages mark what was made from them the same way: a narration after the script changed, scenes after the narration changed.

<a id="logs"></a>
## Still stuck

When something goes wrong, Bardo's log, at `%LOCALAPPDATA%\Bardo\logs\bardo.log`, records each step with no key or token in it ([Logs](data-and-keys.md#logs)). A failed job's **Details** shows the provider's own message, which its documentation explains.

To report a problem, open an issue on [GitHub](https://github.com/fernandolisboa/bardo/issues) and attach the file that **Export diagnostics**, in [Settings › About](about.md#diagnostics), saves: it carries the logs and what is needed to read them, with every key, token and account name masked.
