//! Firecrawl's free indexes against recorded responses (see
//! `fixtures/firecrawl/README.md`). No test calls Firecrawl.

mod common;

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use bardo_ai::FirecrawlIndexes;
use bardo_ai::http::{HttpRequest, HttpResponse, Method, Transport, TransportError};
use bardo_ai::idle::Watched;
use bardo_domain::{
    ApiKey, IndexKind, IndexQuery, IndexRecord, Provider, ProviderFailureKind, ReferenceIndex, Stop,
};
use common::{Scripted, fixture};

const KEY: &str = "fc-0123456789abcdef0123456789abcdef";

fn key() -> ApiKey {
    ApiKey::parse(Provider::Firecrawl, KEY).unwrap()
}

fn answers(names: &[&str]) -> FirecrawlIndexes<Scripted> {
    FirecrawlIndexes::with_transport(Scripted::new(
        names
            .iter()
            .map(|name| fixture("firecrawl", name))
            .collect(),
    ))
}

fn papers(text: &str, limit: u8) -> IndexQuery {
    IndexQuery::new(IndexKind::Papers, text, limit).unwrap()
}

fn government(text: &str, limit: u8) -> IndexQuery {
    IndexQuery::new(IndexKind::Government, text, limit).unwrap()
}

fn look_up(name: &str, query: &IndexQuery) -> Vec<IndexRecord> {
    answers(&[name]).look_up(&key(), query).unwrap()
}

fn query_of(url: &str) -> HashMap<String, String> {
    let (_, query) = url.split_once('?').unwrap();
    form_urlencoded::parse(query.as_bytes())
        .into_owned()
        .collect()
}

#[test]
fn it_answers_for_both_indexes() {
    assert_eq!(
        answers(&[]).indexes(),
        [IndexKind::Papers, IndexKind::Government]
    );
}

#[test]
fn a_papers_lookup_is_one_get_with_the_query_the_count_and_the_key() {
    let index = answers(&["papers-chicxulub"]);
    let query = papers("how did the Chicxulub impact cause dinosaur extinction", 5);
    index.look_up(&key(), &query).unwrap();
    let sent = index.transport().sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].method, Method::Get);
    assert!(
        sent[0]
            .url
            .starts_with("https://api.firecrawl.dev/v2/search/research/papers?")
    );
    let params = query_of(&sent[0].url);
    assert_eq!(
        params["query"],
        "how did the Chicxulub impact cause dinosaur extinction"
    );
    assert_eq!(params["k"], "5");
    assert_eq!(params.len(), 2);
    assert_eq!(
        sent[0].header("authorization"),
        Some(format!("Bearer {KEY}").as_str())
    );
    // The key travels in the header only.
    assert!(!sent[0].url.contains(KEY));
}

#[test]
fn a_government_lookup_goes_to_the_government_index() {
    let index = answers(&["gov-ftc-influencers"]);
    let query = government("FTC disclosure rules for sponsored social media posts", 5);
    index.look_up(&key(), &query).unwrap();
    let sent = index.transport().sent();
    assert!(
        sent[0]
            .url
            .starts_with("https://api.firecrawl.dev/v2/search/gov?")
    );
    let params = query_of(&sent[0].url);
    assert_eq!(
        params["query"],
        "FTC disclosure rules for sponsored social media posts"
    );
    assert_eq!(params["k"], "5");
}

#[test]
fn chicxulub_papers_come_with_pmc_or_pubmed_addresses_and_passage_or_abstract() {
    let records = look_up(
        "papers-chicxulub",
        &papers("how did the Chicxulub impact cause dinosaur extinction", 5),
    );
    let urls: Vec<_> = records.iter().map(|record| record.url().unwrap()).collect();
    assert_eq!(
        urls,
        [
            // No PMC id: PubMed.
            "https://pubmed.ncbi.nlm.nih.gov/20203042/",
            "https://pmc.ncbi.nlm.nih.gov/articles/PMC5680197/",
            "https://pmc.ncbi.nlm.nih.gov/articles/PMC7568312/",
            "https://pubmed.ncbi.nlm.nih.gov/11539442/",
            "https://pmc.ncbi.nlm.nih.gov/articles/PMC7382232/",
        ]
    );
    let first = &records[0];
    assert_eq!(
        first.title(),
        "The Chicxulub asteroid impact and mass extinction at the Cretaceous-Paleogene boundary."
    );
    // No passage (its full text is not licensed): the abstract.
    assert!(
        first
            .excerpt()
            .starts_with("The Cretaceous-Paleogene boundary approximately 65.5 million years ago")
    );
    assert_eq!(first.published(), Some("2010-03-05"));
    assert_eq!(first.jurisdiction(), None);
    // A passage, when the paper has one.
    assert!(
        records[1]
            .excerpt()
            .starts_with("The coincidence of a mass extinction at the Cretaceous/Paleogene")
    );
}

#[test]
fn every_chicxulub_mechanism_paper_is_kept_and_a_limit_cuts_the_list() {
    let query = "Chicxulub impact winter soot sulfate extinction mechanism";
    let records = look_up("papers-chicxulub-mechanism", &papers(query, 8));
    assert_eq!(records.len(), 8);
    // The passage where there is one, else the abstract.
    assert!(
        records[0]
            .excerpt()
            .starts_with("The coincidence of a mass extinction")
    );
    assert!(
        records[3]
            .excerpt()
            .starts_with("The impact hit a carbonate platform")
    );
    // Fewer records asked, fewer kept, whatever the index sent.
    let records = look_up("papers-chicxulub-mechanism", &papers(query, 3));
    assert_eq!(records.len(), 3);
}

#[test]
fn every_metroid_paper_falls_under_the_floor() {
    let records = look_up(
        "papers-metroid",
        &papers("history of the Metroid video game series", 8),
    );
    assert_eq!(records, []);
}

#[test]
fn plano_real_papers_above_the_floor_stay_for_the_pass_to_judge() {
    let records = look_up(
        "papers-plano-real",
        &papers("Plano Real stabilization Brazil hyperinflation 1994", 8),
    );
    // Scored 0.48 to 0.81: above the floor, so the pass's model filters.
    assert_eq!(records.len(), 8);
    assert!(
        records
            .iter()
            .any(|record| record.url() == Some("https://arxiv.org/abs/physics/0301007"))
    );
    assert!(
        records
            .iter()
            .any(|record| record.url() == Some("https://arxiv.org/abs/1601.00092"))
    );
}

#[test]
fn the_coppa_post_and_its_comment_pages_fold_to_two_records() {
    let records = look_up(
        "gov-coppa-youtube",
        &government("COPPA rule YouTube channels made for kids", 8),
    );
    let urls: Vec<_> = records.iter().map(|record| record.url().unwrap()).collect();
    assert_eq!(
        urls,
        [
            "https://www.ftc.gov/business-guidance/blog/2019/11/youtube-channel-owners-your-content-directed-children",
            "https://www.ftc.gov/comment/5117",
        ]
    );
    // The first of the folded records is the one kept.
    assert_eq!(
        records[0].title(),
        "YouTube channel owners: Is your content directed to children?"
    );
    assert!(
        records[0]
            .excerpt()
            .starts_with("However, if your intended audience is kids under 13")
    );
    assert_eq!(records[0].jurisdiction(), Some("us"));
    assert_eq!(records[0].published(), None);
}

#[test]
fn the_ftc_pdf_is_kept_without_its_address() {
    let records = look_up(
        "gov-ftc-influencers",
        &government("FTC disclosure rules for sponsored social media posts", 5),
    );
    assert_eq!(records.len(), 5);
    let pdf = &records[2];
    assert_eq!(pdf.url(), None);
    assert_eq!(pdf.title(), "Disclosures 101 for Social Media Influencers");
    assert!(pdf.excerpt().contains("proof that a product can treat"));
    assert_eq!(pdf.jurisdiction(), Some("us"));
    // The others keep theirs.
    assert_eq!(
        records[0].url(),
        Some(
            "https://www.ftc.gov/business-guidance/resources/disclosures-101-social-media-influencers"
        )
    );
}

#[test]
fn a_title_that_is_only_an_address_leaves_the_excerpt() {
    let records = look_up(
        "gov-plano-real",
        &government("Plano Real 1994 Brazil currency reform", 8),
    );
    assert_eq!(records.len(), 8);
    let exhibit = records
        .iter()
        .find(|record| {
            record.url()
                == Some(
                    "https://www.sec.gov/Archives/edgar/data/205317/000119312510209580/dex99d.htm",
                )
        })
        .unwrap();
    assert_eq!(exhibit.title(), "");
    assert!(
        exhibit
            .excerpt()
            .starts_with("The second stage of the Plano Real")
    );
    // The trade report is a PDF.
    let report = records
        .iter()
        .find(|record| {
            record
                .title()
                .starts_with("Market Developments in Mercosur")
        })
        .unwrap();
    assert_eq!(report.url(), None);
}

#[test]
fn no_title_or_excerpt_holds_a_web_address() {
    for (name, query) in [
        ("papers-chicxulub", papers("chicxulub", 10)),
        ("papers-chicxulub-mechanism", papers("chicxulub", 10)),
        ("papers-plano-real", papers("plano real", 10)),
        ("papers-odd-ids", papers("odd", 10)),
        ("gov-ftc-influencers", government("ftc", 10)),
        ("gov-coppa-youtube", government("coppa", 10)),
        ("gov-plano-real", government("plano real", 10)),
        ("gov-mixed", government("coppa", 10)),
    ] {
        for record in look_up(name, &query) {
            for text in [record.title(), record.excerpt()] {
                assert!(
                    bardo_domain::take_out_web_addresses(text) == text,
                    "{name}: {text}"
                );
            }
            assert!(record.url().is_none_or(|url| url.starts_with("https://")));
        }
    }
}

#[test]
fn odd_ids_fall_back_to_the_next_id_and_a_paper_without_a_score_is_dropped() {
    let records = look_up("papers-odd-ids", &papers("odd", 10));
    assert_eq!(records.len(), 2);
    // Scored exactly at the floor: kept.
    assert_eq!(records[0].url(), Some("https://doi.org/10.1000/xyz123"));
    // A blank passage is no passage.
    assert_eq!(
        records[0].excerpt(),
        "Its abstract, with a link that is taken out."
    );
    assert_eq!(records[0].published(), Some("2001-02-03"));
    // No usable id, no score, a score as text: dropped. An empty first
    // PMC id gives way to the next.
    assert_eq!(
        records[1].url(),
        Some("https://pmc.ncbi.nlm.nih.gov/articles/PMC77/")
    );
}

#[test]
fn pdfs_fold_by_the_address_the_index_gave() {
    let records = look_up("gov-twin-pdfs", &government("annual report", 10));
    // Two pages of one PDF are one record; another agency's PDF of the
    // same title stays apart, though neither keeps its address.
    assert_eq!(records.len(), 2);
    assert!(records.iter().all(|record| record.url().is_none()));
    assert_eq!(records[1].jurisdiction(), Some("us-ca"));
}

#[test]
fn government_pages_are_read_from_either_list_and_plain_http_is_dropped() {
    let records = look_up("gov-mixed", &government("coppa", 10));
    assert_eq!(records.len(), 2);
    assert_eq!(
        records[0].url(),
        Some("https://www.law.cornell.edu/uscode/text/15/6501")
    );
    assert_eq!(records[1].title(), "A report");
    assert_eq!(records[1].url(), None);
    assert_eq!(records[1].jurisdiction(), None);
}

#[test]
fn the_keyless_cap_is_a_limit_reached() {
    let failure = answers(&["gov-keyless-cap"])
        .look_up(
            &key(),
            &government("history of the Metroid video game series", 8),
        )
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::LimitReached);
    assert!(
        failure.detail.starts_with("HTTP 429: "),
        "{}",
        failure.detail
    );
    assert!(failure.detail.contains("rate limit"), "{}", failure.detail);
    // On one line.
    assert!(!failure.detail.contains('\n'));
}

#[test]
fn refusals_and_outages_map_to_their_failure_kinds() {
    for (name, kind) in [
        ("papers-key-rejected", ProviderFailureKind::Rejected),
        ("papers-forbidden", ProviderFailureKind::NotAllowed),
        ("papers-payment-required", ProviderFailureKind::LimitReached),
        ("papers-timeout", ProviderFailureKind::ProviderDown),
        ("gov-outage", ProviderFailureKind::ProviderDown),
        ("papers-not-succeeded", ProviderFailureKind::Unexpected),
    ] {
        let index = answers(&[name]);
        let failure = index.look_up(&key(), &papers("plano real", 5)).unwrap_err();
        assert_eq!(failure.kind, kind, "{name}");
        // Never sent again by itself.
        assert_eq!(index.transport().sent().len(), 1, "{name}");
    }
    let failure = answers(&["papers-key-rejected"])
        .look_up(&key(), &papers("plano real", 5))
        .unwrap_err();
    assert_eq!(failure.detail, "HTTP 401: Unauthorized: Invalid token");
    // A 200 that says it failed passes Firecrawl's words on.
    let failure = answers(&["papers-not-succeeded"])
        .look_up(&key(), &papers("plano real", 5))
        .unwrap_err();
    assert!(
        failure.detail.ends_with(": Something went wrong"),
        "{}",
        failure.detail
    );
}

#[test]
fn an_answer_of_the_wrong_index_is_unexpected() {
    // Papers asked, a government answer given.
    let failure = answers(&["gov-ftc-influencers"])
        .look_up(&key(), &papers("ftc", 5))
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Unexpected);
    let failure = answers(&["papers-chicxulub"])
        .look_up(&key(), &government("chicxulub", 5))
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Unexpected);
}

#[test]
fn a_lost_answer_is_unreachable_and_not_sent_again() {
    for transport in [Scripted::offline(), Scripted::losing_the_answer()] {
        let index = FirecrawlIndexes::with_transport(transport);
        let failure = index.look_up(&key(), &papers("plano real", 5)).unwrap_err();
        // A lookup is free: nothing was billed, whatever became of it.
        assert_eq!(failure.kind, ProviderFailureKind::Unreachable);
        assert_eq!(index.transport().sent().len(), 1);
    }
}

#[test]
fn a_stopped_lookup_sends_nothing() {
    let index = answers(&[]);
    let failure = index
        .look_up_until(&key(), &papers("plano real", 5), &Stop::when(|| true))
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Unreachable);
    assert!(index.transport().sent().is_empty());
}

/// Answers after `wait`, as a slow index would.
struct Slow(std::time::Duration);

impl Transport for Slow {
    fn send(&self, _: &HttpRequest) -> Result<HttpResponse, TransportError> {
        std::thread::sleep(self.0);
        Ok(fixture("firecrawl", "papers-chicxulub"))
    }
}

#[test]
fn a_stop_asked_while_the_answer_is_awaited_ends_the_wait_at_once() {
    let index = FirecrawlIndexes::with_transport(Watched::new(
        Slow(Duration::from_secs(5)),
        Duration::from_secs(20),
    ));
    let started = Instant::now();
    let stop = Stop::when(move || started.elapsed() > Duration::from_millis(200));
    let failure = index
        .look_up_until(&key(), &papers("chicxulub", 5), &stop)
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Unreachable);
    assert!(started.elapsed() < Duration::from_secs(3));
}

#[test]
fn a_lookup_stopped_once_its_answer_is_in_gives_it_up() {
    let index = answers(&["papers-chicxulub"]);
    let asked = Arc::new(AtomicUsize::new(0));
    // Not asked before the request leaves (the adapter and the transport
    // each ask once), asked by the time the answer is in.
    let seen = Arc::clone(&asked);
    let stop = Stop::when(move || seen.fetch_add(1, Ordering::SeqCst) >= 2);
    let failure = index
        .look_up_until(&key(), &papers("chicxulub", 5), &stop)
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Unreachable);
    assert_eq!(index.transport().sent().len(), 1);
    assert!(asked.load(Ordering::SeqCst) >= 3);
}
