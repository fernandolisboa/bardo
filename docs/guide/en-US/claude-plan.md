---
id: claude-plan
title: Use your Claude plan
group: getting-started
---

# Use your Claude plan

With Claude as the [text model](ai-providers.md#text), as it is until you pick another, Bardo writes all its text with it: video ideas, scripts, scene plans, the scene chat, research and the answers of Ask Bardo. By default that text is paid in dollars from your [Claude key](api-keys.md#providers). If you pay for a Claude plan (Pro, Max or Ultra), its usage can pay for that text instead: Bardo then writes through **Claude Code**, Anthropic's command-line program, installed and signed in on this computer by you. Bardo never signs in for you and never touches that sign-in: it finds the program, checks it, and runs it as you would in a terminal.

Set up and check Claude Code below, then choose the plan as the [Claude route](#route). Until you do, your key keeps paying.

<a id="card"></a>
## The Claude plan card

In [Settings › Keys and plans](bardo:go/settings/keys), under **Plans you sign in to**, the **Claude plan** field ([show me](bardo:show/settings/keys#claude-plan-card)) shows:

- which Claude Code Bardo uses, and whether it **found** it or **you chose** it;
- its version, and whether it is signed in to your plan, with the account and the date the sign-in ends;
- **Check**, which reads the version and the sign-in again and makes one tiny run (a one-word answer at the lowest effort), so you know the plan answers before anything relies on it;
- **Choose file…**, and **Use the one found automatically** once you chose one.

There is no sign-in or sign-out button: those belong to Claude Code.

<a id="route"></a>
## The Claude route

In [Settings › Who does the work](bardo:go/settings/work), **Claude route** ([show me](bardo:show/settings/work#claude-route)) says which way Bardo's Claude text goes:

- **API key**, the default: the Claude API, paid in dollars from your Claude key.
- **Claude plan**: your plan's usage, through the Claude Code on the card. It can be picked once a **Check** passed; until then the field says so.

The choice is kept after Bardo restarts, and the key stays saved either way. With the plan first:

- every text feature writes on the plan, with or without a Claude key saved: ideas, scripts, scene plans, the scene chat, checks, titles, translations and Ask Bardo;
- research on the web (product sheets and a video's dossier) still uses the Claude API key, paid in dollars, and needs one saved; no [switch](#switches) moves it to the plan. On the plan, Claude Code would read each page through a second, smaller model and could not be held to the research's limits, so the sources a dossier sorts into facts and myths could not be trusted the same way. With the plan first, the card says so;
- before the first run of each session Bardo checks Claude Code again (also as it starts). If the check does not pass, the job stops with the card's reason and nothing is sent; fix what the card says and run the job again;
- in [Costs](bardo:go/costs), plan runs cost nothing in dollars; under the month's total, a line says how many ran and what the same text would have cost on the API;
- Bardo changes route by itself only where you turned a [switch](#switches) on; otherwise a job that the plan's limit stops says so and offers your key for that job.

On the plan, a JSON answer's shape goes on Claude Code's command line (the program takes it no other way), so Bardo uses `claude.exe` for those: with `claude.cmd` they fail, ask for `claude.exe` (**Choose file…**) and offer your key for that job. Where the plan's [switch](#switches) is on, they go to your key by themselves, paid in dollars.

<a id="switches"></a>
## When a route can't pay

Under **Claude route**, **When a route can't pay** has two switches, one for each direction. Both are off until you turn them on, and neither depends on the other:

- **When the plan's limit is reached, use the API key**: a request your plan refuses (its usage limit, or a JSON answer asked through `claude.cmd`) goes to your Claude key instead, paid in dollars. Bardo first makes its usual price estimate and budget check; if the budget does not cover it, the job stops and says why.
- **When the API credits run out, use the Claude plan**: a request the API refuses because your key's credit balance is used up is written on your plan instead, at no charge in dollars. The plan must have passed a **Check**.

A switch only ever moves a request that was **refused**: nothing was written and nothing was billed. An answer that got lost on the way is never asked again on the other route, because it may have been billed. The switch covers that request and the rest of its job; the next job starts on the first route again. An API **rate limit** (too many requests in a short time) never switches: it passes by itself.

With a switch off, Bardo does not change route in that direction. The job stops, its line in the [jobs panel](jobs.md#retry) says which limit stopped it, and it offers:

- on a plan limit: **Use the API key for this job**, with its price when Bardo can tell it, and **Try again after the reset**, which runs the job again on the plan once the limit has reset;
- on used-up API credits: **Use the Claude plan for this job**.

Either button moves that one job only.

The **Claude plan** field shows the plan's limit as Claude Code last reported it in this session: how much is used and when it resets, when Claude Code says so. It turns into a notice when the plan is near its limit or refused a run, and it notes when usage credits are turned on in your Claude account (the plan may then bill past its limit; Bardo does not turn them on or off). Claude Code does not say which limit it is (the session one or the weekly one), so Bardo does not either. [Costs](bardo:go/costs) shows the same line under the month's total, and the jobs panel shows the notice while the plan is near its limit or refusing runs.

<a id="install"></a>
## Install Claude Code

1. Open **Windows Terminal** or **PowerShell**.
2. Install Claude Code with the command on Anthropic's setup page ([code.claude.com/docs/en/setup](https://code.claude.com/docs/en/setup)). The native installer puts `claude.exe` in `%USERPROFILE%\.local\bin`.
3. Run `claude --version`. Bardo needs version **2.1.354** or later; on an older one, run `claude update`.
4. In Bardo, open [Settings › Keys and plans](bardo:go/settings/keys): the **Claude plan** field says where it found Claude Code.

Bardo looks on `PATH` (for `claude.exe`, then `claude.cmd`) and in `%USERPROFILE%\.local\bin`, and uses the first one it finds.

<a id="sign-in"></a>
## Sign in to your plan

1. In the terminal, run `claude auth login`.
2. Sign in with your Claude account in the browser that opens, and allow Claude Code.
3. Back in Bardo, click **Check** on the **Claude plan** field. It says **Signed in** and *Checked* once a tiny run answered from your plan.

If the field says Claude Code is signed in with a Console API key, a key script or a cloud provider, its runs would be billed there, not to your plan, and Bardo won't use it: run `claude auth logout`, then `claude auth login` with your Claude account. When the field gives the date your sign-in ends, sign in again with `claude auth login` before then.

<a id="choose"></a>
## Choose which Claude Code

Which Claude Code is used is always your choice. With several installations, or one Bardo can't find (kept outside `PATH`), click **Choose file…** and pick `claude.exe` (or `claude.cmd`). The file you chose wins over the ones found and is remembered after Bardo restarts. If it goes away, the field says so and Bardo does not switch to another one by itself: choose it again, or click **Use the one found automatically**.

<a id="isolation"></a>
## What a run of Bardo's does

Each run starts Claude Code without a window, from an empty folder of Bardo's, and ends every process it started when it is done or stopped. Your request goes in through the program's input, never on its command line; only a JSON answer's shape goes there. The run loads none of your Claude Code setup (no CLAUDE.md, memory, hooks, plugins, skills, commands or MCP servers), has no tool, answers no permission prompt and is not kept in your Claude Code history. Before sending anything, Bardo reads which credential the run would use, and stops it unless your plan pays: a run that would be billed to a key, a profile or a cloud provider sends nothing.

<a id="terms"></a>
## What Anthropic's pages say

Checked when this was written; read the pages themselves, they can change.

- Anthropic's help article *Using Claude Code with your Pro or Max plan* says that `claude -p` and apps that use it, signed in with a plan, draw from the plan's usage limits. It also says a change to that was announced and then paused.
- Claude Code's *Legal and compliance* page says apps may not offer a Claude sign-in or handle Claude credentials, and that this does not stop you from signing in to the unmodified Claude Code with your own plan. It also says developers building products should use API keys, and that limits assume ordinary, individual use.

Bardo reads this as allowing your own use, on your own computer, of the program you installed and signed in to. That is Bardo's reading, not Anthropic's word: Anthropic may read it differently or change its rules. So the route is yours to turn on, and your API key always stays.

<a id="api-credits"></a>
## A shortcut: your plan's API credits

Max, Ultra and Team plans include monthly API credits, spent with an API key from the Claude Console organization linked to your plan. Create a key there and save it as Bardo's **Claude** key in [Settings › Keys and plans](bardo:go/settings/keys): your text is then paid from those credits through the key, with nothing else to set up.
