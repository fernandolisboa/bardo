---
id: costs
title: Costs and budgets
group: costs
place: costs
tour: costs
---

# Costs and budgets

Every paid call a generation makes is recorded with what it cost: what the provider said it charged, or the price in Bardo's rate table. [Costs](bardo:go/costs) shows a month of it, by provider, by channel and by video, and keeps a monthly budget per provider. [Show me the screen](bardo:tour/costs).

<a id="month"></a>
## The month

Costs opens on this month. The arrows beside its name go back a month at a time, and forward again up to this one. Months follow UTC, the way providers bill, so a call made late on the last evening of a month in Brazil may count in the next one.

<a id="spent"></a>
## What the month spent

The figures at the top add it up: what was spent, across how many providers, or that no spending is recorded; how many budgets, the app's and those of projects' own keys, are near or past their limit; and how many models ran without a price.

A call that gave you nothing can still cost money, and it is counted. An answer the provider cut short or left empty is counted from what the provider says it used. A request that was sent and never answered is counted as an estimate of what such a call usually costs, because the provider may have charged for it; see [A paid request got no answer](troubleshooting.md#answer-lost).

<a id="style-analysis"></a>
## Style analysis

The analysis of a [reference video](styles.md#reference-videos) is paid to Gemini by its tokens, and a video costs about 100 tokens a second of excerpt. It is recorded under the style's project and no video; a global style's has no project. Bardo checks it against Gemini's budget before the learning starts, and the price it shows there is the most the call is ever recorded at.

The **style writing** that follows is paid to the provider of your text model by its tokens: one call per learning, recorded the same way. Its price is shown with the analyses' before the run, and the run checks both budgets once.

<a id="ask-bardo"></a>
## Ask Bardo

A question to [Ask Bardo](ask-bardo.md) is paid to the provider of your text model with the app's key, never a project's, and recorded under no project and no channel, so a video's spend cap does not count it. Its row shows the most the question can cost before you ask, the app's budget for that provider is checked against that, and the answer shows what was billed.

<a id="cost-line"></a>
## The price on a paid button

On a video's stages and on Ideas, World, Styles, Narrators and Products, a button that pays a provider says what the step usually costs, after its name (**Generate script · about $0.21**). What else there is to know stands beside it: the most the step can cost when Bardo knows a ceiling for it (*at most $7.41*), the check that is in the price, who checks. A step whose ceiling is all Bardo knows says *up to* in the button. Where the button has no room for the price, the price goes right under it. In a bar over the scenes or the clips, a narrow window takes the name of the smaller actions before any price; what stood beside the button is then in its tooltip. *Estimated cost* appears only in the review before a large step, such as a batch or a post, as the total of what is about to happen. The video's cap is checked when you press: a video over it says so in its header, and a step that would pass it asks first.

A budget is not repeated under every button. The month's budgets from 80% on are said here, in the navigation, and on a video in its [attention line](projects.md#attention) with the cap's warning; in the editor, under **Suggest cuts**. Under a button, a budget shows only when that step would be the first to pass it, and the line says what pressing does: Bardo asks first. Once a budget is reached, each step it pays says *asks first* beside its button.

Writing a [custom scene](scenes.md#custom) counts what it usually takes, then the most: three checks of its frames and two corrections. It shows here as **Custom scenes**, with a line for each provider when another model checks. A correction that is not needed is not paid, and filming is free.

Drawing a [3D scene](scenes.md#3d) costs nothing: it takes time on your computer, which it says before it draws. Only having one [written](scenes.md#3d-written) is paid, counted as a custom scene is, and shown here as **3D scenes**. Fetching the ground of a relief map is free too.

<a id="budgets"></a>
## Budgets

**Budgets** ([show me](bardo:show/costs#costs-budgets)) lists each paid provider: what the app's key spent, its budget, and how much of that budget is used. Providers with no spending and no budget wait behind one line, **7 without use**, that opens to list them; in a month with nothing spent and no budget they are all there: open it to set the first one. **Set budget** gives a provider a monthly limit in US dollars (in a narrow window it is a **+**); **Change** and **Remove** edit it. Each row has a field of its own: an amount you typed waits in its row while you open another's, here and in the rates.

In every amount field (budgets, rates and a video's cap), the cents come after a point or a comma, and thousands take no separator: 12.50 or 12,50, 1250. Bardo refuses an amount that reads two ways, like 1,000 (a thousand or one), instead of guessing.

- **From 80%**: the provider shows **Near budget** here, and a video names it once ([The price on a paid button](#cost-line)).
- **At 100%**: a paid step that would reach the budget, or any one after it was reached, says so beside its button and asks **Continue anyway?** before it starts. Nothing starts past a budget without your confirmation, and nothing running is ever cut off midway.

Free providers, like the YouTube Data API, have a daily quota instead of a price, so they take no budget. A budget is per month; the next month starts from zero.

The X API is a provider too, with no key: each post Bardo makes on X is billed from your X app's credits and recorded here under X (see [Connecting X](connect-x.md#costs)). A budget for X makes a post that would reach it ask first.

<a id="project-keys"></a>
## Projects' own keys

A project can pay a provider with its [own key](project-keys.md) and keep its own monthly budget for it. What a project's key pays is not in the provider's row in **Budgets**, which measures the app's key alone; a line under the row says how much more those keys paid. **Projects' own keys** lists, for each project with its own key and whatever the filter, what it paid this month against the project's budget, with the same warnings from 80% and the same question at 100%. The two tables add up to what the month spent. Each call records which key paid it, so a key removed later still shows what it paid this month.

<a id="rates"></a>
## Rates and models without a price

**Rates** is the price list Bardo uses when a provider does not say what a call cost: per million tokens, per thousand characters, per second of video, per hour of audio, per thousand web searches or per post. A [product research](products.md#research) is billed in four token meters and one more: besides input and output tokens, Claude charges the tokens it writes to its cache and the ones it reads back from it between steps, each at its own rate, and each web search. A model name covers every model that starts with it. **Edit** changes a price, **Restore** brings Bardo's own price back, and **Add a rate** prices a model the list does not have. A changed price applies to new calls; recorded costs keep theirs. Clips on the [Higgsfield plan](api-keys.md#higgsfield-plan) are paid in credits: their rates are dollars at US$ 0.049 a credit, the Plus plan's price, so on another plan edit them to match yours.

A paid step that would call a model without a price asks before it starts and names the model, under **Price unknown** or, when a budget or the video's cap is reached as well, in that question: what it costs cannot be estimated or held against a budget or a video's cap. When a model ran without any price, its calls count as nothing, and the figure **Calls without a price** says which models. **Add price** opens the rate form with that model filled in.

<a id="channels"></a>
## Spend by channel

**By channel** shows what each channel's videos cost this month, with a bar against the channel that spent the most. Calls made for no channel, like a narrator's voice sample or look, count as **Not for a channel**. **Unknown channel** is one that was deleted and left no name.

<a id="videos"></a>
## The most expensive videos

**Most expensive videos** lists the video projects that cost the most this month, with their channel. A video you removed stays here as **Removed video**, because its calls were paid.

<a id="projects"></a>
## Spend by project

**By project** shows what each [project](your-projects.md) spent this month, with its color; calls made for no project, like a narrator's voice sample or an answer from Ask Bardo (always paid with the app's key, whatever project is open), count as **Not for a project**. The **Project** filter under it picks whose channels and videos **By channel** and **Most expensive videos** show. It starts on the open project; the figures at the top and the budgets stay the whole profile's, since providers bill the profile. A cost keeps the names of the project, channel and video it was for, as they were when it was paid.

<a id="deleted"></a>
## Deleted projects and videos

A project or video you [deleted](your-projects.md#delete) keeps its costs, under the name it had: **<name> (deleted on <date>)**. Deleted projects are grouped in one line, **Deleted projects**, that opens to list them; a deleted video shows among **Most expensive videos**. **Forget the name** shows it as **Deleted project #<number>** (or **Deleted video #<number>**) from then on. The amounts never change, so the month's total is the same before and after a deletion.
