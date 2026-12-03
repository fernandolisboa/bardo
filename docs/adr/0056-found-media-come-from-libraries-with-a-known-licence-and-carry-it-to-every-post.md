# ADR-0056: Found media come from libraries with a known licence and carry it to every post

- Status: Accepted
- Date: 2026-12-03
- Issue: #433
- Spec: `docs/spec/dossier.md`
- Builds on: imported media, AI bridges (ADR-0050), clip edits (ADR-0051), learned styles never download a network's video (ADR-0052), visual styles applied by Bardo (ADR-0032), YouTube data retention and the privacy policy (ADR-0012), the synthetic-content disclosure

## Context

A video about something real is better with real pictures and footage where they exist and may be used: archive photographs, mission footage, a place as it is. Mixing them with generated scenes raises questions that every network and every rights holder cares about. Where may a picture come from? Under which licences can a monetized channel use it and change it? How is its author credited on networks whose post text is short? What may a model do with it? How much of a video can be someone else's material before the networks' rules on reused and unoriginal content apply?

Compliance is the owner's to judge. The product's job is to offer only what it can stand behind, keep the evidence, and say what each licence asks for.

## Decision

1. **Found media come only from media libraries**, behind a domain port (search, download). The built-in adapters are Wikimedia Commons, Openverse, the NASA Image and Video Library, Pexels and Pixabay, each kept to its own documentation and terms: requests a human search makes, its rate limit and caching rule, a User-Agent that names Bardo, and a download only after the user approved the item.
2. **More libraries are data, not code.** A custom library is a description file, in YAML or JSON with the same layout: one search request as an `https` template, the key in a header or the query, JSON Pointers into the response, a map from the library's licence values to Bardo's codes, and the hosts its files come from. It is validated when added and tried with a test search before it can be switched on. A library that needs a sign-in or two requests per result becomes a built-in adapter.
3. **Never from a network, never from a page the research read.** A description that names a host of YouTube, TikTok, Instagram or Facebook, X or Kick, or their media hosts, is refused. The research's pages are text sources only.
4. **A licence Bardo does not know is never offered.** Bardo's licence catalog lists what each code asks for and allows. Public domain, CC0, US federal government works, CC BY and the Pexels and Pixabay licences are offered. CC BY-SA is offered only when the user allows ShareAlike, with a note that it may require the whole video to be shared alike. NonCommercial and NoDerivatives licences are refused: a monetized channel is commercial use, and Bardo always crops, scales and grades. Anything else is unknown and left out. Bardo never assumes fair use.
5. **Each found asset keeps a licence record**, made when it is downloaded and never changed: library, item, page, author, licence and its address, credit line, conditions, dates, size and checksum. What the user brings in that no library offers is a declared import with a basis (publisher's content rules, press kit, permission granted, my own, other), a credit line and a notice, and Bardo keeps the declaration and its time without judging it.
6. **Every post credits what its render shows.** A credits block (a line per item, then the conditions and notices that apply) goes into each network's text. Where the required credits do not fit a network's limit, that network's render ends on a credits card composed by Bardo, and the upload review refuses a post with neither. The export metadata file always carries the full block.
7. **Found media never go to a model that draws.** A found picture or frame is never a reference shot, portrait, place picture, scene chat image or take input, and a clip edit is never offered on a found scene. A found frame goes to a video model only as the start or end frame of a bridge or a continuation, and only when its licence allows changes and it is not a declared import other than the user's own. A generated neighbour can match a found scene's look through a line of text a vision model wrote, never through the picture.
8. **Reuse is shown, not blocked.** The share of a cut's picture time that is found or declared material (except the user's own) is shown at Edit, render review and publish review, with a notice above a threshold (40% unless changed).
9. **Reconstructions in a realistic look are disclosed.** In a video of real facts, a scene marked as a reconstruction of a real event or person, drawn or animated in a photographic look, turns the synthetic-content disclosure on, with the reason.

## Consequences

- Searching is free and needs no Claude key; the paid parts are the media review and the dossier's research.
- Some topics have little open material (most games, films and recent events). Their pictures stay generated, or come in as declared imports under the publisher's own rules, which the user reads.
- Wikimedia Commons's licence metadata is free text and unreliable for files with several licences; such files map to the most restrictive licence they state, or to unknown.
- The credits card adds a few seconds to some networks' renders; a network whose text holds the credits gets none.
- Downloading follows the user's approvals one by one, so a library's limits are met by how Bardo is used, not by a throttle the user has to manage.
- The privacy page grows: search terms go to each library switched on, thumbnails to the review model.
