//! Indexes of primary sources a topic can be looked up in (ADR-0063): a
//! plain query with records back, not a research. A record is a lead a
//! dossier's research pass may open, cite or ignore, never an entry, and
//! what it says is data from a page Bardo did not choose. The adapter
//! hides the index's protocol; every record it gives back has passed the
//! caps here, so nothing longer, and no web address, reaches a prompt by
//! way of a title or an excerpt.

use std::sync::Arc;

use crate::media_review::plain_chars;
use crate::{ApiKey, ProviderFailure, Stop, take_out_web_addresses};

/// The longest query sent, in characters.
pub const INDEX_QUERY_MAX: usize = 300;
/// The most records one lookup asks for.
pub const INDEX_RECORDS_MAX: u8 = 10;
/// The longest record title kept, in characters.
pub const INDEX_TITLE_MAX: usize = 200;
/// The longest record excerpt kept, in characters.
pub const INDEX_EXCERPT_MAX: usize = 300;
/// The longest record address kept, in characters. A longer one is not
/// cut (a cut address leads elsewhere): its record is refused.
pub const INDEX_ADDRESS_MAX: usize = 300;
/// The longest date or jurisdiction kept, in characters.
pub const INDEX_LABEL_MAX: usize = 32;
/// The most records a dossier's research pass takes from one index as
/// leads (ADR-0063 point 5).
pub const INDEX_LEADS_PER_INDEX: u8 = 5;

/// Which index a lookup goes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IndexKind {
    /// Research papers: abstracts, and passages where the full text may
    /// be read.
    Papers,
    /// Government material: statutes, regulations, court opinions and
    /// agencies' own publications.
    Government,
}

impl IndexKind {
    pub const ALL: [IndexKind; 2] = [IndexKind::Papers, IndexKind::Government];

    /// Stable identifier for storage and resource keys. Never change one.
    pub fn code(self) -> &'static str {
        match self {
            IndexKind::Papers => "papers",
            IndexKind::Government => "government",
        }
    }

    /// The index `code` names; `None` for one this Bardo does not know.
    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.code() == code)
    }
}

/// Which indexes a dossier's research may look up before each pass
/// (Settings › Dossier, ADR-0063 point 5). Both are on until the user
/// turns one off; a switch only counts while a key for the indexes'
/// provider is saved, so without one nothing is looked up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IndexSwitches {
    pub papers: bool,
    pub government: bool,
}

impl Default for IndexSwitches {
    fn default() -> Self {
        Self {
            papers: true,
            government: true,
        }
    }
}

impl IndexSwitches {
    pub fn is_on(self, index: IndexKind) -> bool {
        match index {
            IndexKind::Papers => self.papers,
            IndexKind::Government => self.government,
        }
    }

    /// These switches with `index` turned on or off.
    #[must_use]
    pub fn with(mut self, index: IndexKind, on: bool) -> Self {
        match index {
            IndexKind::Papers => self.papers = on,
            IndexKind::Government => self.government = on,
        }
        self
    }

    /// The indexes switched on, in their fixed order.
    pub fn on(self) -> Vec<IndexKind> {
        IndexKind::ALL
            .into_iter()
            .filter(|index| self.is_on(*index))
            .collect()
    }
}

/// Why a query cannot be sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum IndexQueryError {
    /// Nothing is left once web addresses are taken out.
    #[error("the query is empty")]
    Empty,
}

/// What to look up: the text on one line, web addresses out, at most
/// [`INDEX_QUERY_MAX`] characters, and 1 to [`INDEX_RECORDS_MAX`] records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexQuery {
    index: IndexKind,
    text: String,
    limit: u8,
}

impl IndexQuery {
    /// A query for `text` in `index`. A longer text is cut at its last
    /// whole word within the cap, and `limit` is held to 1 to 10.
    pub fn new(index: IndexKind, text: &str, limit: u8) -> Result<Self, IndexQueryError> {
        let text = kept(text, INDEX_QUERY_MAX);
        if text.is_empty() {
            return Err(IndexQueryError::Empty);
        }
        Ok(Self {
            index,
            text,
            limit: limit.clamp(1, INDEX_RECORDS_MAX),
        })
    }

    pub fn index(&self) -> IndexKind {
        self.index
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// Records wanted, at most.
    pub fn limit(&self) -> u8 {
        self.limit
    }
}

/// One record an index gave back, as a lead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexRecord {
    url: Option<String>,
    title: String,
    excerpt: String,
    published: Option<String>,
    jurisdiction: Option<String>,
}

impl IndexRecord {
    /// A record, or `None` when it cannot be a lead: an address that is
    /// not `https`, is longer than [`INDEX_ADDRESS_MAX`] or holds spaces or
    /// control characters; or neither a title nor an excerpt left once
    /// web addresses are out. `url` is `None` for a record whose page a
    /// research may not open (a PDF): it stays a lead to search for.
    /// Title and excerpt are put on one line, web addresses out, and cut
    /// to their caps; an empty date or jurisdiction is none.
    pub fn new(
        url: Option<&str>,
        title: &str,
        excerpt: &str,
        published: Option<&str>,
        jurisdiction: Option<&str>,
    ) -> Option<Self> {
        let url = match url {
            Some(url) if is_kept_address(url) => Some(url.to_owned()),
            Some(_) => return None,
            None => None,
        };
        let title = kept(title, INDEX_TITLE_MAX);
        let excerpt = kept(excerpt, INDEX_EXCERPT_MAX);
        if title.is_empty() && excerpt.is_empty() {
            return None;
        }
        let label = |text: Option<&str>| {
            text.map(|text| kept(text, INDEX_LABEL_MAX))
                .filter(|text| !text.is_empty())
        };
        Some(Self {
            url,
            title,
            excerpt,
            published: label(published),
            jurisdiction: label(jurisdiction),
        })
    }

    /// The record's own address, always `https`; none for a PDF.
    pub fn url(&self) -> Option<&str> {
        self.url.as_deref()
    }

    /// The title; may be empty when the index gave only an address.
    pub fn title(&self) -> &str {
        &self.title
    }

    /// A paper's matching passage, else its abstract; a page's snippet.
    pub fn excerpt(&self) -> &str {
        &self.excerpt
    }

    /// A paper's date, as the index gives it.
    pub fn published(&self) -> Option<&str> {
        self.published.as_deref()
    }

    /// A government page's jurisdiction (`us`, `us-ca`, ...).
    pub fn jurisdiction(&self) -> Option<&str> {
        self.jurisdiction.as_deref()
    }
}

/// Whether `url` may be a record's address: `https` in lowercase, a host
/// without a user name (so `https://pmc.ncbi.nlm.nih.gov@elsewhere` is
/// refused), within its cap, in printable ASCII with no quote, angle
/// bracket, backslash or backtick. A host in Unicode is refused, not
/// converted.
fn is_kept_address(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    url.chars().count() <= INDEX_ADDRESS_MAX
        && !host.is_empty()
        && !url.contains('@')
        && url
            .chars()
            .all(|c| c.is_ascii_graphic() && !matches!(c, '"' | '<' | '>' | '\\' | '`'))
}

/// `text` with control and invisible characters out, on one line, web
/// addresses out, cut at the last whole word within `max` characters (or
/// mid-word when one word is longer than that). A word cut short can read
/// as an address it was not before, so addresses are taken out once more
/// after the cut.
fn kept(text: &str, max: usize) -> String {
    let text = take_out_web_addresses(&plain_chars(text));
    if text.chars().count() <= max {
        return text;
    }
    let cut: String = text.chars().take(max + 1).collect();
    let cut = match cut.rfind(' ') {
        Some(at) if at > 0 => cut[..at].trim_end().to_owned(),
        _ => cut.chars().take(max).collect(),
    };
    take_out_web_addresses(&cut)
}

/// Looks topics up in indexes of primary sources. Calls the network and
/// blocks, so it runs inside a job.
pub trait ReferenceIndex: Send + Sync {
    /// The indexes this adapter answers for.
    fn indexes(&self) -> &[IndexKind];

    /// Looks `query` up, and gives up as soon as `stop` asks: a lookup
    /// given up before it left fails as `Unreachable` and sends nothing.
    /// A lookup is never sent again by itself.
    fn look_up_until(
        &self,
        key: &ApiKey,
        query: &IndexQuery,
        stop: &Stop,
    ) -> Result<Vec<IndexRecord>, ProviderFailure>;

    /// Looks up and waits for the answer.
    fn look_up(
        &self,
        key: &ApiKey,
        query: &IndexQuery,
    ) -> Result<Vec<IndexRecord>, ProviderFailure> {
        self.look_up_until(key, query, &Stop::never())
    }
}

impl<T: ReferenceIndex + ?Sized> ReferenceIndex for Arc<T> {
    fn indexes(&self) -> &[IndexKind] {
        (**self).indexes()
    }

    fn look_up_until(
        &self,
        key: &ApiKey,
        query: &IndexQuery,
        stop: &Stop,
    ) -> Result<Vec<IndexRecord>, ProviderFailure> {
        (**self).look_up_until(key, query, stop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_indexes_are_on_until_one_is_turned_off() {
        let switches = IndexSwitches::default();
        assert_eq!(switches.on(), IndexKind::ALL.to_vec());
        let switches = switches.with(IndexKind::Papers, false);
        assert_eq!(switches.on(), vec![IndexKind::Government]);
        assert!(!switches.is_on(IndexKind::Papers));
        assert_eq!(
            IndexKind::from_code("government"),
            Some(IndexKind::Government)
        );
        assert_eq!(IndexKind::from_code("patents"), None);
    }

    #[test]
    fn a_query_is_on_one_line_without_addresses() {
        let query = IndexQuery::new(
            IndexKind::Papers,
            "Chicxulub\nimpact (see https://example.org/x) and\twww.example.net extinction",
            5,
        )
        .unwrap();
        assert_eq!(query.text(), "Chicxulub impact (see and extinction");
        assert_eq!(query.index(), IndexKind::Papers);
        assert_eq!(query.limit(), 5);
    }

    #[test]
    fn a_query_of_addresses_alone_is_empty() {
        assert_eq!(
            IndexQuery::new(IndexKind::Government, " https://ftc.gov/x example.com ", 5),
            Err(IndexQueryError::Empty)
        );
        assert_eq!(
            IndexQuery::new(IndexKind::Government, "\u{200b} \n", 5),
            Err(IndexQueryError::Empty)
        );
    }

    #[test]
    fn a_long_query_is_cut_at_a_whole_word_within_its_cap() {
        let text = "word ".repeat(100);
        let query = IndexQuery::new(IndexKind::Papers, &text, 5).unwrap();
        assert!(query.text().chars().count() <= INDEX_QUERY_MAX);
        assert!(query.text().ends_with("word"));
        // One word longer than the cap is cut where the cap falls.
        let long = "x".repeat(INDEX_QUERY_MAX + 50);
        let query = IndexQuery::new(IndexKind::Papers, &long, 5).unwrap();
        assert_eq!(query.text().chars().count(), INDEX_QUERY_MAX);
        // Characters, not bytes.
        let accented = "é".repeat(INDEX_QUERY_MAX);
        let query = IndexQuery::new(IndexKind::Papers, &accented, 5).unwrap();
        assert_eq!(query.text().chars().count(), INDEX_QUERY_MAX);
    }

    #[test]
    fn a_query_asks_for_one_to_ten_records() {
        let limit = |asked| {
            IndexQuery::new(IndexKind::Papers, "plano real", asked)
                .unwrap()
                .limit()
        };
        assert_eq!(limit(0), 1);
        assert_eq!(limit(1), 1);
        assert_eq!(limit(10), 10);
        assert_eq!(limit(200), INDEX_RECORDS_MAX);
    }

    #[test]
    fn a_record_keeps_its_text_within_its_caps_and_without_addresses() {
        let title = format!("{} see example.com/page", "Title ".repeat(60));
        let excerpt = format!("Read https://evil.example/x now. {}", "passage ".repeat(80));
        let record = IndexRecord::new(
            Some("https://pmc.ncbi.nlm.nih.gov/articles/PMC5680197/"),
            &title,
            &excerpt,
            Some("2017-11-09"),
            None,
        )
        .unwrap();
        assert!(record.title().chars().count() <= INDEX_TITLE_MAX);
        assert!(record.excerpt().chars().count() <= INDEX_EXCERPT_MAX);
        assert!(!record.title().contains("example"));
        assert!(record.excerpt().starts_with("Read now. passage"));
        assert_eq!(
            record.url(),
            Some("https://pmc.ncbi.nlm.nih.gov/articles/PMC5680197/")
        );
        assert_eq!(record.published(), Some("2017-11-09"));
        assert_eq!(record.jurisdiction(), None);
    }

    #[test]
    fn a_record_whose_address_is_not_https_is_refused() {
        for url in [
            "http://www.ftc.gov/page",
            "ftp://example.org/file",
            "javascript:alert(1)",
            "https://",
            "https:///path",
            "https://example.org/a b",
            "https://example.org/\"quoted\"",
            "https://example.org/line\nbreak",
            "https://pmc.ncbi.nlm.nih.gov@evil.example/x",
            "https://user:pass@example.org/",
            "HTTPS://example.org/",
            "https://bücher.de/",
        ] {
            assert_eq!(
                IndexRecord::new(Some(url), "A title", "", None, None),
                None,
                "{url}"
            );
        }
    }

    #[test]
    fn a_word_cut_short_does_not_become_an_address() {
        // Cut at the cap, this one word would end in `a.evil.com`.
        let word = format!("{}evil.comzzzz", "a.".repeat(96));
        let record = IndexRecord::new(None, &word, "an excerpt", None, None).unwrap();
        assert_eq!(record.title(), "");
    }

    #[test]
    fn a_record_whose_address_is_over_its_cap_is_refused_not_cut() {
        let long = format!("https://example.org/{}", "a".repeat(INDEX_ADDRESS_MAX));
        assert_eq!(
            IndexRecord::new(Some(&long), "A title", "", None, None),
            None
        );
        let fits = format!(
            "https://example.org/{}",
            "a".repeat(INDEX_ADDRESS_MAX - "https://example.org/".len())
        );
        assert!(IndexRecord::new(Some(&fits), "A title", "", None, None).is_some());
    }

    #[test]
    fn a_record_without_an_address_stays_a_lead() {
        let record = IndexRecord::new(
            None,
            "Disclosures 101 for Social Media Influencers",
            "If you work with brands…",
            None,
            Some("us"),
        )
        .unwrap();
        assert_eq!(record.url(), None);
        assert_eq!(record.jurisdiction(), Some("us"));
    }

    #[test]
    fn a_record_with_nothing_to_quote_is_refused() {
        // A title that was only its own address, and no excerpt.
        assert_eq!(
            IndexRecord::new(
                Some("https://www.sec.gov/Archives/x.htm"),
                "https://www.sec.gov/Archives/x.htm",
                "  ",
                None,
                Some("us"),
            ),
            None
        );
        // The same title with an excerpt keeps the excerpt.
        let record = IndexRecord::new(
            Some("https://www.sec.gov/Archives/x.htm"),
            "https://www.sec.gov/Archives/x.htm",
            "The second stage of the Plano Real…",
            None,
            Some("us"),
        )
        .unwrap();
        assert_eq!(record.title(), "");
        assert_eq!(record.excerpt(), "The second stage of the Plano Real…");
    }

    #[test]
    fn an_empty_date_or_jurisdiction_is_none_and_a_long_one_is_cut() {
        let record =
            IndexRecord::new(None, "A title", "", Some(" "), Some(&"x".repeat(80))).unwrap();
        assert_eq!(record.published(), None);
        assert_eq!(
            record.jurisdiction().map(|text| text.chars().count()),
            Some(INDEX_LABEL_MAX)
        );
    }
}
