# ADR-0004: Market data for niche strategy and post-upload tracking

- Status: Accepted
- Date: 2026-09-30

## Context

The Strategy pillar recommends niches and themes for high-CPM markets. There is no public API for CPM by niche and country. The YouTube Analytics API exposes real revenue metrics only for the owner's own monetized channels.

Options considered: a curated local CPM table, a paid market-data provider, and on-demand AI web research.

## Decision

CPM is treated as a **post-upload statistic**, not a pre-upload input.

- **Before upload (Strategy)**: niches and themes are scored on **competition** and **trend**, computed from the YouTube Data API (recent upload volume, view velocity, channel sizes), filtered by the channel's target country and language and, since #857, by the length of its format's videos (the search's `videoDuration`: `short`, under 4 minutes, or `medium`, 4 to 20). Claude proposes candidate themes; JEV ranks them with typed reasons. No CPM table.
- **After upload (tracking)**: a metrics sync job pulls per-publication statistics and aggregates them per channel.
  - YouTube: views, watch time, retention and, for monetized channels, estimated revenue, CPM and RPM (YouTube Analytics API).
  - TikTok and Instagram: views, retention and engagement where the API exposes them. No revenue.
- Over time, JEV also ranks niches by what performed on the user's own channels.

## Consequences

- No invented numbers in the product; every figure has a traceable source.
- YouTube Data API searches are few; results are cached in SQLite and refreshed on demand, not continuously. Since June 1, 2026 YouTube counts them apart ([revision history](https://developers.google.com/youtube/v3/revision_history), [quota costs](https://developers.google.com/youtube/v3/determine_quota_cost), read 2026-12-26): by default a project has 100 `search.list` calls a day, one per page of results, and 10,000 units a day for the calls without a bucket of their own. A niche costs one search and two of those units, so Research counts its cost in searches (#892). Bardo cannot see what else the project searched today, so it never says how many are left.
- A paid provider remains possible later as another adapter behind the same interface.
