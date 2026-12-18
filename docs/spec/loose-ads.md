# Loose ads spec

- Status: Proposed. Defaults chosen on 2026-12-18; each slice may revisit its own details before it starts.
- Date: 2026-12-18
- Parent issue: #412 (tracking issue, linked to the PRD #4 by a line in its body)
- Builds on: marketing videos (`docs/spec/marketing-videos.md`: products, the product sheet and its claims, ad angles, the Brief stage, the ad script and claims check, product shots and the product check, the end card, commercial disclosure, placement exports), projects and loose videos (`docs/spec/projects.md`, ADR-0047, #341), the global library and its items used by reference, paid calls sent once (ADR-0030), text jobs at work on the same thing (ADR-0036), the interface styles (ADR-0053)
- Decision record: ADR-0064 (`docs/adr/0064-a-loose-ad-is-written-for-an-audience-the-user-describes.md`)
- Amends: ADR-0038 (an ad angle is written for a channel or for a loose audience; approving one for a loose audience starts a loose ad, with no theme), ADR-0047 and the projects spec (a loose video starts from a typed idea or from an approved ad angle)

## Goal

An ad video always starts from a channel today: a product's *Ad angles* tab asks for a channel, Claude proposes angles for that channel's audience, and approving one creates the ad in that channel. A loose video (no project, no channel) starts from a typed idea and never takes the ad path (Brief stage, ad script and claims check, product shots, end card, disclosure, placement exports). So someone with no project open, or with no channel that fits the product, cannot make an ad at all.

This feature lets a global product become a **loose ad**: a loose video that is an ad, made for an audience the user describes instead of a channel's, exported as files like every loose video.

## Principles

- **An ad like any other.** A loose ad goes through the same stages, templates, checks and reviews as an ad made in a channel. What changes is only who the angles are written for and where the video lives.
- **A loose video like any other.** It holds its own video settings, exports files, is never uploaded or scheduled, and can move into a project.
- **The audience is the user's to describe.** Without a channel there is no channel audience to read; Bardo never guesses one. The user writes who the ad speaks to, in which language and country.
- **Global items only.** A loose ad advertises a global product and uses global narrators and templates, as every loose video does.
- **Nothing paid twice, nothing hidden.** Proposing and ranking angles for an audience are paid like a channel's, estimated and checked against the app's budgets, and recorded in Costs.

## Vocabulary

Each slice adds its terms to `docs/CONTEXT.md` when it lands.

| Term | Meaning |
| --- | --- |
| **Loose audience** | Who a loose ad of a product speaks to, kept on the global product (*Público avulso* in Portuguese): a name, who they are (starting as the product's own *Who it is for*), a language, a country, an optional global narrator and an optional channel whose settings the ad starts from. A product may have several (for example, students in the United States and students in Brazil); each keeps its own angles. |
| **Loose ad** | A loose video that advertises a product: started by approving an ad angle written for a loose audience. It has a product, a brief and an angle, and no theme. |
| **Angle target** | What an ad angle is written for: one channel, or one loose audience of its product. |

## Loose audiences

- **Where.** On a global product's *Ad angles* tab, the picker that says *For the channel* today becomes **For**: the open project's channels, and, under **No project**, the product's loose audiences and **New audience…**. With *No project* open, the picker lists the audiences only. A project's own product has no audiences (it cannot reach a loose video), and its picker is unchanged.
- **Fields.** Name (required, at most 60 characters, unique per product whatever the case); **Who they are** (required, at most 500 characters, starting as the product's *Who it is for*); language and country (starting as the settings channel's, else a new channel's defaults); **Narrator**: a global narrator or none (starting as the settings channel's when global); **Settings from**: a channel of an active project, or *A new channel's defaults*, as *New loose video* offers.
- **Editing** an audience changes what the next proposal reads; angles already proposed keep their words and their ranking, and a loose ad already started keeps its settings.
- **Deleting** an audience removes its suggested and discarded angles. It is refused while one of its approved angles has a video (loose or moved into a project): the brief of that video names the angle.
- **Not carried** by the settings file (ADR-0014), like angles and briefs: audiences are in the database and its backups. A project package that holds a loose ad moved into the project carries its angle and audience with the global product it carries (ADR-0048).

## Angles for a loose audience

- **The same job.** Proposing and ranking work as for a channel (ADR-0038 points 5 to 8), keyed by product and audience: one `Work` per product and audience, the titles to avoid are that audience's earlier angles, and the counts, the latest job and *Rank angles* are per audience.
- **What the request reads.** The global *Ad angles* template (a loose video uses global templates), filled with the audience in place of the channel: no channel, the product's category as the niche, the audience's narrator, language and country, and the audience's *Who they are* as the product's audience. The fixed ad rules follow the instructions as always, and the audience's text is sent as data, inside its tag, like the product's.
- **What the decision engine reads.** The same three questions; the state describes a loose ad exported as files for the audience the user described, instead of a faceless channel.
- **Costs.** Both calls are estimated and checked against the app's budgets (a loose ad has no project and uses the app's keys), and recorded in Costs under no channel and no video, as a product's research and concept images are.

## Approving: a loose ad

- **Approve and start the ad** on an audience's angle creates, in one transaction, a loose video and its brief, and marks the angle approved:
  - the video has no channel and no theme; its title is the angle's title, its niche the product's category (else the product's name), its product the angle's, its length 30 seconds; its first stage is the Brief;
  - its video settings start as *New loose video* starts them (from the audience's settings channel, its narrator only when global, else a new channel's defaults, with starting graphics no channel uses), then take the audience's language, country and narrator; their angle is the angle's text;
  - its brief starts as an ad's in a channel (ADR-0038 point 9): every confirmed claim copied, the offer, call to action and link from the product.
- **What approving needs** is what it needs in a channel: the angle still a suggestion, the product not archived and global, a confirmed claim on its sheet. A settings channel deleted or archived since is read as *A new channel's defaults*.
- **Opening it.** The approved angle shows **Open the video**, which opens *No project* and the video; Videos lists it with the other loose videos, marked as an ad.
- **Starting from Videos.** With *No project* open, **New ad…** beside *New loose video* lists the global products that have a confirmed claim; picking one opens its *Ad angles* tab for its first audience, or the new audience form when it has none.

## Every stage of a loose ad

- **Brief, script, claims check, scene plan, product shots and product in use, product check, end card, render:** as for an ad in a channel, reading the video's own settings where a channel ad reads its channel's.
- **Publish:** export only, one file target per network (#341). The commercial disclosure follows the product's owner (ADR-0045): each network's export carries its reminder, the claims and the ad review are acknowledged before export, and placement exports (ADR-0046) render every shape.
- **Not offered:** a version in another language (as for every ad, ADR-0038 point 3), uploading, scheduling, past performance (a loose video has no channel).

## Move to a project

- **It stays an ad.** *Move to a project* (#341) keeps the product, the brief with its claims and the angle; the video gains the channel and keeps its own settings. A language or country that differs from the channel's is shown before the move, as for every loose video, and an ad's brief is not reviewed again by the move.
- **The angle stays with its audience.** It is not moved to the channel's angles and is not among the titles that channel avoids; on the audience's list it shows **Moved to *Project › Channel***, and *Open the video* opens that project and the video.
- **The product stays global.** The moved video uses it by reference, as any ad of a project may.

## Not in this feature

- An ad for a project's own product without a project (it cannot reach a loose video; *Make global* first).
- Uploading or scheduling a loose ad; an ad manager.
- Angles written for several audiences or channels at once, or moved between targets.
- Restarting a new video from an approved angle whose video was deleted (not offered for channels either).
- Audiences in the settings file, in item files or shared between products.

## Acceptance

- With *No project* open, a global product with a confirmed claim gets angles for an audience the user describes, and approving one makes a loose ad at its Brief stage, without any channel existing in the profile.
- The angle request and the ranking read the audience (who they are, language, country, narrator) and no channel; the fixed ad rules are there; both calls are in Costs under no channel and no video.
- A loose ad goes through every ad stage and exports for every network with its disclosure reminder and placement exports; it never uploads or schedules.
- *Move to a project* keeps it an ad with its brief, claims and angle; the angle stays on its audience marked as moved.
- A project's own product offers no audience; an audience with an approved angle whose video exists cannot be deleted.
- Ad angles of channels work as before.
- Guide pages and tours updated in the same PR as each screen change (coverage test in `crates/app/src/guide.rs`), pt-BR and en-US, in every interface style and theme; new terms in `docs/CONTEXT.md`; both change logs.

## Slices

In order; they share the ad angle table and the *Ad angles* tab, so one runs at a time. Each is a sub-issue of #412, in a fresh thread.

1. **Loose audiences and their angles, up to a loose ad at its Brief stage**: the `loose_audience` table and the rebuilt `ad_angle` (a channel or an audience), the domain's angle target, the jobs keyed by product and audience (template, decision engine state, costs), the *For* picker with audiences, the audience form (new, edit, delete and its refusal), approving into a loose ad with its settings and brief, *Open the video*; guide page and tour.
2. **A loose ad through Publish and into a project** (after 1): every ad stage on a loose ad (ad script and claims check, scene plan and product shots, product check, end card, export with disclosure reminders and the ad review, placement exports), *New ad…* on Videos with *No project* open, the ad mark in the loose video list, *Move to a project* keeping it an ad with its angle marked *Moved to*, project packages carrying the angle and audience; guide pages and tours.
