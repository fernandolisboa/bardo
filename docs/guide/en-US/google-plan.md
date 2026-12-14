---
id: google-plan
title: Use your Google AI plan
group: getting-started
---

# Use your Google AI plan

If you pay for a Google AI plan (Pro or Ultra), its usage can pay for Google's text instead of your [Gemini key](api-keys.md#providers). Bardo reaches the plan only through the **Antigravity command line** (`agy`), Google's own program, installed and signed in on this computer by you. Bardo never signs in for you, never reads the program's sign-in and never changes its settings: it finds the program, checks it, and runs it as you could in a terminal.

This is opt-in, and it comes with a risk you should read first: see [What Google's terms say](#terms). In this version Bardo finds and checks the plan; your Gemini key keeps paying for Google's text.

<a id="card"></a>
## The Google AI plan card

In [Settings › API keys](bardo:go/settings/keys), under **Plans you sign in to**, the **Google AI plan** field ([show me](bardo:show/settings/keys#google-plan-card)) shows:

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
4. In Bardo, open [Settings › API keys](bardo:go/settings/keys): the **Google AI plan** field says where it found the program.

Bardo looks on `PATH` and in `%LOCALAPPDATA%\agy\bin`, and uses the first `agy.exe` it finds.

<a id="sign-in"></a>
## Sign in to your plan

1. In the terminal, run `agy`.
2. Sign in with the Google account of your plan in the browser that opens.
3. Close `agy` (**Ctrl+C**).
4. Back in Bardo, tick the box under [What Google's terms say](#terms) and click **Check** on the **Google AI plan** field. It says *Checked* once a tiny run answered from your plan.

Sign in with your Google account, not with a Google Cloud project: with a project, the runs would be billed to it and Bardo won't use the program.
