//! The media banks of a QA build answering from the repository's cassettes
//! (`e2e/qa/cassettes/banks.toml`), and never from the network.

use bardo_banks::{Fetcher, OEmbed, built_in};
use bardo_domain::{
    BankCode, BankKey, BankResult, CandidateFiles, CreditLookup, FoundKind, KeyNeed, SearchQuery,
    SourceLink, Stop,
};
use bardo_replay::testing::replayed;

const IDS: [&str; 28] = [
    "commons-pictures",
    "commons-footage",
    "commons-look-up",
    "commons-look-up-footage",
    "commons-thumbnail",
    "commons-footage-file",
    "commons-picture-file",
    "nasa-search-footage",
    "nasa-search",
    "nasa-look-up",
    "nasa-files",
    "nasa-footage-file",
    "nasa-picture-file",
    "openverse-search",
    "openverse-look-up",
    "openverse-thumbnail",
    "openverse-picture-file",
    "pexels-pictures",
    "pexels-footage",
    "pexels-look-up",
    "pexels-look-up-footage",
    "pexels-picture-file",
    "pexels-footage-file",
    "pixabay-pictures",
    "pixabay-footage",
    "pixabay-footage-file",
    "pixabay-thumbnail",
    "pixabay-picture-file",
];

#[test]
fn every_bank_is_searched_and_downloaded_from() {
    let test = "every_bank_is_searched_and_downloaded_from";
    let Some(report) = replayed(test, &IDS, || {
        for bank in built_in(&Fetcher::https(), None) {
            let code = bank.code();
            let key = BankKey::parse("bank-test-key-0001-abcdefgh").unwrap();
            let key = (code.key() == KeyNeed::Required).then_some(&key);
            for kind in code.kinds() {
                let query = SearchQuery {
                    kinds: vec![*kind],
                    ..SearchQuery::first("lighthouse", code)
                };
                let found = bank
                    .search(&query, key)
                    .unwrap_or_else(|error| panic!("{code:?}: {error:?}"));
                let Some(first) = found.iter().find(|result| result.kind == *kind) else {
                    panic!("{code:?} found no {kind:?}");
                };
                let files = files(first);
                let thumbnail = bank
                    .thumbnail(&files)
                    .unwrap_or_else(|error| panic!("{code:?} {kind:?}: {error:?}"));
                assert!(!thumbnail.is_empty());
                let mut file = Vec::new();
                bank.download(&files, key, &mut file, &Stop::never(), &mut |_| {})
                    .unwrap_or_else(|error| panic!("{code:?} {kind:?}: {error:?}"));
                assert!(file.len() > 5_000, "{code:?} {kind:?}: {}", file.len());
            }
        }
    }) else {
        return;
    };
    assert!(report.unmatched.is_empty(), "{:?}", report.unmatched);
}

/// The recorded results a journey keeps can be asked for again.
#[test]
fn a_kept_result_is_looked_up() {
    let test = "a_kept_result_is_looked_up";
    let Some(report) = replayed(test, &IDS, || {
        let picture = FoundKind::Picture;
        let footage = FoundKind::Footage;
        let kept = [
            (BankCode::Commons, "24852516", picture),
            (BankCode::Commons, "107058792", footage),
            (BankCode::Nasa, "ksc_021706_lighthouse", footage),
            (
                BankCode::Openverse,
                "79725d88-81f9-41e8-8f6c-b7dc0bbfcbea",
                picture,
            ),
            (BankCode::Pexels, "3573351", picture),
            (BankCode::Pexels, "1448735", footage),
            (BankCode::Pixabay, "195893", picture),
            (BankCode::Pixabay, "125", footage),
        ];
        let banks = built_in(&Fetcher::https(), None);
        let key = BankKey::parse("bank-test-key-0001-abcdefgh").unwrap();
        for (code, id, kind) in kept {
            let bank = banks.iter().find(|bank| bank.code() == code).unwrap();
            let key = (code.key() == KeyNeed::Required).then_some(&key);
            let result = bank.look_up(id, kind, key).unwrap().unwrap();
            assert_eq!((result.id.as_str(), result.kind), (id, kind));
        }
    }) else {
        return;
    };
    assert!(report.unmatched.is_empty(), "{:?}", report.unmatched);
}

#[test]
fn a_links_title_and_author_are_answered() {
    let ids = [
        "oembed-youtube",
        "oembed-tiktok",
        "oembed-vimeo",
        "oembed-x",
    ];
    let test = "a_links_title_and_author_are_answered";
    let Some(report) = replayed(test, &ids, || {
        for link in [
            "https://www.youtube.com/watch?v=jNQXAC9IVRw",
            "https://www.tiktok.com/@someone/video/7106594312292453675",
            "https://vimeo.com/76979871",
            "https://x.com/i/status/507185938620219395",
        ] {
            let link = SourceLink::parse(link).unwrap();
            let found = OEmbed::https().look_up(&link).unwrap();
            assert!(found.author.is_some(), "{link:?}");
        }
    }) else {
        return;
    };
    assert_eq!(report.requests, 4);
}

fn files(result: &BankResult) -> CandidateFiles {
    CandidateFiles {
        kind: result.kind,
        file: result.file.clone(),
        thumbnail: result.thumbnail.clone(),
        preview: result.preview.clone(),
    }
}
