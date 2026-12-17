# Spike: Firecrawl as an optional dossier research source (issue #553)

Date: 2026-12-17. Linked to the topic dossier line (#433) and its research passes (#436). Builds on: [ADR-0037](../adr/0037-web-research-behind-a-port-and-reviewed-before-use.md) (web research behind a port, reviewed before use), [ADR-0055](../adr/0055-a-dossiers-entries-are-marked-sourced-and-reviewed-and-the-script-is-checked-against-them.md) (dossier entries), [ADR-0056](../adr/0056-found-media-come-from-media-banks-with-a-known-licence-and-carry-it-to-every-post.md) (found media), [ADR-0030](../adr/0030-paid-calls-are-sent-once.md) (paid calls sent once), [ADR-0061](../adr/0061-each-kind-of-ai-work-has-a-provider-the-user-chooses.md) (a provider per kind of AI work).

A dossier research pass today is one web research at the text provider (Claude's server-side web search and fetch, or OpenAI's web search tool): the model searches, opens pages and writes notes that name the pages it read. Bardo opens no page itself. The question is whether Firecrawl, with the user's own account, would make those passes better sourced or cheaper, through two candidates:

1. **Firecrawl Alexandria** as a fact source: a catalog of data providers and Firecrawl's own indexes, called through the Firecrawl API.
2. **Firecrawl scrape and crawl** to turn the pages a pass reads into clean markdown.

Everything below was read from Firecrawl's documentation and public catalog on 2026-12-17, and from free, keyless calls to the two free indexes. No paid call was made and no Firecrawl account was created.

## Answers

| Question (#553) | Answer |
| --- | --- |
| Verdict, Firecrawl's free indexes (Research Index, Government Index) | **Go**, as an optional lookup step before each pass, off until the user saves a Firecrawl key. Free per call, strong for science and US law, weak for Brazilian and entertainment topics |
| Verdict, Alexandria's paid provider tools | **No-go for now.** Cheap per call, but each tool has its own inputs, terms to accept in Firecrawl's dashboard and some are paid-plan only, so using them well needs a model choosing tools in a loop Bardo would run. Revisit if real runs show passes missing primary sources the catalog holds |
| Verdict, scrape and crawl | **No-go.** The research providers already read pages at their end; using Firecrawl's pages instead means Bardo running its own tool loop for every text provider, and a page costs the same model tokens either way. Revisit only if real runs show many pages the providers cannot read |
| Self-hosted Firecrawl and Firecrawl Local | Not used. Both are AGPL-3.0 (the repository's `LICENSE`, and `license = "AGPL-3.0"` in `apps/local/Cargo.toml`); neither is embedded or shipped. Nothing in the go above needs them |
| Cost per run, with the go | **Nothing added.** Index lookups use no credits on any plan, including the free plan. A pass's prompt grows by the records it is given (about 2,000 tokens at most), which its ceiling already counts as tokens sent |
| With and without, on real topics | Measured for the indexes only (below). The full comparison (usable entries, share with a primary source, wrong entries, cost) needs paid research runs, so it moves to a real-key check of the lookup slice, after the maintainer's OK |

## What Firecrawl offers today

### The API

`https://api.firecrawl.dev/v2`, a bearer key per team, billed in credits. Endpoints that matter here: `POST /search` (web search, optionally with page content), `POST /scrape`, `POST /crawl`, `POST /map`, the two indexes, and Alexandria through `search` (to find tools) and `scrape` (to run one). An official Rust SDK exists; an adapter needs only plain HTTPS calls.

Credits (the [billing page](https://docs.firecrawl.dev/billing.md)):

| Call | Credits |
| --- | --- |
| Scrape, crawl | 1 per page, plus options (PDF +1 per PDF page, JSON extraction +4, ...) |
| Search | 2 per 10 results, plus 1 per result scraped |
| Map | 1 per call |
| Research Index, Government Index | **0** |
| Alexandria tool discovery | **0** |
| Alexandria tool run | the tool's listed price (examples below) |

Plans (the [pricing page](https://www.firecrawl.dev/pricing)): **Free** 1,000 credits a month, no card, no pay-as-you-go (a request past the allotment gets HTTP 402); Hobby US$ 19 a month for 5,000 credits; Standard US$ 99 for 100,000. Pay-as-you-go comes in US$ 5 steps on paid plans only (1,000 credits on Hobby, 2,000 on Standard), up to a monthly limit the user sets. A key can also carry its own credit limit per day, week or month, set in Firecrawl's dashboard. So a credit costs between about US$ 0.001 and US$ 0.005.

Rate limits on the free plan: 10 requests a minute on scrape, search and map. The indexes have their own: **100 calls a minute** (Research) and **300** (Government) on every plan, and **1,000 calls per index per day** on the Free, Hobby and Standard plans. Without a key, the indexes, search and scrape still answer, capped per IP address per day; this spike reached that cap after about a dozen calls from the container's shared address (`recorded/gov-keyless-cap.json`), which is why Bardo should never rely on keyless use.

Data handling: requests appear in the team's activity logs; zero data retention is an Enterprise option. Search queries and their results pass through Firecrawl's upstream search provider.

### Alexandria

A catalog of data providers that an agent searches for free and runs per call ([docs](https://docs.firecrawl.dev/features/alexandria.md)). A tool is addressed as `provider/capability` and run with `POST /scrape` and `{ "alexandria": { provider, capability, options } }`, up to 10 calls in one request. Every run needs a key (a keyless search with `sources: ["alexandria"]` answered 403, `recorded/alexandria-search-no-key.json`). Some providers need the team's admin to accept their terms in the dashboard first (`THIRD_PARTY_DATA_TERMS_REQUIRED`); some tools are paid-plan only (403 `paid_plan_required`).

Its size depends on where it is read, as the issue expected:

| Where | What it says |
| --- | --- |
| The launch post, 2026-09-29 | "550+ data providers", plus Firecrawl's Research, Developer and Government indexes |
| The catalog's home page, 2026-12-17 | 26 categories whose provider counts add to 2,675; the categories overlap, so that is no total |
| The catalog's provider list (`providers.md`), 2026-12-17 | **515 providers** in 15 groups, 502 of them with a tool count, **2,905 tools** in all |

Coverage leans to US business and finance data: Public records (139 providers), E-commerce (55), Developer (42), Finance (40), Listings (35), Lead gen (30), Health (30). For a video channel's topics, the providers worth noting are Wikipedia through Wikimedia Enterprise (articles, infoboxes, Wikidata; 0 to 1 credit), legislation.gov.uk, Mexico's federal legislation, OECD, Eurostat and the World Bank. **Brazil**: six providers, of which two are fact sources (Banco Central do Brasil open data, 5 credits a call; IBGE's data API); the others are B3, Amazon Brazil, Nuvemshop stores and Reclame Aqui. No provider covers games, film or history as such beyond Wikipedia, the BFI's collections and a few archives.

### The free indexes

Two of Firecrawl's own indexes are free and are also Alexandria tools:

- **Research Index** ([docs](https://docs.firecrawl.dev/features/research.md)): about 43 million paper abstracts, mostly PubMed, bioRxiv and medRxiv, with arXiv for physics, mathematics and computer science. `GET /search/research/papers?query=...&k=...` answers ranked papers with ids (`pmid`, `pmcid`, `doi`, `arxiv`), title, abstract, a passage that matches the query, dates and a score. A paper's passages can be read by id (`GET /search/research/papers/{id}`), also free.
- **Government Index** ([docs](https://docs.firecrawl.dev/features/gov.md)): US federal, state and local statutes, regulations, codes, court opinions and agency publications. `GET /search/gov?query=...&k=...` answers pages with address, title, a snippet and a jurisdiction (`us`, `us-ca`, ...). The docs say plainly that it focuses on US material and that no hits do not mean no law applies.

## The topics

Four topics of the kinds the issue names, each looked up in the index that could plausibly help it, with the free keyless calls (seven answered before the cap; the responses, with long text cut, are in [`firecrawl/recorded/`](firecrawl/recorded/)). *On topic* is the share of results a researcher would open for the topic; *primary* is the share that is a peer-reviewed paper or an official government page.

| Topic | Index | Results | On topic | Primary | What it adds over a web search |
| --- | --- | --- | --- | --- | --- |
| Science: the Chicxulub impact and the dinosaurs' extinction (two queries) | Research | 5 + 8 | 13 of 13 | 13 of 13 (PubMed/PMC, 1994 to 2025; 10 distinct papers) | Peer-reviewed sources found directly, with DOIs, abstracts and a matching passage; a web search usually reaches them through news and encyclopedia pages |
| Law: the FTC's rules for influencer disclosures | Government | 5 | 5 of 5 | 5 of 5 (ftc.gov, one a PDF) | The agency's own guidance first, no blogs or law-firm summaries |
| Law: COPPA and YouTube channels made for kids | Government | 8 | 8 of 8 | 8 of 8 (ftc.gov) | Only **2 distinct pages**: 7 results are one FTC post, 6 of them with a different `?page=` of its comments. Results need folding by address |
| Brazil: the Plano Real (1994) | Government | 8 | 2 of 8 | 8 of 8, but US documents | A 1997 State Department background note and a US trade report; six SEC filings of Brazilian companies that mention the plan in passing. US-only, as documented |
| Brazil: the Plano Real (1994) | Research | 8 | 2 of 8 | 2 of 8 | One arXiv paper on hyperinflation in Brazil, one on Brazilian economic crises; the rest is off topic at scores 0.48 to 0.81 |
| Games: the history of the Metroid series | Research | 8 | 0 of 8 | — | Nothing: game-design and computer-science papers at scores below 0.2. The Government query was cut by the keyless cap; nothing was expected from it |

What this says for the dossier:

- **For science and US law, the indexes give what the dossier wants most:** sources it can call primary, found without wading through secondary pages, which is what makes a fact entry worth confirming.
- **For Brazil, games and most entertainment, they add little or nothing**, and their results look relevant by score when they are not. They should be offered to a pass as leads the model may use or ignore, never as entries.
- **The score does not separate on-topic from off-topic results** across topics (0.81 was off topic for the Plano Real; 0.95 to 0.99 were on topic for Chicxulub). A fixed threshold would cut good results on one topic and keep bad ones on another; the pass's model reading the record is the filter.

What could not be measured without paid runs: how many more usable entries a pass writes with these leads, how many of its entries then name a primary source, and whether it writes any wrong entry from an abstract it did not read further. That is the real-key check of the lookup slice: the same four topics, a Full run each, with and without the lookups, counted by hand on the Research tab.

## Why not the rest

**Alexandria's paid tools.** The price is not the problem (Wikipedia at 0 to 1 credit, Banco Central at 5; a pass's own ceiling is about US$ 2.30). The work is: a tool is useful only with the right `options` for it (an exact Wikipedia title, a Banco Central series code), which needs a model choosing provider, capability and inputs, then reading the answer, then perhaps choosing again. Bardo's research runs at the provider (ADR-0037 point 2) precisely so that Bardo runs no tool loop; adding one for Claude and OpenAI routes alike, with ceilings for tool calls the model decides on, terms the user accepts in another product's dashboard, and paid-plan-only refusals, is a large change for sources the providers' own web search already reaches as pages (Wikipedia, the Banco Central's and IBGE's sites). Worth revisiting if the real-key comparison shows passes failing to reach primary data for a kind of topic the catalog covers.

**Scrape and crawl.** Claude's web fetch and OpenAI's web search already read a page and give the model its text; a page costs its tokens there (and, at OpenAI, one of the research's billed tool calls). Firecrawl's markdown would be cleaner on pages built by JavaScript and it reads PDFs (which ADR-0037 keeps out of a research because the page limit does not cut them), but to give the model Firecrawl's page instead of the provider's, Bardo would have to own the fetch tool, which means the same tool loop as above, for every route. Crawl and map serve whole sites, which a pass never wants. The cost would rise, not fall: the model's tokens for a page are the same, and Firecrawl's credit comes on top.

## The shape of the go

A new domain port beside the web researcher, not a second web researcher: a lookup is a plain query with records back, not a research.

```rust
/// An index of primary sources Bardo can look a topic up in.
pub trait ReferenceIndex: Send + Sync {
    /// Which indexes this adapter answers for.
    fn indexes(&self) -> &[IndexKind];
    /// Looks `query` up and gives up as soon as `stop` asks.
    fn look_up_until(
        &self,
        key: &ApiKey,
        query: &IndexQuery,
        stop: &Stop,
    ) -> Result<Vec<IndexRecord>, ProviderFailure>;
}

pub enum IndexKind { Papers, Government }

pub struct IndexQuery {
    pub index: IndexKind,
    /// The pass's focus, at most 300 characters, web addresses taken out.
    pub text: String,
    /// Records wanted, 1 to 10.
    pub limit: u8,
}

pub struct IndexRecord {
    /// Built by the adapter: a paper's PubMed, PMC, arXiv or DOI address;
    /// a government page's own address.
    pub url: String,
    pub title: String,
    /// The paper's matching passage or the page's snippet, at most 300
    /// characters.
    pub excerpt: String,
    /// The paper's date or none; the page's jurisdiction for the record.
    pub published: Option<String>,
    pub jurisdiction: Option<String>,
}
```

The Firecrawl adapter lives in `bardo-ai` with every other adapter; no Firecrawl type leaves it. It folds records whose addresses differ only by query or fragment (the COPPA case), keeps a paper's address in the order PMC, PubMed, arXiv, DOI, and cuts each excerpt short.

Where it plugs in, in a dossier research run (`crates/app/src/dossier_research.rs`):

1. **Before each pass**, when a Firecrawl key is saved and the index is switched on in *Settings › Dossier*, Bardo looks the pass's focus up in each index (the overview's focus is the topic's title and angle), five records each at most. The records go into the job's checkpoint with the pass, so a job taken up again does not look them up again.
2. **The pass's prompt quotes the records** as leads, under instructions that say they are data from an index and may be off topic, with their addresses. This amends the rule of the dossier spec and ADR-0055 that a pass's prompt holds the topic and one focus and never an address an earlier pass read: that rule keeps a page from being paid for again, and an index record is a new lead. ADR-0055's "no request of a pass is larger than one ADR-0037 already sends" then holds up to the leads. A lead the pass fetches counts against its fetch limit, so the pass's limits and ceiling do not change; the ceiling grows only by the tokens of the quoted records, which it already counts as sent.
3. **The records join the pass's pages read**, with the time of the lookup, so an entry may name a record the pass cited without opening it, as a search result can today (ADR-0037). Bardo still decides what a source is worth: an entry starts *waiting* whatever it names.
4. **A failed lookup never fails the pass.** A 429, a 402 or an outage leaves the pass without leads and the run says so on the Research tab. Lookups are free, so nothing is recorded in Costs; the run's estimate says the lookups are free. An Exhaustive run makes at most 12 lookups, far under the daily 1,000.

What it does not change: the web researcher port, the passes' limits, the media banks (Firecrawl is never one, ADR-0056), and research with no Firecrawl key, which works exactly as today.

## Slices to file

1. **Firecrawl key and the reference index port.** `ReferenceIndex` and its types in `bardo-domain`; the Firecrawl adapter for both indexes in `bardo-ai`, tested against the recordings of this spike; Firecrawl as a provider whose key lives in Windows Credential Manager, entered in *Settings* with a *Test* that makes one free lookup and says it is free; the settings file carries only that a key is ticked; the privacy policy names Firecrawl and what is sent to it (the focus of each pass, the key); an ADR for the port and the lookup rules; guide page and tour.
2. **Index leads in dossier research.** The lookup before each pass, the leads in the pass's prompt and pages read, the checkpoint, *Settings › Dossier* switches per index (on once a key is saved), the Research tab's line on what each run looked up, the spec and ADR-0055's amendment, guide page and tour, Windows checks, and the real-key comparison above as a check that waits for the maintainer's OK to pay for the research runs (Firecrawl's side is free).

## Sources

- [Firecrawl Alexandria, launch post (2026-09-29)](https://firecrawl.dev/blog/alexandria-chatgpt-codex)
- [Firecrawl docs](https://docs.firecrawl.dev): [Alexandria](https://docs.firecrawl.dev/features/alexandria.md), [Research Index](https://docs.firecrawl.dev/features/research.md), [Government Index](https://docs.firecrawl.dev/features/gov.md), [billing](https://docs.firecrawl.dev/billing.md), [rate limits](https://docs.firecrawl.dev/rate-limits.md), [security](https://docs.firecrawl.dev/security.md), [open source or cloud](https://docs.firecrawl.dev/contributing/open-source-or-cloud.md), [Firecrawl Local](https://docs.firecrawl.dev/quickstarts/firecrawl-local.md)
- [Pricing](https://www.firecrawl.dev/pricing)
- [Alexandria catalog](https://alexandria.firecrawl.dev) and its [provider list](https://alexandria.firecrawl.dev/providers.md); provider pages for [Wikipedia](https://alexandria.firecrawl.dev/providers/wikipedia.md) and [Banco Central do Brasil](https://alexandria.firecrawl.dev/providers/bcb-gov-br.md)
- [firecrawl/firecrawl](https://github.com/firecrawl/firecrawl): `LICENSE` (AGPL-3.0) and `apps/local/Cargo.toml`
