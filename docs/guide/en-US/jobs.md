---
id: jobs
title: Jobs
group: reference
place: jobs
tour: jobs
---

# Jobs

Long work runs as a **job**: research, a script, a narration, images, clips, a render, an export, an upload, a metrics sync. Jobs run in the background, so you keep working while they go, and they survive Bardo closing. [Show me the panel](bardo:tour/jobs).

<a id="panel"></a>
## The Jobs panel

**Jobs** in the navigation opens a panel beside whatever screen you are on (over its right side, in a narrow window), and closes it again, as the **×** at the top of the panel does; the number beside it counts the jobs running or waiting. The jobs line, at the right of the title bar, says the same in words and opens the panel too; in a window under 960 px wide it is in the **Jobs** icon's tooltip instead. The panel groups the jobs as **Running**, **Queued**, **Failed** and **Finished**, each row with what the job does and where it stands. A job that waits for its time, like a scheduled post, says when it goes. One that ended says when, and what it cost where it paid a provider; **cost unknown** where a call has no known price. A job of a project whose folder cannot be found waits, and says so, until you locate it ([Folder not found](storage.md#not-found)).

A job that Bardo started by itself, while a video [runs ahead](run-ahead.md), has a **Run ahead** mark beside its name. Cancelling it also stops the run.

<a id="filter"></a>
## Jobs by project

Jobs run for the whole profile, whatever [project](your-projects.md) is open. The **Project** filter at the top of the panel shows one project's jobs, those for no project (a backup, an update, a narrator's voice, an Ask Bardo answer), or all of them; it starts on the open project. Each row says the video and channel the job is for, and the project too under **All projects**, with the names they had when it was queued. The count beside **Jobs** in the navigation stays the whole profile's.

<a id="progress"></a>
## Progress

A running job shows a bar and its percent. One that failed partway keeps the bar where it stopped, in red. Screens show their own jobs too: a stage says it is generating, and its result appears when the job finishes, with no need to watch the panel.

<a id="cancel"></a>
## Cancelling

**Cancel** ([show me](bardo:show/jobs#job-cancel)) stops a running or queued job. What it already made is kept for a retry, and a call a provider already answered is paid and counted in [Costs](costs.md#spent). A cancelled render or export keeps the networks it finished, and a retry does the ones left.

A text the [text provider](ai-providers.md) is still writing (a script, a scene plan, a title) is given up when its job is cancelled: Bardo stops reading and closes the connection instead of waiting for the end. The provider may charge for what it wrote until then, so [Costs](costs.md#spent) counts an estimate of the whole text, which may be more than a text cancelled early cost. A scene plan whose answer arrives just as you cancel is not applied to the project; it is paid, and **Retry** on that job, or **Plan scenes** on the Scenes stage, makes the plan from it without asking the provider again. A version for another channel or a take prompt whose answer arrives just then is not applied either: **Retry** on that job uses it, and so does asking for the same version or prompt again from its stage. Any other text that arrives just then (a script, chapters, a title) is saved as usual.

<a id="cancel-clips"></a>
## Clips already sent

When a clip job (or a bridge) has clips at a provider, **Cancel** asks first: it says how many were sent and what of them will still be billed. **Cancel the job** goes ahead, and **Keep it going** changes nothing.

- **Higgsfield's API and BytePlus ModelArk** cancel a clip they have not started. It is not billed, and its cost leaves [Costs](costs.md). **Retry** sends that scene as a new request.
- **A clip they already started**, and any clip sent to **Kling, Google or the Higgsfield plan**, cannot be cancelled: it is made and billed, and its cost stays. **Retry** picks up that same clip and does not send it again. So does **Animate** on the scene, while it still asks for that same clip ([A clip already paid for](clips.md#paid)).
- When the provider does not answer the cancel, Bardo treats the clip as still being made, and **Retry** asks how it went.

Closing Bardo cancels nothing: the clips are picked up the next time it opens.

<a id="retry"></a>
## Retrying

When a provider fails for a passing reason (a connection that could not be made, a busy server, a rate limit), Bardo tries again by itself, up to four attempts in all, waiting longer each time, and the row says which attempt failed. When the failure is lasting, like a missing key or a refused sign-in, the job stops as **Failed**, with what went wrong and **Details**. On a full disk it says so: what was already made is kept, and **Retry** goes on once there is room. One that used up its attempts stops the same way and says to try again in a while: by then nothing is trying, and **Retry** starts a new round.

A paid request for text, an image, a voice or music that was sent and got no answer is not tried again by itself: the provider may have done the work and charged for it. The job stops as **Failed** and says so, and [Costs](costs.md#spent) counts an estimate of what it may have cost. See [A paid request got no answer](troubleshooting.md#answer-lost).

A clip request the provider took and that then ended without a clip (failed, cancelled or forgotten there) is not sent again by itself either, since sending it again is a new request. Its scene shows the failure, the job stops as **Failed** once the other scenes are done, and **Retry** is what sends it again ([Clips](clips.md)).

**Retry**, on a failed or cancelled job, queues it again. It goes on from the last point it saved rather than from the start, and an image or clip job does only the scenes it has not delivered: what you did with a delivered image or clip since (rejected it, replaced it) does not bring it back. A clip that **Animate**, or the retry of another job, fetched from a stopped job counts as delivered by that job. When another stopped job holds a clip [already paid for](clips.md#paid) that is the very one a scene of this job asks for, **Retry** fetches it instead of sending the scene again, at no new cost; if the scene changed since, it sends it as usual. A job you started with **Pay again for a new clip**, or with **New clip** in the scene chat, leaves alone the paid clips of jobs started before it and still makes a new one, unless a job you started after it holds the clip: then it fetches that one. An image or clip job is not retried while another job works on the same scenes: wait for that one to end (or, once cancelled, to stop), so that no scene is paid for twice. What such a job still has to pay for is checked like a new job: when the images or clips left would pass the video's [cap](projects.md#mode) or reach a provider's budget, or have no price, the row asks **Continue anyway?** first, counting only what is left. Fix what the failure names first: see [Troubleshooting](troubleshooting.md).

A job a Claude limit stopped says which one: your plan's limit, a plan out of included usage, or an API key out of credits. Nothing was written or billed, and beside **Retry** the row offers the other [Claude route](claude-plan.md#switches) for that job only: **Use the API key for this job** (with its price when Bardo can tell it, and the same **Continue anyway?** question when a budget would be reached) or **Use the Claude plan for this job**. On a plan limit, **Try again after the reset** queues the job for when the limit has reset. A job that ran on the other route says so on its row.

While Gemini writes, a job the [Google route](google-plan.md#switches) stopped works the same way: on your plan's quota or a request the plan can't take it offers **Use the Gemini key for this job**, and when the Gemini key's credit ran out, **Use the Google AI plan for this job**.

A scene plan or image job is not queued again while another scene job of its project is queued, running or still stopping: the two would pay for the same work. And an older scene plan job is not queued again once a newer scene job of the project came after it, since it could replace the plan made since: retry the newer job, or plan again from the [Scenes](scenes.md) stage, which asks first.

The other jobs in which the text provider writes a text (a script, chapters, a thumbnail, a music prompt, metadata, ideas, a version, a narrator's look, a take prompt, a product's sheet) wait for each other too: one is not queued again while another job works on the same thing, or while its own cancelled run is still stopping. A take's test, draft and final count as work on that take, together with its prompt. The stage does not start a new one in those moments either. Wait for it to end, then try again.

<a id="restart"></a>
## Closing Bardo mid-job

Closing Bardo, or the computer, never loses a job. The next time Bardo opens, each running job picks up from the last point it saved, and the attempt it was on does not count against its retries. A job that had already handed work to a provider (a clip being made, an upload being processed) asks the provider how it went rather than paying for it twice. A job that was waiting for the answer to a paid request for text, an image, a voice or music, which cannot be asked about, does not send it again: it stops as **Failed**, as for [a paid request that got no answer](troubleshooting.md#answer-lost), and [Costs](costs.md#spent) counts an estimate of what it may have cost. A job waiting to retry, or waiting for its time, keeps waiting.

<a id="test"></a>
## Test jobs

In [Settings › About](about.md#test-jobs), **Start test job** runs a ten-second countdown that makes nothing and costs nothing, to try progress, cancelling, retrying and closing Bardo mid-job. **Start failing test job** fails on purpose, so you can see an automatic retry and a failure.
