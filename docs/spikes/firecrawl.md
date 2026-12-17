# Spike: Firecrawl as an optional dossier research source (issue #553)

Date: 2026-12-17. Linked to the topic dossier line (#433) and its research passes (#436). Builds on: [ADR-0037](../adr/0037-web-research-behind-a-port-and-reviewed-before-use.md) (web research behind a port, reviewed before use), [ADR-0055](../adr/0055-a-dossiers-entries-are-marked-sourced-and-reviewed-and-the-script-is-checked-against-them.md) (dossier entries), [ADR-0056](../adr/0056-found-media-come-from-media-banks-with-a-known-licence-and-carry-it-to-every-post.md) (found media), [ADR-0030](../adr/0030-paid-calls-are-sent-once.md) (paid calls sent once), [ADR-0061](../adr/0061-each-kind-of-ai-work-has-a-provider-the-user-chooses.md) (a provider per kind of AI work).

A dossier research pass today is one web research at the text provider (Claude's server-side web search and fetch, or OpenAI's web search tool): the model searches, opens pages and writes notes that name the pages it read. Bardo opens no page itself. The question is whether Firecrawl, with the user's own account, would make those passes better sourced or cheaper, through two candidates:

1. **Firecrawl Alexandria** as a fact source: a catalog of data providers and Firecrawl's own indexes, called through the Firecrawl API.
2. **Firecrawl scrape and crawl** to turn the pages a pass reads into clean markdown.

Everything below was read from Firecrawl's documentation and public catalog on 2026-12-17, and from free, keyless calls to the two free indexes. No paid call was made and no Firecrawl account was created.

## Answers

| Question (#553) | Answer |
| --- | --- |
| Verdict, Firecrawl's free indexes (Research Index, Government Index) | **Go**, as an optional lookup step before each pass, off until the user saves a Firecrawl key. Free per call. Strong for science and US law; for Brazil the Government Index reaches official text only where it was filed with a US agency, and the Research Index adds little; nothing for games |
| Verdict, Alexandria's paid provider tools | **No-go for now.** Cheap per call, but each tool has its own inputs, terms to accept in Firecrawl's dashboard and some are paid-plan only, so using them well needs a model choosing tools in a loop Bardo would run. Revisit if real runs show passes missing primary sources the catalog holds |
| Verdict, scrape and crawl | **No-go.** The research providers already read pages at their end; using Firecrawl's pages instead means Bardo running its own tool loop for every text provider, and a page costs the same model tokens either way. Revisit only if real runs show many pages the providers cannot read |
| Self-hosted Firecrawl and Firecrawl Local | Not used. Both are AGPL-3.0 (the repository's `LICENSE`, and `license = "AGPL-3.0"` in `apps/local/Cargo.toml`); neither is embedded or shipped. Nothing in the go above needs them |
| Cost per run, with the go | **Nothing at Firecrawl**: index lookups use no credits on any plan, including the free plan. **A little more at the text provider**: the leads make each pass's request larger, capped at 2,500 tokens, and ADR-0037's ceiling counts what is sent once more at every step and in each cache write, so a pass's ceiling grows by about 40,000 tokens, most of them cache reads (a few US cents at the main model's prices). A real pass grows by far less |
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

Rate limits on the free plan: 10 requests a minute on scrape, search and map. The indexes have their own: **100 calls a minute** (Research) and **300** (Government) on every plan, and **1,000 calls per index per day** on the Free, Hobby and Standard plans. Without a key, the indexes, search and scrape still answer, capped per IP address per day; this spike reached that cap after about a dozen calls from a shared IP address (`recorded/gov-keyless-cap.json`), which is why Bardo should never rely on keyless use.

Data handling: an index lookup sends Firecrawl the query, the key and the caller's IP address, and requests appear in the team's activity logs; zero data retention is an Enterprise option. (Web search, which the go does not use, also passes queries to Firecrawl's upstream search provider.)

### Alexandria

A catalog of data providers that an agent searches for free and runs per call ([docs](https://docs.firecrawl.dev/features/alexandria.md)). A tool is addressed as `provider/capability` and run with `POST /scrape` and `{ "alexandria": { provider, capability, options } }`. A search or scrape with `domainTools: true` also matches tools to a website (the catalog's site connectors), free to match. Every run needs a key (a keyless search with `sources: ["alexandria"]` answered 403, `recorded/alexandria-search-no-key.json`). Some providers need the team's admin to accept their terms in the dashboard first (`THIRD_PARTY_DATA_TERMS_REQUIRED`); some tools are paid-plan only (403 `paid_plan_required`).

Its size depends on where it is read, as the issue expected:

| Where | What it says |
| --- | --- |
| The launch post, 2026-09-29 | "550+ data providers", plus Firecrawl's Research, Developer and Government indexes |
| The catalog's home page, 2026-12-17 | 26 categories whose provider counts add to 2,675; the categories overlap, so that is no total |
| The catalog's provider list (`providers.md`), 2026-12-17 | **502 providers** in 15 groups, **2,905 tools** in all |

Coverage leans to US business and finance data: Public records (139 providers), E-commerce (55), Developer (42), Finance (40), Listings (35), Lead gen (30), Health (30). For a video channel's topics, the providers worth noting are Wikipedia through Wikimedia Enterprise (articles, infoboxes, Wikidata; 0 to 1 credit), legislation.gov.uk, Mexico's federal legislation, OECD, Eurostat and the World Bank. **Brazil**: six providers, of which two are fact sources (Banco Central do Brasil open data, 5 credits a call; IBGE's data API); the others are B3, Amazon Brazil, Nuvemshop stores and Reclame Aqui. No provider covers games, film or history as such beyond Wikipedia, the BFI's collections and a few archives.

### The free indexes

Two of Firecrawl's own indexes are free and are also Alexandria tools:

- **Research Index** ([docs](https://docs.firecrawl.dev/features/research.md)): about 43 million paper abstracts, mostly PubMed, bioRxiv and medRxiv, with arXiv for physics, mathematics and computer science. `GET /search/research/papers?query=...&k=...` answers ranked papers with ids (`pmid`, `pmcid`, `doi`, `arxiv`), title, abstract, a passage that matches the query, dates and a score. A paper's passages can be read by id (`GET /search/research/papers/{id}`), also free. The passage comes only with papers whose full text Firecrawl may read; for the others only the abstract does.
- **Government Index** ([docs](https://docs.firecrawl.dev/features/gov.md)): US federal, state and local statutes, regulations, codes, court opinions and agency publications. `GET /search/gov?query=...&k=...` answers pages with address, title, a snippet and a jurisdiction (`us`, `us-ca`, ...). The docs say plainly that it focuses on US material and that no hits do not mean no law applies.

## The topics

Four topics of the kinds the issue names, each looked up in the index that could plausibly help it, with the free keyless calls (seven answered before the cap; the responses, with long text cut, are in [`firecrawl/recorded/`](firecrawl/recorded/)). Every query was in English. *On topic* counts the results a researcher would open for the topic; *primary* counts those of them that are a research paper (peer-reviewed or a preprint) or a government's own publication.

| Topic | Index | Results | On topic | On topic and primary | What it adds over a web search |
| --- | --- | --- | --- | --- | --- |
| Science: the Chicxulub impact and the dinosaurs' extinction (two queries) | Research | 5 + 8 | 13 of 13 | 13 of 13 (10 distinct PubMed/PMC papers, 1994 to 2025) | Peer-reviewed sources found directly, with DOIs, abstracts and, for most, a matching passage; a web search usually reaches them through news and encyclopedia pages |
| Law: the FTC's rules for influencer disclosures | Government | 5 | 5 of 5 | 5 of 5 (ftc.gov, one a PDF) | The agency's own guidance first, for this query |
| Law: COPPA and YouTube channels made for kids | Government | 8 | 8 of 8 | 1 distinct page | 7 results are one FTC post, 6 of them with a different `?page=` of its public comments; the 8th is one comment. Results need folding, and comments under an official page are not the agency's word |
| Brazil: the Plano Real (1994) | Government | 8 | 6 of 8 | 6 of 8 | Four exhibits of the Federative Republic of Brazil's own annual reports to the SEC (Form 18-K), which describe the plan; a 1997 State Department background note; a US trade report on Mercosur. The other two are SEC filings of two Brazilian companies. US-held documents only, as documented |
| Brazil: the Plano Real (1994) | Research | 8 | 2 of 8 | 2 of 8 (one PMC paper, one arXiv preprint) | The rest is off topic at scores 0.48 to 0.81 |
| Games: the history of the Metroid series | Research | 8 | 0 of 8 | — | Nothing: game-design and computer-science papers at scores below 0.2. The Government query was cut by the keyless cap; nothing was expected from it |

What this says for the dossier:

- **For science and US law, the indexes give what the dossier wants most:** sources it can call primary, found without wading through secondary pages, which is what makes a fact entry worth confirming.
- **For Brazil they help only through US-held documents** (the Republic's own SEC reports are good sources for an economic topic), and **for games and most entertainment they add nothing.** Their results should be offered to a pass as leads the model may use or ignore, never as entries.
- **The Research Index's score separates poorly between 0.5 and 0.8** (0.81 was off topic for the Plano Real; the on-topic Chicxulub papers scored 0.946 to 0.99), but nothing on topic scored under 0.3 and every Metroid result did. A floor of 0.3 drops the hopeless lookups; above it the pass's model reading the record is the filter. The Government Index gives no score.
- **Language is untested.** Every query was in English; the Research Index's abstracts are in English and the Government Index is US material. A pass's focus can be in Portuguese (a question the user wrote, a pt-BR channel's topic). The lookup slice measures a Portuguese focus sent as is against one put into English by the planning call, which already writes the questions, before choosing.

What could not be measured without paid runs: how many more usable entries a pass writes with these leads, how many of its entries then name a primary source, and whether it writes any wrong entry from an abstract it did not read further. That is the real-key check of the lookup slice: the same four topics, a Full run each, with and without the lookups, counted by hand on the Research tab.

## Why not the rest

**Alexandria's paid tools.** The price is not the problem (Wikipedia at 0 to 1 credit, Banco Central at 5; a pass's own ceiling is about US$ 2.30). The work is: a tool is useful only with the right `options` for it (an exact Wikipedia title, a Banco Central series code), which needs a model choosing provider, capability and inputs, then reading the answer, then perhaps choosing again. Bardo's research runs at the provider (ADR-0037 point 2) precisely so that Bardo runs no tool loop; adding one for Claude and OpenAI routes alike, with ceilings for tool calls the model decides on, terms the user accepts in another product's dashboard, and paid-plan-only refusals, is a large change for sources the providers' own web search already reaches as pages (Wikipedia, the Banco Central's and IBGE's sites). Worth revisiting if the real-key comparison shows passes failing to reach primary data for a kind of topic the catalog covers.

**Scrape and crawl.** Claude's web fetch and OpenAI's web search already read a page and give the model its text; a page costs its tokens there (and, at OpenAI, one of the research's billed tool calls). Firecrawl's markdown would be cleaner on pages built by JavaScript and it reads PDFs (which ADR-0037 keeps out of a research because the page limit does not cut them), but to give the model Firecrawl's page instead of the provider's, Bardo would have to own the fetch tool, which means the same tool loop as above, for every route. Crawl and map serve whole sites, which a pass never wants. The cost would rise, not fall: the model's tokens for a page are the same, and Firecrawl's credit comes on top.

**Self-hosting.** Firecrawl Local and a self-hosted Firecrawl scrape on the user's machine but have no index of their own; Firecrawl Local passes every other route, the indexes included, on to Firecrawl Cloud. So pointing the adapter at a local address would gain nothing for the go, and the adapter talks to Firecrawl Cloud only.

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
    /// Built by the adapter: a paper's PMC, PubMed, arXiv or DOI address;
    /// a government page's own address. Always `https`, at most 300
    /// characters.
    pub url: String,
    /// At most 200 characters, web addresses taken out.
    pub title: String,
    /// The paper's matching passage, else its abstract, or the page's
    /// snippet: at most 300 characters, web addresses taken out.
    pub excerpt: String,
    /// The paper's date or none; the page's jurisdiction for the record.
    pub published: Option<String>,
    pub jurisdiction: Option<String>,
}
```

The Firecrawl adapter lives in `bardo-ai` with every other adapter; no Firecrawl type leaves it. It drops a paper scored under 0.3, folds records that have the same address up to the query and the same title (the COPPA case; a site that tells documents apart by `?id=` gives them different titles), keeps a paper's address in the order PMC, PubMed, arXiv, DOI, and cuts titles and excerpts to their caps. A record whose address is not `https` is dropped. A record that is a PDF keeps its title and excerpt but loses its address, since ADR-0037 keeps PDFs out of a research (the page limit does not cut them, so a PDF fetch could pass the ceiling); it is a lead the pass may search for, not a page to open.

Where it plugs in, in a dossier research run (`crates/app/src/dossier_research.rs`):

1. **Before each pass**, when a Firecrawl key is saved and the index is switched on in *Settings › Dossier*, Bardo looks the pass's focus up in each index (the overview's focus is the topic's title and angle), five records each at most. The records go into the job's checkpoint in a field of their own, saved before the pass is sent, so a job stopped during the pass does not look them up again.
2. **The pass's prompt quotes the records** as leads, at most 2,500 tokens in all, under instructions that say they come from an index, may be off topic and are data, with their addresses. This amends ADR-0055 point 3: a pass's prompt still never holds an earlier pass's notes or the addresses it read, and now may hold the addresses of index records, which the provider may fetch, which is the point. A lead the pass opens counts against its fetch limit. The leads' size is added to the sample request from which a run's ceiling is counted (`dossier_research_calls`), so the ceiling holds; it grows as the *Answers* table says.
3. **Records whose address the pass's notes or their citations name join its pages read**, with no read time (`read_at: None`, as for a search result the notes cite, ADR-0037), so an entry may name a record the pass cited without opening it. A record the notes do not cite does not join, so the writing call cannot hang an entry on an off-topic lead it never saw. The room counted for a pass's list of pages (`PAGES_LIST_TOKENS`) grows by the ten records. Bardo still decides what a source is worth: every entry starts *suggested*.
4. **What an index says is data, as what a page says** (ADR-0037 point 7 and ADR-0055's consequences, both amended): titles and excerpts come from pages Bardo did not choose, comments and reproductions included, and go into a call that has search and fetch. They can at worst send the pass to search or open something else, within its limits, and anything it writes from them waits for the user's review.
5. **A failed lookup never fails the pass.** A 429, a 402 or an outage leaves the pass without leads and the run says so on the Research tab. Lookups are free, so nothing is recorded in Costs; the run's estimate says the lookups are free. An Exhaustive run makes at most 12 lookups, far under the daily 1,000. If Firecrawl ever bills the indexes, the lookup needs a ceiling like any paid call before it may run again; the free *Test* in Settings is where a change of terms first shows.
6. **It is an addition to research, not a provider choice** (ADR-0061): it works the same whichever provider and route the research uses, Claude or OpenAI.

What it does not change: the web researcher port, the passes' limits, the media banks (Firecrawl is never one, ADR-0056), and research with no Firecrawl key, which works exactly as today.

## Slices to file

1. **The reference index port and the Firecrawl adapter.** `ReferenceIndex` and its types in `bardo-domain`; the Firecrawl adapter for both indexes in `bardo-ai`, with the floor, folding, caps, `https` and PDF rules above, tested against the recordings of this spike; `Firecrawl` in the provider list; an ADR for the port and the lookup rules. No screen yet, so no guide page, tour or privacy change.
2. **Index leads in dossier research.** The Firecrawl key in Windows Credential Manager, entered in *Settings* with a *Test* that makes one free lookup and says it is free; *Settings › Dossier* switches per index, on once a key is saved; both travel in the settings file (the key only as ticked); the lookup before each pass, the leads in the pass's prompt, cited records in pages read, the checkpoint field, the ceiling sample and the pages room; the Research tab's line on what each run looked up; the dossier spec and the amendments of ADR-0037 point 7 and ADR-0055 point 3 and consequences; the privacy policy naming Firecrawl and what a lookup sends (the pass's focus, the key, the IP address); a cassette for the lookup in the regression pass (ADR-0059, ADR-0061 point 11); guide page and tour; Windows checks; and a real-key check: the four topics of this spike, a Full run each, with and without the lookups, a Portuguese focus included, counted by hand on the Research tab. That check waits for the maintainer's OK to pay for the research runs (Firecrawl's side is free); if it shows no gain, the switches ship off and the line is revisited.

## Sources

- [Firecrawl Alexandria, launch post (2026-09-29)](https://firecrawl.dev/blog/alexandria-chatgpt-codex)
- [Firecrawl docs](https://docs.firecrawl.dev): [Alexandria](https://docs.firecrawl.dev/features/alexandria.md), [Research Index](https://docs.firecrawl.dev/features/research.md), [Government Index](https://docs.firecrawl.dev/features/gov.md), [billing](https://docs.firecrawl.dev/billing.md), [rate limits](https://docs.firecrawl.dev/rate-limits.md), [security](https://docs.firecrawl.dev/security.md), [open source or cloud](https://docs.firecrawl.dev/contributing/open-source-or-cloud.md), [Firecrawl Local](https://docs.firecrawl.dev/quickstarts/firecrawl-local.md)
- [Pricing](https://www.firecrawl.dev/pricing)
- [Alexandria catalog](https://alexandria.firecrawl.dev) and its [provider list](https://alexandria.firecrawl.dev/providers.md); provider pages for [Wikipedia](https://alexandria.firecrawl.dev/providers/wikipedia.md) and [Banco Central do Brasil](https://alexandria.firecrawl.dev/providers/bcb-gov-br.md)
- [firecrawl/firecrawl](https://github.com/firecrawl/firecrawl): `LICENSE` (AGPL-3.0) and `apps/local/Cargo.toml`
