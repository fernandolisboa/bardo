//! The repository's own cassettes.

use std::path::Path;

use bardo_replay::{Cassettes, Library, PlayedBy, pack};

fn library() -> Library {
    Library::read(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))).unwrap()
}

#[test]
fn every_cassette_can_be_played() {
    let problems = library().problems();
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// A packed folder needs nothing of the repository: a run plays it alone.
#[test]
fn all_of_them_pack_into_a_folder_of_their_own() {
    let library = library();
    let all: Vec<String> = library
        .cassettes
        .cassette
        .iter()
        .map(|cassette| cassette.id.clone())
        .collect();
    let folder = tempfile::tempdir().unwrap();
    pack(&library, &all, folder.path()).unwrap();
    let packed = Cassettes::read(&folder.path().join("cassettes.toml")).unwrap();
    let played = library
        .cassettes
        .cassette
        .iter()
        .filter(|cassette| cassette.player == PlayedBy::Transport)
        .count();
    assert_eq!(packed.cassette.len(), played);
    assert!(packed.problems(folder.path()).is_empty());
    assert!(
        folder
            .path()
            .join("stand-ins/claude-plan-prose/write-prose")
            .is_dir()
    );
}

#[test]
fn a_pack_keeps_the_order_and_the_plays_asked_for() {
    let library = library();
    let folder = tempfile::tempdir().unwrap();
    let wanted = ["openai-text-rate-limited:2", "openai-text-prose"].map(String::from);
    pack(&library, &wanted, folder.path()).unwrap();
    let packed = Cassettes::read(&folder.path().join("cassettes.toml")).unwrap();
    let order: Vec<_> = packed
        .cassette
        .iter()
        .map(|cassette| (cassette.id.as_str(), cassette.plays))
        .collect();
    assert_eq!(
        order,
        [
            ("openai-text-rate-limited", Some(2)),
            ("openai-text-prose", None)
        ]
    );

    // A run never starts from another's folder: its log would go on.
    assert!(pack(&library, &wanted, folder.path()).is_err());
    let other = folder.path().join("other");
    assert!(pack(&library, &["no-such-cassette".to_owned()], &other).is_err());
}
