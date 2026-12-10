//! Custom media banks (#443): adding a description from a file, its test
//! search before it can be switched on, a new version tested again, its
//! key, a search held to its hosts, the licence record's claim, removing
//! it, and the settings file.

use std::sync::Arc;
use std::time::Duration;

use bardo_domain::{
    BankCode, BankResult, CandidateState, CustomBankId, DescriptionError, LicenceCode, Mark, Marks,
    MediaRightsRepository, VideoProject,
};
use bardo_media::ffmpeg::{MediaInfo, VideoStream};

use super::*;
use crate::media_pool::testing::{FakeBank, JPEG, result};
use crate::scenes::tests::{Harness, done, project};

/// A description of a bank of pictures on `example.org`'s hosts, keyed by
/// header when `keyed`.
fn yaml(name: &str, version: u32, keyed: bool) -> String {
    let key = if keyed {
        "  key:\n    in: header\n    name: X-Api-Key\n"
    } else {
        ""
    };
    format!(
        "format: 1\nname: {name}\nversion: {version}\nhome: https://example.org\nkinds: [picture]\n\
         search:\n  url: https://api.example.org/search?q={{query}}&n={{per_page}}\n{key}\
         results: /items\nfields:\n  id: /id\n  page: /page\n  thumbnail: /thumb\n  file: /file\n  licence: /licence\n\
         licences:\n  cc-by-4.0: cc-by-4.0\nhosts: [example.org, api.example.org]\n"
    )
}

fn write(folder: &std::path::Path, file: &str, text: &str) -> std::path::PathBuf {
    let path = folder.join(file);
    std::fs::write(&path, text).unwrap();
    path
}

/// The fake behind custom bank `id`, made once the bank is used.
fn fake(h: &Harness, app: &Bardo, id: CustomBankId) -> Arc<FakeBank> {
    app.banks.bank(BankCode::Custom(id)).unwrap();
    Arc::clone(h.custom_fakes.lock().unwrap().get(&id).unwrap())
}

fn with_terms(app: &Bardo, terms: &[&str]) -> VideoProject {
    let video = project(app);
    app.start_dossier(video.id, Marks::of(&[Mark::Fact]))
        .unwrap();
    for term in terms {
        app.add_dossier_media_term(video.id, term, "").unwrap();
    }
    video
}

/// Runs `id`'s test search as Settings does, noting it when it found
/// results.
fn tested(app: &Bardo, id: CustomBankId) -> bool {
    let test = app.bank_test(BankCode::Custom(id)).unwrap().unwrap();
    let found = test.run().unwrap();
    found.count > 0
        && app
            .custom_bank_tested(id, test.description().unwrap())
            .unwrap()
}

#[test]
fn an_added_bank_stays_off_until_its_test_search_finds_results() {
    let h = Harness::new();
    let app = h.start();
    let folder = tempfile::tempdir().unwrap();
    let added = app
        .add_custom_bank_file(&write(
            folder.path(),
            "archive.YML",
            &yaml("Archive", 1, false),
        ))
        .unwrap();
    let CustomBankAdded::New(id) = added else {
        panic!("{added:?}");
    };
    let code = BankCode::Custom(id);
    let banks = app.custom_banks().unwrap();
    assert_eq!(banks.len(), 1);
    assert!(!banks[0].on && !banks[0].tested);
    assert_eq!(app.bank_name(code), "Archive");
    assert_eq!(app.bank_home(code).as_deref(), Some("https://example.org"));
    assert!(matches!(
        app.set_media_bank_on(code, true),
        Err(BankSettingError::NotTested)
    ));

    // A test that finds nothing notes nothing.
    assert!(!tested(&app, id));
    let bank = fake(&h, &app, id);
    let moon = BankResult {
        file: "https://example.org/file/1.jpg".into(),
        thumbnail: "https://example.org/thumb/1.jpg".into(),
        ..result(code, 1, "cc-by-4.0")
    };
    // Nor one whose files are on a host the description does not list.
    let elsewhere = BankResult {
        file: "https://cdn.elsewhere.test/1.jpg".into(),
        ..moon.clone()
    };
    bank.answer(crate::TEST_TERM, vec![elsewhere]);
    assert!(!tested(&app, id));
    bank.answer(crate::TEST_TERM, vec![moon]);
    assert!(tested(&app, id));
    app.set_media_bank_on(code, true).unwrap();
    assert!(app.custom_banks().unwrap()[0].on);
    assert!(app.banks_switched_on().unwrap().contains(&code));
}

#[test]
fn a_search_holds_a_custom_banks_results_to_its_hosts_and_the_record_keeps_its_claim() {
    let h = Harness::new();
    let app = h.start();
    let folder = tempfile::tempdir().unwrap();
    let id = app
        .add_custom_bank_file(&write(folder.path(), "a.yaml", &yaml("Archive", 3, false)))
        .unwrap()
        .id();
    let code = BankCode::Custom(id);
    let bank = fake(&h, &app, id);
    let claim = |value: &str| {
        let description = app.banks.description(code).unwrap();
        bardo_domain::claim_json(&description, &serde_json::json!(value))
    };
    let ours = BankResult {
        file: "https://example.org/file/1.jpg".into(),
        thumbnail: "https://example.org/thumb/1.jpg".into(),
        raw_licence: claim(" CC-BY-4.0 "),
        ..result(code, 1, "cc-by-4.0")
    };
    let elsewhere = BankResult {
        id: "2".into(),
        page: "https://example.org/page/2".into(),
        file: "https://cdn.elsewhere.test/2.jpg".into(),
        ..ours.clone()
    };
    bank.answer(crate::TEST_TERM, vec![ours.clone()]);
    assert!(tested(&app, id));
    app.set_media_bank_on(code, true).unwrap();
    // A page elsewhere, which credits would link to, is left out too.
    let page_elsewhere = BankResult {
        id: "3".into(),
        page: "https://pages.elsewhere.test/3".into(),
        ..ours.clone()
    };
    bank.answer("moon", vec![ours.clone(), elsewhere, page_elsewhere]);
    let video = with_terms(&app, &["moon"]);
    done(&app, app.search_media_banks(video.id, &[]).unwrap());
    let pool = app.media_pool(video.id).unwrap();
    assert_eq!(pool.shown.len(), 1);
    assert_eq!(pool.tally.left_out.hosts, 2, "a file and a page elsewhere");
    assert!(pool.banks_on.contains(&code));

    // Downloaded: the record names the description and keeps its claim.
    let mut bytes = JPEG.to_vec();
    bytes.extend_from_slice(ours.file.as_bytes());
    h.media.probes.lock().unwrap().insert(
        String::from_utf8_lossy(&bytes).into_owned(),
        MediaInfo {
            duration: Duration::ZERO,
            video: Some(VideoStream {
                codec: "mjpeg".into(),
                width: 1600,
                height: 900,
                frame_rate: (25, 1),
            }),
            audio: None,
        },
    );
    bank.give(&ours, &bytes);
    let candidate = pool.shown[0].candidate.id;
    done(&app, app.approve_candidate(video.id, candidate).unwrap());
    let pool = app.media_pool(video.id).unwrap();
    assert_eq!(pool.shown[0].candidate.state, CandidateState::Approved);
    let rights = h.db.media_rights(video.id).unwrap();
    let record = &rights.licences[0];
    assert_eq!(record.bank, "Archive");
    assert_eq!(
        record.licence,
        LicenceCode::CcBy(bardo_domain::CcVersion::V4_0)
    );
    let mapping = record.mapping.as_ref().unwrap();
    assert_eq!(mapping.description, "Archive");
    assert_eq!(mapping.version, "3");
    assert_eq!(mapping.raw_value, "CC-BY-4.0");
}

#[test]
fn a_new_version_is_switched_off_and_tested_again_and_keeps_its_key() {
    let h = Harness::new();
    let app = h.start();
    let folder = tempfile::tempdir().unwrap();
    let id = app
        .add_custom_bank_file(&write(
            folder.path(),
            "a.json.yaml",
            &yaml("Archive", 1, true),
        ))
        .unwrap()
        .id();
    let code = BankCode::Custom(id);
    // A key is needed to test it, and to switch it on.
    assert!(matches!(
        app.bank_test(code),
        Err(BankSettingError::NeedsKey)
    ));
    app.save_bank_key(code, "archive-key-123").unwrap();
    assert!(
        !app.custom_banks().unwrap()[0].on,
        "saving a key does not skip the test"
    );
    let bank = fake(&h, &app, id);
    bank.answer(crate::TEST_TERM, vec![result(code, 1, "cc-by-4.0")]);
    assert!(tested(&app, id));
    app.set_media_bank_on(code, true).unwrap();
    assert_eq!(
        bank.searched.lock().unwrap().last().unwrap().1.as_deref(),
        Some("archive-key-123")
    );

    let replaced = app
        .add_custom_bank_file(&write(folder.path(), "b.yaml", &yaml("ARCHIVE", 2, true)))
        .unwrap();
    assert_eq!(replaced, CustomBankAdded::Replaced(id));
    let held = &app.custom_banks().unwrap()[0];
    assert_eq!(held.description.version, 2);
    assert!(!held.on && !held.tested && held.key_saved);
    // A test of the old version notes nothing for the new one.
    let old = BankDescription::read(yaml("Archive", 1, true).as_bytes(), DescriptionSyntax::Yaml)
        .unwrap();
    assert!(!app.custom_bank_tested(id, &old).unwrap());

    app.remove_custom_bank(id).unwrap();
    assert!(app.custom_banks().unwrap().is_empty());
    assert!(
        app.bank_keys
            .bank_key(app.profile().id, code)
            .unwrap()
            .is_none(),
        "the key goes with it"
    );
}

#[test]
fn a_description_that_is_not_one_is_refused_with_why() {
    let h = Harness::new();
    let app = h.start();
    let folder = tempfile::tempdir().unwrap();
    let refused = |file: &str, text: &str| {
        app.add_custom_bank_file(&write(folder.path(), file, text))
            .unwrap_err()
    };
    let error = refused("bank.txt", &yaml("Archive", 1, false));
    assert!(matches!(
        error,
        CustomBankError::Description(DescriptionError::Extension)
    ));
    let big = format!("{}#{}", yaml("Archive", 1, false), "x".repeat(70_000));
    assert!(matches!(
        refused("big.yaml", &big),
        CustomBankError::Description(DescriptionError::TooLarge)
    ));
    let error = refused("p.yaml", &yaml("Pixabay", 1, false));
    assert_eq!(
        description_problem(&app, &error),
        "Pixabay is a built-in bank: a description cannot replace it."
    );
    let error = refused(
        "h.yaml",
        &yaml("Archive", 1, false).replace("api.example.org]", "api.example.org, localhost]"),
    );
    assert_eq!(
        description_problem(&app, &error),
        "localhost may not be listed: an IP address, localhost or a local name, a wildcard or a social network's host is never a bank's."
    );
    assert!(app.custom_banks().unwrap().is_empty());
}

#[test]
fn custom_banks_travel_in_the_settings_file_switched_off_with_a_ticked_key() {
    let h = Harness::new();
    let app = h.start();
    let folder = tempfile::tempdir().unwrap();
    let id = app
        .add_custom_bank_file(&write(folder.path(), "a.yaml", &yaml("Archive", 1, true)))
        .unwrap()
        .id();
    let code = BankCode::Custom(id);
    app.save_bank_key(code, "archive-key-123").unwrap();
    fake(&h, &app, id).answer(crate::TEST_TERM, vec![result(code, 1, "cc-by-4.0")]);
    assert!(tested(&app, id));
    app.set_media_bank_on(code, true).unwrap();

    let other = Harness::new();
    let mut there = other.start();
    crate::settings_transfer::tests::carry(&app, &mut there);
    let banks = there.custom_banks().unwrap();
    assert_eq!(banks.len(), 1);
    assert_eq!(banks[0].id, id);
    assert_eq!(banks[0].description.name, "Archive");
    assert!(banks[0].key_saved);
    assert!(!banks[0].on && !banks[0].tested, "tried again before use");
}

/// The guide's example is the description the domain's tests read, word
/// for word, in both languages: a reader who copies it gets a bank Bardo
/// accepts.
#[test]
fn the_guides_example_description_is_one_bardo_accepts() {
    // A Windows checkout may end its lines with CRLF.
    let example =
        include_str!("../../../domain/src/bank_description/example.yaml").replace("\r\n", "\n");
    let example = example.trim_end();
    BankDescription::read(example.as_bytes(), DescriptionSyntax::Yaml).unwrap();
    for page in [
        include_str!("../../../../docs/guide/en-US/media-banks.md"),
        include_str!("../../../../docs/guide/pt-BR/media-banks.md"),
    ] {
        assert!(
            page.replace("\r\n", "\n")
                .contains(&format!("```yaml\n{example}\n```")),
            "the guide's YAML example differs from example.yaml"
        );
    }
}

#[test]
fn a_new_version_that_sends_the_key_elsewhere_drops_it_and_a_search_skips_it_untested() {
    let h = Harness::new();
    let app = h.start();
    let folder = tempfile::tempdir().unwrap();
    let id = app
        .add_custom_bank_file(&write(folder.path(), "a.yaml", &yaml("Archive", 1, true)))
        .unwrap()
        .id();
    let code = BankCode::Custom(id);
    app.save_bank_key(code, "archive-key-123").unwrap();
    let bank = fake(&h, &app, id);
    bank.answer(crate::TEST_TERM, vec![result(code, 1, "cc-by-4.0")]);
    assert!(tested(&app, id));
    app.set_media_bank_on(code, true).unwrap();
    let video = with_terms(&app, &["moon"]);
    // Asked for while the bank was on, then replaced before it ran.
    let job = app.search_media_banks(video.id, &[]).unwrap();
    let moved = yaml("Archive", 2, true)
        .replace(
            "https://api.example.org/search",
            "https://other.example.org/search",
        )
        .replace(
            "[example.org, api.example.org]",
            "[example.org, other.example.org]",
        );
    app.add_custom_bank_file(&write(folder.path(), "b.yaml", &moved))
        .unwrap();
    let held = &app.custom_banks().unwrap()[0];
    assert!(!held.key_saved, "the key is not sent to another host");
    let asked = bank.searched.lock().unwrap().len();
    done(&app, job);
    assert_eq!(
        bank.searched.lock().unwrap().len(),
        asked,
        "an untested version is not searched"
    );
}

#[test]
fn a_custom_banks_key_ticked_alone_brings_its_description() {
    let h = Harness::new();
    let app = h.start();
    let folder = tempfile::tempdir().unwrap();
    let id = app
        .add_custom_bank_file(&write(folder.path(), "a.yaml", &yaml("Archive", 1, true)))
        .unwrap()
        .id();
    app.save_bank_key(BankCode::Custom(id), "archive-key-123")
        .unwrap();
    let other = Harness::new();
    let mut there = other.start();
    crate::settings_transfer::tests::carry_only(&app, &mut there, |item| {
        matches!(item, crate::SettingsItem::BankKey(BankCode::Custom(_)))
    });
    let banks = there.custom_banks().unwrap();
    assert_eq!(banks.len(), 1);
    assert!(banks[0].key_saved && !banks[0].on && !banks[0].tested);
}

#[test]
fn a_title_that_holds_braces_is_shown_as_written() {
    let h = Harness::new();
    let app = h.start();
    let claim = crate::LicenceClaim {
        title: "Moon {value} {licence}".into(),
        description: "Archive".into(),
        version: "1".into(),
        value: "by".into(),
        licence: LicenceCode::Cc0,
    };
    assert_eq!(
        app.licence_claim(&claim),
        "“Moon {value} {licence}”: Archive (version 1) read “by” as CC0 1.0."
    );
}
