//! Firecrawl's two free indexes of primary sources (ADR-0063, spike in
//! `docs/spikes/firecrawl.md`): the Research Index of papers
//! (`GET /v2/search/research/papers`) and the Government Index of US
//! statutes, regulations, court opinions and agencies' publications
//! (`GET /v2/search/gov`). Both take `query` and `k`, cost no credits on
//! any plan, and are called with the user's own bearer key: Bardo never
//! relies on Firecrawl's keyless allowance, which a shared address uses up
//! within a dozen calls.
//!
//! No Firecrawl type leaves this module. What comes back is folded into
//! domain records under the spike's rules:
//!
//! - a paper scored under [`PAPER_SCORE_FLOOR`] is dropped: nothing on
//!   topic scored that low in the recordings, and every result of a
//!   hopeless lookup did. A paper without a numeric score is dropped too,
//!   so a change of Firecrawl's answer cannot let every result through;
//! - a paper's address is its PubMed Central, else PubMed, else arXiv,
//!   else DOI address (the first id of those kinds that makes a usable
//!   address), and its excerpt is the passage that matches the
//!   query (only papers whose full text Firecrawl may read have one),
//!   else the abstract;
//! - records with the same address up to its query and the same title,
//!   once a site's name after a last ` | ` is set aside, are one record
//!   (the many pages of one post's public comments); the address compared
//!   is the one the index gave, also for a PDF that loses it;
//! - a record whose address is not `https` is dropped, and a PDF keeps its
//!   title and excerpt but loses its address (ADR-0037 keeps PDFs out of
//!   a research);
//! - a refusal or an outage maps to the usual failure kinds, and a lookup
//!   is never sent again by itself.

use std::io::Read;
use std::time::Duration;

use bardo_domain::{
    ApiKey, IndexKind, IndexQuery, IndexRecord, Provider, ProviderFailure, ProviderFailureKind,
    ReferenceIndex, Stop,
};
use serde_json::Value;

use crate::http::{GIVEN_UP_UNSENT, HttpRequest, HttpResponse, Transport, UreqTransport};
use crate::idle::Watched;

const BASE: &str = "https://api.firecrawl.dev/v2";

/// Papers the Research Index scores under this are dropped.
pub const PAPER_SCORE_FLOOR: f64 = 0.3;

/// The lookup `query` makes.
pub fn lookup_request(key: &ApiKey, query: &IndexQuery) -> HttpRequest {
    let path = match query.index() {
        IndexKind::Papers => "search/research/papers",
        IndexKind::Government => "search/gov",
    };
    let params = form_urlencoded::Serializer::new(String::new())
        .append_pair("query", query.text())
        .append_pair("k", &query.limit().to_string())
        .finish();
    HttpRequest::get(format!("{BASE}/{path}?{params}"))
        .header("authorization", format!("Bearer {}", key.expose()))
}

/// The records of a successful answer to `query`, at most its limit.
pub fn parse_lookup(query: &IndexQuery, body: &Value) -> Result<Vec<IndexRecord>, ProviderFailure> {
    if body["success"].as_bool() != Some(true) {
        let said = body["error"].as_str().map(one_line).unwrap_or_default();
        return Err(unexpected(&format!(
            "the answer does not say it succeeded{}{said}",
            if said.is_empty() { "" } else { ": " }
        )));
    }
    let records = match query.index() {
        IndexKind::Papers => {
            let results = body["results"]
                .as_array()
                .ok_or_else(|| unexpected("the answer holds no list of papers"))?;
            results.iter().filter_map(paper).collect::<Vec<_>>()
        }
        IndexKind::Government => {
            let data = &body["data"];
            // Asked with `sources`, the index answers under `gov`; without,
            // under `web`, as recorded. Either is read.
            let lists: Vec<&Vec<Value>> = [&data["gov"], &data["web"]]
                .into_iter()
                .filter_map(Value::as_array)
                .collect();
            if lists.is_empty() {
                return Err(unexpected("the answer holds no list of pages"));
            }
            lists.into_iter().flatten().filter_map(page).collect()
        }
    };
    let mut folded = fold(records);
    folded.truncate(usize::from(query.limit()));
    Ok(folded)
}

/// A paper as a record with the address it is folded by, or `None` when
/// it falls under the floor or cannot be a lead.
fn paper(result: &Value) -> Option<(String, IndexRecord)> {
    let score = result["score"].as_f64()?;
    if score.is_nan() || score < PAPER_SCORE_FLOOR {
        return None;
    }
    let excerpt = [&result["passage"], &result["abstract"]]
        .into_iter()
        .filter_map(Value::as_str)
        .find(|text| !text.trim().is_empty())
        .unwrap_or_default();
    let title = result["title"].as_str().unwrap_or_default();
    let published = result["createdDate"].as_str();
    // The first address the record takes: one that is too long or
    // malformed gives way to the next.
    paper_addresses(&result["ids"]).find_map(|url| {
        let record = IndexRecord::new(Some(&url), title, excerpt, published, None)?;
        Some((place(&url), record))
    })
}

/// A paper's addresses in the order they are preferred: PubMed Central,
/// PubMed, arXiv, DOI, every id of each kind in turn. An id that does not
/// look like one of its kind is passed over.
fn paper_addresses(ids: &Value) -> impl Iterator<Item = String> + '_ {
    let all = move |name: &'static str| {
        let listed = match &ids[name] {
            Value::Array(list) => list.iter().filter_map(Value::as_str).collect(),
            Value::String(id) => vec![id.as_str()],
            _ => Vec::new(),
        };
        listed
            .into_iter()
            .map(str::trim)
            .filter(|id| !id.is_empty())
    };
    let pmc = all("pmcid")
        .filter(|id| {
            id.strip_prefix("PMC").is_some_and(|digits| {
                !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit())
            })
        })
        .map(|id| format!("https://pmc.ncbi.nlm.nih.gov/articles/{id}/"));
    let pubmed = all("pmid")
        .filter(|id| id.chars().all(|c| c.is_ascii_digit()))
        .map(|id| format!("https://pubmed.ncbi.nlm.nih.gov/{id}/"));
    let arxiv = all("arxiv")
        .filter(|id| {
            id.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '/' | '-'))
                && !id.contains("..")
                && !id.starts_with('/')
        })
        .map(|id| format!("https://arxiv.org/abs/{id}"));
    let doi = all("doi")
        .filter(|id| id.starts_with("10.") && id.contains('/'))
        .map(|id| format!("https://doi.org/{}", doi_path(id)));
    pmc.chain(pubmed).chain(arxiv).chain(doi)
}

/// A DOI as an address path: what is not plainly safe in one is escaped.
fn doi_path(doi: &str) -> String {
    let mut path = String::new();
    for byte in doi.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~/()".contains(&byte) {
            path.push(char::from(byte));
        } else {
            path.push_str(&format!("%{byte:02X}"));
        }
    }
    path
}

/// A government page as a record with the address it is folded by, or
/// `None` when it cannot be a lead.
fn page(result: &Value) -> Option<(String, IndexRecord)> {
    let url = result["url"].as_str()?.trim();
    let title = result["title"].as_str().unwrap_or_default();
    let excerpt = result["description"].as_str().unwrap_or_default();
    let jurisdiction = result["jurisdiction"].as_str();
    if !url.starts_with("https://") {
        return None;
    }
    let pdf = is_pdf(url);
    // A PDF's address is checked like any other before it is let go, so a
    // record the domain would refuse is not kept by losing it.
    let record = IndexRecord::new(Some(url), title, excerpt, None, jurisdiction)?;
    let record = if pdf {
        IndexRecord::new(None, title, excerpt, None, jurisdiction)?
    } else {
        record
    };
    Some((place(url), record))
}

/// Whether `url`'s path names a PDF.
fn is_pdf(url: &str) -> bool {
    let path = url.split(['?', '#']).next().unwrap_or_default();
    path.to_ascii_lowercase().ends_with(".pdf")
}

/// Records with the same address up to its query and the same title, a
/// site's name aside, folded into the first of them. Each comes with the
/// address the index gave it, which a PDF's record no longer holds.
fn fold(records: Vec<(String, IndexRecord)>) -> Vec<IndexRecord> {
    let mut kept: Vec<(String, String, IndexRecord)> = Vec::new();
    for (place, record) in records {
        let title = title_key(record.title(), record.excerpt());
        if kept
            .iter()
            .any(|(kept_place, kept_title, _)| *kept_place == place && *kept_title == title)
        {
            continue;
        }
        kept.push((place, title, record));
    }
    kept.into_iter().map(|(_, _, record)| record).collect()
}

/// An address up to its query or fragment, its host in lowercase and
/// without a last `/`.
fn place(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or_default();
    let (scheme_host, rest) = match path.strip_prefix("https://") {
        Some(rest) => match rest.find('/') {
            Some(at) => (&rest[..at], &rest[at..]),
            None => (rest, ""),
        },
        None => (path, ""),
    };
    format!(
        "{}{}",
        scheme_host.to_ascii_lowercase(),
        rest.trim_end_matches('/')
    )
}

/// A title as records are compared by: in lowercase, without the site's
/// name after a last ` | `. A record with no title is told apart by its
/// excerpt.
fn title_key(title: &str, excerpt: &str) -> String {
    let title = title.trim();
    let title = match title.rsplit_once(" | ") {
        Some((before, _)) if !before.trim().is_empty() => before.trim(),
        _ => title,
    };
    if title.is_empty() {
        return format!("\u{0}{}", excerpt.to_lowercase());
    }
    title.to_lowercase()
}

fn unexpected(detail: &str) -> ProviderFailure {
    ProviderFailure::new(ProviderFailureKind::Unexpected, detail)
}

/// The longest message of Firecrawl's passed on.
const MAX_DETAIL_CHARS: usize = 300;

/// `text` on one line, cut at [`MAX_DETAIL_CHARS`].
fn one_line(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= MAX_DETAIL_CHARS {
        return line;
    }
    let mut cut: String = line.chars().take(MAX_DETAIL_CHARS).collect();
    cut.push('…');
    cut
}

/// A refused or failed answer as a failure: its kind as a key check
/// reads the status, its detail the status and Firecrawl's own words
/// (`{"success": false, "error": "..."}`) on one line.
fn refusal(response: &HttpResponse) -> ProviderFailure {
    let mut failure = crate::key_check::failure(Provider::Firecrawl, response);
    let said = serde_json::from_str::<Value>(&response.body)
        .ok()
        .and_then(|body| body["error"].as_str().map(one_line))
        .filter(|said| !said.is_empty());
    failure.detail = match said {
        Some(said) => format!("HTTP {}: {said}", response.status),
        None => format!("HTTP {}", response.status),
    };
    failure
}

/// The largest answer read: ten records with their abstracts and passages
/// take a few tens of kilobytes.
const MAX_ANSWER_BYTES: u64 = 1024 * 1024;

/// Looks topics up in Firecrawl's free indexes over HTTPS.
pub struct FirecrawlIndexes<T = Watched<UreqTransport>> {
    transport: T,
}

impl FirecrawlIndexes {
    /// The Research Index gives up on its side after 5 seconds; a slow
    /// connection gets the rest.
    pub const TIMEOUT: Duration = Duration::from_secs(20);

    /// Waits for the answer on a thread of its own, so a stop asked while
    /// it is awaited gives it up at once.
    pub fn new() -> Self {
        Self::with_transport(Watched::new(
            UreqTransport::new(Self::TIMEOUT),
            Self::TIMEOUT,
        ))
    }
}

impl Default for FirecrawlIndexes {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Transport> FirecrawlIndexes<T> {
    pub fn with_transport(transport: T) -> Self {
        Self { transport }
    }

    pub fn transport(&self) -> &T {
        &self.transport
    }
}

impl<T: Transport> ReferenceIndex for FirecrawlIndexes<T> {
    fn indexes(&self) -> &[IndexKind] {
        &IndexKind::ALL
    }

    fn look_up_until(
        &self,
        key: &ApiKey,
        query: &IndexQuery,
        stop: &Stop,
    ) -> Result<Vec<IndexRecord>, ProviderFailure> {
        if stop.asked() {
            return Err(ProviderFailure::new(
                ProviderFailureKind::Unreachable,
                GIVEN_UP_UNSENT,
            ));
        }
        let given_up = || {
            ProviderFailure::new(
                ProviderFailureKind::Unreachable,
                "given up while the answer was awaited",
            )
        };
        // A lookup is free and reads only, so a lost answer costs nothing:
        // it fails as unreachable, and nothing sends it again by itself.
        let streamed = self
            .transport
            .send_streamed_until(&lookup_request(key, query), stop)
            .map_err(|error| {
                if stop.asked() && !error.never_left() {
                    given_up()
                } else {
                    ProviderFailure::new(ProviderFailureKind::Unreachable, error.0)
                }
            })?;
        let mut bytes = Vec::new();
        let read = streamed
            .body
            .take(MAX_ANSWER_BYTES + 1)
            .read_to_end(&mut bytes);
        if stop.asked() {
            return Err(given_up());
        }
        read.map_err(|error| {
            ProviderFailure::new(ProviderFailureKind::Unreachable, error.to_string())
        })?;
        if bytes.len() as u64 > MAX_ANSWER_BYTES {
            return Err(unexpected("the answer is over 1 MiB"));
        }
        let response = HttpResponse {
            status: streamed.status,
            headers: streamed.headers,
            body: String::from_utf8_lossy(&bytes).into_owned(),
        };
        if !(200..=299).contains(&response.status) {
            return Err(refusal(&response));
        }
        let body: Value = serde_json::from_str(&response.body)
            .map_err(|error| unexpected(&format!("unreadable answer: {error}")))?;
        parse_lookup(query, &body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_paper_is_addressed_by_its_first_usable_id() {
        let address = |ids: Value| paper_addresses(&ids).next();
        assert_eq!(
            address(serde_json::json!({"pmcid": ["PMC1"], "pmid": ["2"], "doi": ["10.1/x"]})),
            Some("https://pmc.ncbi.nlm.nih.gov/articles/PMC1/".into())
        );
        // A malformed id is passed over for the next kind.
        assert_eq!(
            address(serde_json::json!({"pmcid": ["PMC1/../x"], "pmid": ["2"]})),
            Some("https://pubmed.ncbi.nlm.nih.gov/2/".into())
        );
        assert_eq!(
            address(serde_json::json!({"arxiv": ["physics/0301007"]})),
            Some("https://arxiv.org/abs/physics/0301007".into())
        );
        assert_eq!(
            address(
                serde_json::json!({"arxiv": ["../x"], "doi": ["10.1016/0012-821x(94)90186-4"]})
            ),
            Some("https://doi.org/10.1016/0012-821x(94)90186-4".into())
        );
        assert_eq!(
            address(serde_json::json!({"doi": ["10.1000/a b#c?d"]})),
            Some("https://doi.org/10.1000/a%20b%23c%3Fd".into())
        );
        assert_eq!(address(serde_json::json!({"doi": ["not-a-doi"]})), None);
        // Every id of a kind is tried, and an id may come alone.
        assert_eq!(
            address(serde_json::json!({"pmcid": ["", "PMC5"]})),
            Some("https://pmc.ncbi.nlm.nih.gov/articles/PMC5/".into())
        );
        assert_eq!(
            address(serde_json::json!({"pmid": "12"})),
            Some("https://pubmed.ncbi.nlm.nih.gov/12/".into())
        );
        assert_eq!(address(serde_json::json!({})), None);
    }

    #[test]
    fn pages_fold_by_their_place_and_title_without_the_site_name() {
        assert_eq!(
            place("https://WWW.ftc.gov/blog/post/?page=3#c"),
            "www.ftc.gov/blog/post"
        );
        assert_eq!(
            title_key("YouTube owners: Is it? | Federal Trade Commission", ""),
            title_key("YouTube owners: Is it?", "")
        );
        // A title that is only a site name is kept whole.
        assert_eq!(title_key(" | FTC", ""), "| ftc");
        // Untitled records are told apart by their excerpts.
        assert_ne!(title_key("", "one"), title_key("", "two"));
    }

    #[test]
    fn a_pdf_is_known_by_its_path() {
        assert!(is_pdf("https://www.ftc.gov/files/Guide_508.PDF"));
        assert!(is_pdf("https://x.gov/a.pdf?download=1"));
        assert!(!is_pdf("https://x.gov/pdf/page.htm"));
        assert!(!is_pdf("https://x.gov/a?file=b.pdf"));
    }
}
