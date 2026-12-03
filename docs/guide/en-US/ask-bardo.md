---
id: ask-bardo
title: Ask Bardo
group: getting-started
---

# Ask Bardo

Type a question in the Guide's field, in your own words, and Bardo answers it from this guide and from what is open in the app right now: what to do, in numbered steps, with **Show me** on the steps that have something to light. Searching the guide stays free and works offline. Asking is a paid call to Claude that only you start.

<a id="ask"></a>
## Asking a question

1. Press **F1**, or **Ctrl+F1** from any screen but the editor, or pick **Ask Bardo…** in the Guide menu. The Guide opens with the keyboard in its field.
2. Type a few words or a whole question, such as *why can't I create a product?*. While you type, Bardo lists the guide's matching sections under the field. That runs on your computer and sends nothing.
3. Over the sections, the **Ask Bardo** row shows the model and the most the question can cost, such as *under $0.01 · quick model*.
4. Ask with **Ctrl+Enter**, by clicking the row, or by moving onto it with ↑ and pressing Enter.

Enter alone never asks. Until you move with the arrows it opens the first section listed, or a saved answer to the same question, and whatever you type afterwards takes the keyboard off the row again. A paid question is always a step you take on purpose.

Asking needs the app's Claude key ([Your API keys](api-keys.md)). Without it the row says so and opens [Settings › API keys](bardo:go/settings/keys). A project's own Claude key is not used: a question is about Bardo, not about a video, so it is paid with the app's key and counts as **Not for a project** on [Costs](costs.md#projects). One question is answered at a time, and the row waits while Bardo answers.

<a id="price"></a>
## What a question costs

The price on the row is a ceiling, not a guess. Bardo builds the request it would send, counts it, and assumes the longest answer the model may write, and a second call in case the model asks to read more of the guide. What you are billed is never more and usually much less, and the answer shows the real figure. When the app's Claude budget has been reached, Bardo asks before sending, as it does for any text.

<a id="answer"></a>
## The answer

The answer opens in the Guide as a page of its own:

- a short lead and **numbered steps**;
- **Show me** on a step that has a place to open or a control to light ([Show me](#show-me));
- **From the guide**: the sections the answer came from, as links;
- what it cost and the model that wrote it, and **Copy**, which copies the answer as text.

Bardo checks every answer before showing it. A source has to be a section it sent with your question, and a name in bold has to be a name the guide or the app has. So an answer may carry one of these lines:

- **The guide does not confirm this answer**: none of its sources held up. Read it as a guess.
- **This answer names something the guide does not have**: that name is shown without bold.
- **The guide does not cover this**: Bardo found nothing to answer from, and lists the nearest sections.
- **Ask Bardo only answers how to use Bardo**: the question was about something else.

When a question is unclear, Bardo asks one back instead of answering. That reply is paid like an answer; reply to it in the field under it.

While Bardo reads the guide, **Stop** gives the question up. A question that fails says why, with **Try again**, which goes on from what was already paid for.

<a id="show-me"></a>
## Show me

**Show me** opens the step's place and lights the control, beside a card that repeats the step and offers **Back to the answer**. The card holds nothing: click anywhere or press Esc to close it, or click the lit control to use it.

The place is checked when you click. If it needs a project or a video and none is open, it stays closed: the card says why and offers to show where to fix that, such as the project switcher. **Back to the answer** stays on that card too.

<a id="follow-up"></a>
## Follow-ups

The field under an answer takes a follow-up, such as *and after that?*. It is a question of its own, with its own price on its button. Send it with **Ctrl+Enter** or the button; Enter alone sends nothing. A conversation holds up to 10 questions, and then **New question** starts another.

<a id="your-questions"></a>
## Your questions

Answers are saved on this computer and listed under **Your questions**, at the top of the Guide's contents, newest first. Opening one costs nothing. Typing a question you already asked lists its saved answer first, over the Ask Bardo row.

- **Delete**, under a conversation, removes it, and **Clear my questions** removes them all. Both ask first.
- The last 50 conversations are kept.
- An answer written by another version of Bardo says so, since Bardo may have changed, and offers **Ask again**, which puts the question back in the field for you to ask anew.
- After an update, a **Show me** or a source whose place or section no longer exists shows as plain text.

<a id="model"></a>
## The model that answers

[Settings › Appearance](bardo:go/settings/appearance) has the choice, under **Ask Bardo** ([show me](bardo:show/settings/appearance#appearance-help-model)):

- **Quick model** (the default): answers in a few seconds and costs the least.
- **Main model**: the model the rest of Bardo writes with. Slower and many times the price; try it when the quick model gets a question wrong.

<a id="sent"></a>
## What a question sends

Nothing is sent while you type. When you ask, Bardo sends Anthropic's Claude:

- your question as you typed it, and for a follow-up the earlier questions and answers of the same conversation;
- excerpts of this guide and its table of contents;
- the situation: Bardo's version and language, the place you asked from, the open project's name and how many channels, videos, products, narrators, characters and templates it has, the open video's title, its kind and the state of its stages, which providers have a key saved and which networks have an account connected, how many jobs are running and what kind the last failures were, and whether a budget or a spend cap has been reached.

It never adds a key, a script, a narration's words, a prompt, a product's brief or sheet, a file or its path, a failure's details, or anything read from YouTube or another network. A saved key found in what you typed is masked before it goes. The [Privacy policy](privacy.md#ask-bardo) says the same.
