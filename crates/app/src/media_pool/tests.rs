//! The media pool (#440): searching the banks switched on, the counts of
//! what was left out, thumbnails, approving and downloading through a
//! bank, rejecting, the banks' switches and keys, and the version's copy.

use std::sync::atomic::Ordering;

use bardo_domain::{
    AssetSource, BankCode, BankError, BankFailure, CandidateState, JobFailureKind, JobState,
    LicenceCode, Mark, Marks, MediaAssetRepository, MediaKind, MediaRightsRepository, PoolError,
    VideoProject, reaches_the_bin,
};
use bardo_media::ffmpeg::{MediaInfo, VideoStream};

use super::testing::{FakeBank, JPEG, refused, result};
use super::*;
use crate::scenes::tests::{Harness, done, project, wait_done};

/// A harness with `banks`, kept so the test can set their answers.
fn with_banks(banks: &[BankCode]) -> (Harness, Vec<Arc<FakeBank>>) {
    let mut h = Harness::new();
    let fakes: Vec<Arc<FakeBank>> = banks
        .iter()
        .map(|code| Arc::new(FakeBank::new(*code)))
        .collect();
    h.banks = fakes.iter().map(|bank| Arc::clone(bank) as _).collect();
    (h, fakes)
}

/// A video whose dossier has the media terms `terms`.
fn with_terms(app: &Bardo, terms: &[&str]) -> VideoProject {
    let video = project(app);
    app.start_dossier(video.id, Marks::of(&[Mark::Fact]))
        .unwrap();
    for term in terms {
        app.add_dossier_media_term(video.id, term, "").unwrap();
    }
    video
}

fn searched(app: &Bardo, video: VideoProjectId) -> MediaPool {
    done(app, app.search_media_banks(video, &[]).unwrap());
    app.media_pool(video).unwrap()
}

fn picture(width: u32, height: u32) -> MediaInfo {
    MediaInfo {
        duration: Duration::ZERO,
        video: Some(VideoStream {
            codec: "mjpeg".into(),
            width,
            height,
            frame_rate: (25, 1),
        }),
        audio: None,
    }
}

/// The bytes a download of result `n` writes, probed as `info`.
fn file_of(h: &Harness, bank: &FakeBank, result: &BankResult, info: MediaInfo) -> Vec<u8> {
    let mut bytes = JPEG.to_vec();
    bytes.extend_from_slice(result.file.as_bytes());
    h.media
        .probes
        .lock()
        .unwrap()
        .insert(String::from_utf8_lossy(&bytes).into_owned(), info);
    bank.give(result, &bytes);
    bytes
}

use bardo_domain::BankResult;

#[test]
fn a_search_keeps_offered_results_counts_the_rest_and_keeps_thumbnails() {
    let (h, banks) = with_banks(&[BankCode::Commons]);
    let app = h.start();
    let video = with_terms(&app, &["moon"]);
    let mut on_a_network = result(BankCode::Commons, 3, "cc-by-4.0");
    on_a_network.origins = vec!["https://www.youtube.com/watch?v=x".into()];
    let mut unknown = result(BankCode::Commons, 4, "cc-by-4.0");
    unknown.stated = vec![bardo_domain::LicenceReading::Unknown];
    let mut under_nc = result(BankCode::Commons, 2, "cc-by-nc-4.0");
    under_nc.stated = vec![refused()];
    banks[0].answer(
        "moon",
        vec![
            result(BankCode::Commons, 1, "cc-by-4.0"),
            under_nc,
            on_a_network,
            unknown,
        ],
    );

    let pool = searched(&app, video.id);
    assert_eq!(pool.shown.len(), 1);
    let item = &pool.shown[0];
    assert_eq!(
        item.candidate.licence,
        LicenceCode::CcBy(bardo_domain::CcVersion::V4_0)
    );
    // Credit text holds no markup, mention or tag.
    assert_eq!(item.candidate.title, "Moon 1");
    assert_eq!(item.candidate.author, "someone space");
    assert_eq!(item.candidate.term, "moon");
    assert_eq!(item.candidate.state, CandidateState::Waiting);
    assert!(item.thumbnail.is_some(), "its thumbnail is kept");
    assert_eq!(item.download, Download::None);
    assert_eq!(pool.tally.added, 1);
    assert_eq!(pool.tally.left_out.licence, 2);
    assert_eq!(pool.tally.left_out.networks, 1);
    assert!(pool.tally.failed.is_empty());
    assert!(pool.tally.finished_at.is_some());
    assert_eq!(pool.missing_thumbnails, 0);
    assert_eq!(pool.searching, None);

    // Searching again adds nothing it holds, and a rejected candidate
    // stays rejected.
    app.reject_candidate(video.id, item.candidate.id).unwrap();
    let pool = searched(&app, video.id);
    assert!(pool.shown.is_empty());
    assert_eq!(pool.rejected.len(), 1);
    assert_eq!(pool.tally.added, 0);
    assert_eq!(pool.tally.left_out.known, 1);
    assert_eq!(banks[0].searches(), ["moon", "moon"]);
}

#[test]
fn a_search_needs_terms_and_a_bank() {
    let (h, _banks) = with_banks(&[BankCode::Commons]);
    let app = h.start();
    let video = project(&app);
    assert!(matches!(
        app.search_media_banks(video.id, &[]),
        Err(MediaPoolError::NoTerms)
    ));
    let video = with_terms(&app, &["moon", "lander"]);
    // Ticked terms only: an index past the list picks nothing.
    assert!(matches!(
        app.search_media_banks(video.id, &[7]),
        Err(MediaPoolError::NoTerms)
    ));
    for bank in BankCode::ALL {
        let _ = app.set_media_bank_on(bank, false);
    }
    assert!(matches!(
        app.search_media_banks(video.id, &[]),
        Err(MediaPoolError::NoBanks)
    ));
}

#[test]
fn only_the_ticked_terms_are_searched() {
    let (h, banks) = with_banks(&[BankCode::Nasa]);
    let app = h.start();
    let video = with_terms(&app, &["moon", "lander", "rocket"]);
    done(&app, app.search_media_banks(video.id, &[0, 2]).unwrap());
    assert_eq!(banks[0].searches(), ["moon", "rocket"]);
}

#[test]
fn a_bank_that_fails_sits_the_search_out_and_the_others_go_on() {
    let (h, banks) = with_banks(&[BankCode::Commons, BankCode::Nasa]);
    let app = h.start();
    let video = with_terms(&app, &["moon", "lander"]);
    *banks[0].failing.lock().unwrap() = Some(BankError::Limit { wait: None });
    banks[1].answer("lander", vec![result(BankCode::Nasa, 1, "us-gov")]);

    let pool = searched(&app, video.id);
    assert_eq!(
        banks[0].searches(),
        ["moon"],
        "not asked again once limited"
    );
    assert_eq!(banks[1].searches(), ["moon", "lander"]);
    assert_eq!(pool.shown.len(), 1);
    assert_eq!(pool.tally.failed, [(BankCode::Commons, BankFailure::Limit)]);
}

#[test]
fn keyed_banks_are_off_until_their_key_is_saved_and_search_with_it() {
    let (h, banks) = with_banks(&[BankCode::Pexels]);
    let app = h.start();
    let pexels = app
        .media_banks()
        .unwrap()
        .into_iter()
        .find(|setting| setting.bank == BankCode::Pexels)
        .unwrap();
    assert_eq!((pexels.on, pexels.key_saved), (false, false));
    // Keyless banks are on by default.
    assert!(
        app.media_banks()
            .unwrap()
            .iter()
            .any(|s| s.bank == BankCode::Commons && s.on)
    );
    assert!(matches!(
        app.set_media_bank_on(BankCode::Pexels, true),
        Err(BankSettingError::NeedsKey)
    ));
    assert!(matches!(
        app.save_bank_key(BankCode::Pexels, "short"),
        Err(BankSettingError::Key(_))
    ));
    assert!(matches!(
        app.save_bank_key(BankCode::Commons, "abcdefgh12345"),
        Err(BankSettingError::TakesNoKey)
    ));
    app.save_bank_key(BankCode::Pexels, "pexels-key-123456")
        .unwrap();
    let pexels = app
        .media_banks()
        .unwrap()
        .into_iter()
        .find(|setting| setting.bank == BankCode::Pexels)
        .unwrap();
    assert_eq!((pexels.on, pexels.key_saved), (true, true));
    // The key is masked wherever Bardo writes text out.
    assert!(
        !app.redactor()
            .redact("pexels-key-123456")
            .contains("pexels-key")
    );

    for bank in [BankCode::Commons, BankCode::Openverse, BankCode::Nasa] {
        app.set_media_bank_on(bank, false).unwrap();
    }
    let video = with_terms(&app, &["moon"]);
    banks[0].answer("moon", vec![result(BankCode::Pexels, 1, "pexels")]);
    let pool = searched(&app, video.id);
    assert_eq!(pool.shown.len(), 1);
    assert_eq!(pool.banks_on, [BankCode::Pexels]);
    assert!(pool.shows(BankCode::Pexels));
    let sent = banks[0].searched.lock().unwrap().clone();
    assert_eq!(
        sent,
        [("moon".to_owned(), Some("pexels-key-123456".to_owned()))]
    );

    // Test search, with the key.
    assert_eq!(
        app.bank_test(BankCode::Pexels)
            .unwrap()
            .unwrap()
            .run()
            .map(|found| found.count),
        Ok(1)
    );
    assert_eq!(banks[0].searches().last().unwrap(), TEST_TERM);

    // Without its key, it is off again and cannot be tested.
    app.remove_bank_key(BankCode::Pexels).unwrap();
    assert!(
        !app.media_banks()
            .unwrap()
            .iter()
            .any(|s| s.bank == BankCode::Pexels && s.on)
    );
    assert!(matches!(
        app.bank_test(BankCode::Pexels),
        Err(BankSettingError::NeedsKey)
    ));
}

#[test]
fn a_keyed_bank_whose_key_went_says_so_in_the_tally() {
    let (h, banks) = with_banks(&[BankCode::Pixabay]);
    let app = h.start();
    app.save_bank_key(BankCode::Pixabay, "pixabay-key-123456")
        .unwrap();
    for bank in [BankCode::Commons, BankCode::Openverse, BankCode::Nasa] {
        app.set_media_bank_on(bank, false).unwrap();
    }
    let video = with_terms(&app, &["moon"]);
    let job = app.search_media_banks(video.id, &[]).unwrap();
    // Gone from Credential Manager between the click and the run.
    app.bank_keys
        .delete_bank_key(app.profile().id, BankCode::Pixabay)
        .unwrap();
    done(&app, job);
    let pool = app.media_pool(video.id).unwrap();
    assert_eq!(pool.tally.failed, [(BankCode::Pixabay, BankFailure::NoKey)]);
    assert!(banks[0].searches().is_empty());
}

#[test]
fn approving_downloads_the_file_into_found_media_with_its_record() {
    let (h, banks) = with_banks(&[BankCode::Nasa]);
    let app = h.start();
    let video = with_terms(&app, &["moon"]);
    let found = result(BankCode::Nasa, 1, "us-gov");
    banks[0].answer("moon", vec![found.clone()]);
    let bytes = file_of(&h, &banks[0], &found, picture(4000, 3000));
    let pool = searched(&app, video.id);
    let candidate = pool.shown[0].candidate.clone();

    let job = app.approve_candidate(video.id, candidate.id).unwrap();
    // Approved twice: refused, and no second download.
    assert!(matches!(
        app.approve_candidate(video.id, candidate.id),
        Err(MediaPoolError::Pool(PoolError::AlreadyApproved))
    ));
    done(&app, job);

    let pool = app.media_pool(video.id).unwrap();
    let item = &pool.shown[0];
    assert_eq!(item.candidate.state, CandidateState::Approved);
    assert_eq!(item.download, Download::Done);
    let asset_id = item.candidate.asset.unwrap();
    let asset =
        h.db.media_assets(video.id)
            .unwrap()
            .into_iter()
            .find(|asset| asset.id == asset_id)
            .unwrap();
    assert_eq!(asset.source, AssetSource::Found);
    assert_eq!(asset.kind, MediaKind::Picture);
    assert_eq!(asset.duration, Duration::ZERO);
    assert_eq!(asset.name, "Moon 1");
    // Named by its checksum, and read with its own demuxer only.
    let checksum = hex(&bytes);
    assert_eq!(asset.file, format!("{checksum}.jpg"));
    assert_eq!(h.files.read(video.id, &asset.file).unwrap(), bytes);
    let read = h.media.demuxers.lock().unwrap().clone();
    assert_eq!(read.len(), 1);
    assert_eq!(read[0].1, "jpeg_pipe");

    let rights = h.db.media_rights(video.id).unwrap();
    assert_eq!(rights.licences.len(), 1);
    let record = &rights.licences[0];
    assert_eq!(record.asset, asset.id);
    assert_eq!(record.bank, "nasa");
    assert_eq!(record.page, found.page);
    assert_eq!(record.licence, LicenceCode::UsGov);
    assert_eq!(record.checksum, checksum);
    assert_eq!(record.size, bytes.len() as u64);
    assert_eq!(
        record.credit_line,
        "Moon 1 by someone space (US government work, via NASA Image and Video Library)"
    );
    assert_eq!(record.conditions, LicenceCode::UsGov.conditions());
    // Found media waits for attribution, out of the media bin.
    assert!(!reaches_the_bin(&asset, None));

    // A downloaded candidate cannot be rejected.
    assert!(matches!(
        app.reject_candidate(video.id, candidate.id),
        Err(MediaPoolError::Pool(PoolError::Downloaded))
    ));
}

fn hex(bytes: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[test]
fn the_same_file_is_kept_once() {
    let (h, banks) = with_banks(&[BankCode::Nasa]);
    let app = h.start();
    let video = with_terms(&app, &["moon"]);
    let (first, second) = (
        result(BankCode::Nasa, 1, "us-gov"),
        result(BankCode::Nasa, 2, "us-gov"),
    );
    banks[0].answer("moon", vec![first.clone(), second.clone()]);
    let bytes = file_of(&h, &banks[0], &first, picture(800, 600));
    banks[0].give(&second, &bytes);
    let pool = searched(&app, video.id);
    for item in &pool.shown {
        done(
            &app,
            app.approve_candidate(video.id, item.candidate.id).unwrap(),
        );
    }
    let pool = app.media_pool(video.id).unwrap();
    assert_eq!(pool.shown[0].candidate.asset, pool.shown[1].candidate.asset);
    let found: Vec<_> =
        h.db.media_assets(video.id)
            .unwrap()
            .into_iter()
            .filter(|asset| asset.source == AssetSource::Found)
            .collect();
    assert_eq!(found.len(), 1);
}

#[test]
fn a_file_the_sidecar_refuses_is_not_kept_and_its_candidate_waits_again() {
    let (h, banks) = with_banks(&[BankCode::Nasa]);
    let app = h.start();
    let video = with_terms(&app, &["moon"]);
    let found = result(BankCode::Nasa, 1, "us-gov");
    banks[0].answer("moon", vec![found.clone()]);
    let bytes = file_of(&h, &banks[0], &found, picture(13_000, 600));
    let pool = searched(&app, video.id);
    let candidate = pool.shown[0].candidate.id;

    let job = wait_done(&app, app.approve_candidate(video.id, candidate).unwrap());
    assert_eq!(job.state(), JobState::Failed);
    assert_eq!(job.failure().unwrap().kind, JobFailureKind::Media);
    let pool = app.media_pool(video.id).unwrap();
    assert_eq!(pool.shown[0].candidate.state, CandidateState::Waiting);
    assert_eq!(pool.shown[0].candidate.asset, None);
    assert!(!h.files.exists(video.id, &format!("{}.jpg", hex(&bytes))));
    assert!(h.db.media_assets(video.id).unwrap().is_empty());
}

#[test]
fn a_bank_that_refuses_the_file_fails_the_download_and_it_can_be_asked_again() {
    let (h, banks) = with_banks(&[BankCode::Nasa]);
    let app = h.start();
    let video = with_terms(&app, &["moon"]);
    let found = result(BankCode::Nasa, 1, "us-gov");
    banks[0].answer("moon", vec![found.clone()]);
    file_of(&h, &banks[0], &found, picture(800, 600));
    let candidate = searched(&app, video.id).shown[0].candidate.id;
    *banks[0].download_failing.lock().unwrap() =
        Some(BankError::Refused(bardo_domain::FetchRefusal::TooLarge));

    let job = wait_done(&app, app.approve_candidate(video.id, candidate).unwrap());
    assert_eq!(job.state(), JobState::Failed);
    assert_eq!(job.failure().unwrap().kind, JobFailureKind::RequestFailed);
    let pool = app.media_pool(video.id).unwrap();
    assert_eq!(pool.shown[0].download, Download::Failed);

    *banks[0].download_failing.lock().unwrap() = None;
    done(&app, app.download_candidate(video.id, candidate).unwrap());
    assert_eq!(
        app.media_pool(video.id).unwrap().shown[0].download,
        Download::Done
    );
    assert_eq!(banks[0].downloads.load(Ordering::SeqCst), 2);
}

#[test]
fn pixabay_waits_for_the_review_and_sharealike_for_the_setting() {
    let (h, banks) = with_banks(&[BankCode::Commons]);
    let app = h.start();
    let video = with_terms(&app, &["moon"]);
    banks[0].answer("moon", vec![result(BankCode::Commons, 1, "cc-by-sa-4.0")]);
    // Off: left out of the search for its licence.
    let pool = searched(&app, video.id);
    assert!(pool.shown.is_empty());
    assert_eq!(pool.tally.left_out.licence, 1);

    let mut app = app;
    app.set_allow_share_alike(true).unwrap();
    let pool = searched(&app, video.id);
    assert_eq!(pool.shown.len(), 1);
    let candidate = pool.shown[0].candidate.id;
    // Turned off again: kept, hidden, and not approvable.
    app.set_allow_share_alike(false).unwrap();
    let pool = app.media_pool(video.id).unwrap();
    assert_eq!((pool.shown.len(), pool.hidden), (0, 1));
    assert!(matches!(
        app.approve_candidate(video.id, candidate),
        Err(MediaPoolError::Pool(PoolError::NotOffered))
    ));

    // A Pixabay candidate cannot be approved before the media review.
    let mut pixabay = MediaCandidate {
        bank: BankCode::Pixabay,
        licence: LicenceCode::Pixabay,
        stated: vec![LicenceCode::Pixabay],
        ..app.media_pool.candidates(video.id).unwrap()[0].clone()
    };
    pixabay.id = CandidateId::new();
    pixabay.page = "https://pixabay.com/photos/moon-9/".into();
    pixabay.file = "https://cdn.pixabay.com/moon-9.jpg".into();
    app.media_pool.add_candidates(&[pixabay.clone()]).unwrap();
    let pool = app.media_pool(video.id).unwrap();
    let item = pool
        .shown
        .iter()
        .find(|item| item.candidate.id == pixabay.id)
        .unwrap();
    assert_eq!(item.not_approvable, Some(PoolError::NeedsReview));
    assert!(matches!(
        app.approve_candidate(video.id, pixabay.id),
        Err(MediaPoolError::Pool(PoolError::NeedsReview))
    ));
}

#[test]
fn missing_thumbnails_are_fetched_again_and_previews_are_not_kept() {
    let (h, banks) = with_banks(&[BankCode::Nasa]);
    let app = h.start();
    let video = with_terms(&app, &["moon"]);
    banks[0].answer("moon", vec![result(BankCode::Nasa, 1, "us-gov")]);
    *banks[0].thumbnail_failing.lock().unwrap() = Some(BankError::Unreachable("down".into()));
    let pool = searched(&app, video.id);
    assert_eq!(pool.missing_thumbnails, 1);
    assert!(pool.shown[0].thumbnail.is_none());

    *banks[0].thumbnail_failing.lock().unwrap() = None;
    let fetch = app.thumbnail_fetch(video.id).unwrap().unwrap();
    assert_eq!(fetch.run(&AtomicBool::new(false)), 1);
    let pool = app.media_pool(video.id).unwrap();
    assert_eq!(pool.missing_thumbnails, 0);
    assert!(app.thumbnail_fetch(video.id).unwrap().is_none());

    let preview = app
        .candidate_preview(video.id, pool.shown[0].candidate.id)
        .unwrap()
        .unwrap();
    assert!(preview.run().unwrap().starts_with(b"preview of"));
}

#[test]
fn rejecting_before_its_download_runs_keeps_nothing() {
    let (h, banks) = with_banks(&[BankCode::Nasa]);
    let app = h.start();
    let video = with_terms(&app, &["moon"]);
    let found = result(BankCode::Nasa, 1, "us-gov");
    banks[0].answer("moon", vec![found.clone()]);
    file_of(&h, &banks[0], &found, picture(800, 600));
    let candidate = searched(&app, video.id).shown[0].candidate.id;
    // Approved, then rejected before any download ran.
    let mut held = app.pool_candidate(video.id, candidate).unwrap();
    held.approve(false).unwrap();
    app.media_pool.update_candidate(&held).unwrap();
    app.reject_candidate(video.id, candidate).unwrap();
    let job = app.enqueue_download(video.id, candidate).unwrap();
    done(&app, job);
    assert_eq!(banks[0].downloads.load(Ordering::SeqCst), 0);
    assert!(h.db.media_assets(video.id).unwrap().is_empty());
    let pool = app.media_pool(video.id).unwrap();
    assert_eq!(pool.rejected.len(), 1);
}

#[test]
fn a_stored_row_that_may_not_be_approved_is_never_downloaded() {
    let (h, banks) = with_banks(&[BankCode::Pixabay]);
    let app = h.start();
    app.save_bank_key(BankCode::Pixabay, "pixabay-key-123")
        .unwrap();
    let video = with_terms(&app, &["moon"]);
    let found = result(BankCode::Pixabay, 1, "pixabay");
    banks[0].answer("moon", vec![found.clone()]);
    file_of(&h, &banks[0], &found, picture(800, 600));
    let candidate = searched(&app, video.id).shown[0].candidate.id;
    // A package may carry a Pixabay picture marked approved: it still waits
    // for the media review.
    let mut held = app.pool_candidate(video.id, candidate).unwrap();
    held.state = CandidateState::Approved;
    held.title = "<b>Moon</b> @someone".into();
    app.media_pool.update_candidate(&held).unwrap();
    assert!(matches!(
        app.download_candidate(video.id, candidate),
        Err(MediaPoolError::Pool(PoolError::NeedsReview))
    ));
    let job = app.enqueue_download(video.id, candidate).unwrap();
    done(&app, job);
    assert_eq!(banks[0].downloads.load(Ordering::SeqCst), 0);
    assert!(h.db.media_assets(video.id).unwrap().is_empty());
}

#[test]
fn a_card_says_what_stands_where_approve_would() {
    let (h, banks) = with_banks(&[BankCode::Nasa]);
    let app = h.start();
    let video = with_terms(&app, &["moon"]);
    let found = result(BankCode::Nasa, 1, "us-gov");
    banks[0].answer("moon", vec![found.clone()]);
    file_of(&h, &banks[0], &found, picture(800, 600));
    let pool = searched(&app, video.id);
    let item = &pool.shown[0];
    let candidate = item.candidate.id;
    // Waiting: Approve is offered, and it can be rejected.
    assert_eq!(item.standing(), Standing::Approve);
    assert!(item.rejectable());
    assert!(!item.retryable());

    // Rejected: it may still be approved, and is not rejected twice.
    app.reject_candidate(video.id, candidate).unwrap();
    let pool = app.media_pool(video.id).unwrap();
    assert_eq!(pool.rejected[0].standing(), Standing::Approve);
    assert!(!pool.rejected[0].rejectable());

    // A download that failed stands there, with Download again.
    *banks[0].download_failing.lock().unwrap() =
        Some(BankError::Refused(bardo_domain::FetchRefusal::TooLarge));
    wait_done(&app, app.approve_candidate(video.id, candidate).unwrap());
    let pool = app.media_pool(video.id).unwrap();
    assert_eq!(pool.shown[0].standing(), Standing::File(Download::Failed));
    assert!(pool.shown[0].retryable());
    assert!(pool.shown[0].rejectable());

    // In the project: nothing left to approve, reject or download.
    *banks[0].download_failing.lock().unwrap() = None;
    done(&app, app.download_candidate(video.id, candidate).unwrap());
    let pool = app.media_pool(video.id).unwrap();
    assert_eq!(pool.shown[0].standing(), Standing::File(Download::Done));
    assert!(!pool.shown[0].rejectable());
    assert!(!pool.shown[0].retryable());
}

#[test]
fn the_tally_adds_up_what_a_search_left_out() {
    let left = bardo_domain::LeftOutCount {
        licence: 7,
        networks: 1,
        hosts: 2,
        known: 3,
    };
    assert_eq!(left.total(), 13);
    assert_eq!(bardo_domain::LeftOutCount::default().total(), 0);
}
