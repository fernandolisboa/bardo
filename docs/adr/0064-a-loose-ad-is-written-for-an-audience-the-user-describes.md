# ADR-0064: A loose ad is written for an audience the user describes, not for a channel

- Status: Accepted
- Date: 2026-12-18
- Issue: #412
- Spec: `docs/spec/loose-ads.md`
- Amends: ADR-0038 (point 1: an ad angle is written for a channel or for a loose audience, and approving one for a loose audience creates a loose video and no theme; point 7: the work, the estimate and the cost record are keyed by the angle's target), ADR-0047 (point 2 and the projects spec: a loose video starts from a typed idea or from an approved ad angle)
- Builds on: products, their sheet and claims (ADR-0037), the Brief stage and the ad rules (ADR-0038), the ad script and claims check (ADR-0039), product shots and the product check (ADR-0040 to ADR-0043), the end card (ADR-0044), commercial disclosure (ADR-0045), placement exports (ADR-0046), loose videos and the global library (ADR-0047, #341), project packages (ADR-0048), paid calls sent once (ADR-0030), text jobs at work on the same thing (ADR-0036)

## Context

An ad angle is written for one channel's audience (ADR-0038): its language, country, niche and narrator fill the *Ad angles* template, the decision engine judges the fit against that channel, the jobs, the titles to avoid and the costs are keyed by product and channel, and approving creates a theme in that channel and an ad project of it. A loose video (ADR-0047) has no channel and no theme, holds its own video settings and exports files only; it starts from an idea the user types. So a global product can only be advertised from a channel, and someone with no project open cannot make an ad.

What an angle needs from a channel is small: who the ad speaks to, in which language and country, and with which narrator. What the video needs afterwards is what a loose video already holds itself. Three ways to give an angle its audience without a channel were weighed:

- **The product's own *Who it is for*,** with a language and country picked at each request. No new record, but nothing to key angles by: the titles to avoid, the counts and the latest job would mix every language, and two markets could not keep their angles apart.
- **A loose video made first,** whose settings the angles are written for. It keeps the issue's wording (the loose video's own settings), but leaves a video with no title or brief until an angle is approved, and one more to discard for every angle not taken.
- **A loose audience kept on the product,** the user's description of who the ad speaks to, with its language, country, narrator and the settings a video starts from. Angles are keyed by it as they are by a channel.

## Decision

1. **A loose audience is a record of the global product.** `loose_audience` holds the product (deleted with it), a name unique per product whatever the case (at most 60 characters), *who they are* (at most 500, required, starting as the product's *Who it is for*), a language, a country, an optional global narrator (`ON DELETE SET NULL`) and an optional settings channel (`ON DELETE SET NULL`). Only a global product has audiences: a project's own product cannot reach a loose video. The domain checks the limits and codes, as for every table since products.
2. **An ad angle has one target: a channel or a loose audience.** `ad_angle.channel_id` becomes optional and `audience_id` references `loose_audience` (`ON DELETE CASCADE`, as a channel's does), with a check that exactly one is set (a table rebuild). In the domain, `AdAngle` keeps an `AngleTarget`. Everything ADR-0038 keys by product and channel (the `Work`, the titles to avoid, the counts, the latest job) is keyed by product and target; another audience's angles are other work.
3. **The audience fills the same template.** A loose ad reads the global *Ad angles* template (a loose video uses global templates). The channel's variables are filled from the audience: no channel (a fixed line saying the ad is loose and exported as files), the product's category as the niche, the audience's narrator, language and country, and the audience's *who they are* in place of the product's audience, inside its tag and written as data like every text of the user's. The fixed ad rules follow the instructions as always. The decision engine's state describes a loose ad for that audience instead of a faceless channel; its three questions and the weights are unchanged.
4. **Costs of an audience's angles are the app's.** The estimate and the budget check use the app's keys and budgets (no project stands behind a loose ad), and both calls are recorded under no channel and no video, as a product's research and concept images are. Paid calls are sent once (ADR-0030) as for a channel.
5. **Approving an audience's angle creates a loose ad, and no theme.** In one transaction: a loose video (no channel, no theme; the angle's title; the product's category as its niche, else the product's name; the product; 30 seconds), its video settings started as *New loose video* starts them from the audience's settings channel (its narrator only when global) or a new channel's defaults, then given the audience's language, country and narrator and the angle's text as their angle, and its brief (ADR-0038 point 9). The angle is marked approved and keeps no theme: its video is the one whose brief names it. What approving needs is what it needs in a channel, plus a global product; a settings channel gone or archived since reads as a new channel's defaults.
6. **A loose ad is an ad and a loose video, with nothing of its own.** Every ad stage reads the video's own settings where a channel ad reads its channel's (ADR-0039 to ADR-0046 unchanged); Publish exports only, with the disclosure reminders and the ad review of an export; no version in another language, upload, schedule or past performance.
7. **Moving keeps the ad and leaves the angle with its audience.** *Move to a project* keeps the product, the brief and its claims, and the angle; the video gains the channel and no theme. The angle is not re-keyed to the channel: the channel never avoids or lists angles it did not ask for, and the audience's list shows where the video went.
8. **An audience whose angle has a video stays.** Deleting a loose audience is refused while an approved angle of it has a video, loose or moved, since that video's brief names the angle (`ad_brief.angle_id` cascades from the angle). Otherwise its suggested and discarded angles go with it. Editing it changes only what the next proposal reads.

## Consequences

- A global product can be advertised with no project open and no channel in the profile.
- `ad_angle` is rebuilt; the upgrade tests that roll the schema back past it, and the code that reads an angle's channel, follow the target.
- An approved loose angle has no theme, so code that finds an ad's angle through its theme finds a loose ad's through its brief instead.
- The same product advertised to a channel and to an audience of the same language is proposed, ranked and paid for twice, as two channels are today.
- A project package that holds a moved loose ad carries its angle and audience with the global product (ADR-0048); the audience comes in as a row of the product it belongs to.
- Audiences are not in the settings file or item files; they are in the database and its backups.
