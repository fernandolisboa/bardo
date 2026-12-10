//! Attribution in every post (#442): the block in the post's text or on
//! the card the render ends on, the refusal when neither carries it,
//! credits on screen, and the free re-check of the pages.

use std::sync::atomic::AtomicBool;
use std::time::Duration;

use bardo_domain::{
    BankCode, BankResult, BasisKind, DeclarationDraft, FoundKind, LicenceCode, LicenceReading,
    MediaRightsRepository, Network, Placement, RenderRepository, Track, VideoMetadataDraft,
    card_pointer,
};
use bardo_media::ffmpeg::{AudioStream, MediaInfo, VideoStream};

use super::*;
use crate::editor::{EditAction, Editor};
use crate::export::tests::{Setup, generated, target, unrendered_in};
use crate::export::{ExportBlock, ExportError};
use crate::media_pool::testing::FakeBank;
use crate::render::tests::{checked, render_all};
use crate::scenes::tests::Harness;
use crate::scenes::tests::done;
use bardo_domain::METADATA_FILE;

fn footage(seconds: u64) -> MediaInfo {
    MediaInfo {
        duration: Duration::from_secs(seconds),
        video: Some(VideoStream {
            codec: "h264".into(),
            width: 1920,
            height: 1080,
            frame_rate: (30, 1),
        }),
        audio: Some(AudioStream {
            codec: "aac".into(),
            sample_rate: 48_000,
            channels: 2,
        }),
    }
}

fn settle(app: &Bardo, editor: &mut Editor) {
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    loop {
        app.refresh_editor(editor).unwrap();
        if !editor.view().is_building() {
            return;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "proxies never settled"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// The project, not rendered yet, with a publisher's trailer declared
/// under its press kit on the cut. Its accounts: YouTube (with a footer)
/// and TikTok.
fn credited() -> (Setup, MediaAsset, Editor) {
    credited_in(Harness::new())
}

/// `credited`, on harness `h`.
fn credited_in(h: Harness) -> (Setup, MediaAsset, Editor) {
    let s = unrendered_in(h, &[]);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("trailer.mp4");
    std::fs::write(&path, b"trailer.mp4").unwrap();
    s.h.media
        .probes
        .lock()
        .unwrap()
        .insert("trailer.mp4".into(), footage(6));
    let draft = DeclarationDraft {
        basis: BasisKind::PressKit,
        detail: "https://press.example.com/kit".into(),
        credit_line: "Courtesy of Studio Name".into(),
        notice: "Not endorsed by Studio Name.".into(),
        confirmed: true,
    };
    let asset = s
        .app
        .declared_import(s.project.id)
        .unwrap()
        .run(&path, &draft)
        .unwrap();
    let mut editor = s.app.open_editor(s.project.id).unwrap();
    settle(&s.app, &mut editor);
    s.app
        .edit(
            &mut editor,
            EditAction::Place {
                asset: asset.id,
                track: Track::Video,
            },
        )
        .unwrap();
    (s, asset, editor)
}

fn render_of(s: &Setup, network: Network) -> bardo_domain::Render {
    let view = s.app.export_view(s.project.id).unwrap();
    target(&view, network).render.clone().unwrap()
}

#[test]
fn tiktok_ends_on_a_card_and_youtube_carries_the_credits_in_its_text() {
    let (s, asset, _) = credited();
    let review = checked(&s.app, s.project.id);
    let card_of = |network: Network| {
        review
            .targets
            .iter()
            .find(|target| target.network == network)
            .unwrap()
            .card
    };
    let tiktok_card = card_of(Network::TikTok).expect("TikTok always ends on the card");
    assert!(tiktok_card.length >= Duration::from_secs(3));
    assert_eq!(card_of(Network::YouTube), None, "a short block fits");

    render_all(&s.app, s.project.id);
    let youtube = render_of(&s, Network::YouTube);
    let tiktok = render_of(&s, Network::TikTok);
    assert!(youtube.credits.files.contains(&asset.file));
    assert_eq!(youtube.credits.card, None);
    assert_eq!(tiktok.credits.files, youtube.credits.files);
    assert!(tiktok.credits.card.is_some());
    assert_eq!(tiktok.credits.card_length, tiktok_card.length);
    assert_eq!(tiktok.duration, youtube.duration + tiktok_card.length);
    // The card is a black clip after the last one, its pages drawn over it.
    let renders = s.h.media.renders.lock().unwrap();
    let plan = &renders
        .iter()
        .find(|call| call.destination.to_string_lossy().contains("tiktok"))
        .unwrap()
        .plan;
    assert!(matches!(
        plan.video.last().unwrap().source,
        bardo_media::ffmpeg::ClipSource::Black
    ));
    assert!(plan.credits.iter().any(|credit| {
        credit.place == bardo_media::ffmpeg::CreditPlace::Page
            && credit
                .lines
                .iter()
                .any(|line| line.contains("Courtesy of Studio Name"))
    }));
    drop(renders);

    let view = generated(&s);
    let youtube = target(&view, Network::YouTube);
    assert_eq!(youtube.placement(), Placement::Text);
    let text = youtube.post().unwrap().text.unwrap();
    // After the footer, in the video's language (this channel's is
    // Portuguese).
    assert!(
        text.ends_with("Sources in the channel.\n\nCréditos:\n- Courtesy of Studio Name\nNot endorsed by Studio Name."),
        "{text}"
    );
    let tiktok = target(&view, Network::TikTok);
    assert_eq!(tiktok.placement(), Placement::Card);
    let caption = tiktok.post().unwrap().text.unwrap();
    // The pointer comes after the caption; the hashtags follow it.
    assert!(
        caption.contains(&format!("\n\n{}\n\n#space", card_pointer(tiktok.language))),
        "{caption}"
    );
    assert!(view.targets.iter().all(|target| target.block().is_none()));
    let review = checked(&s.app, s.project.id);
    let stale: Vec<_> = review
        .targets
        .iter()
        .filter(|target| !target.file_only && !target.last_current)
        .map(|target| (target.network, target.card))
        .collect();
    assert!(stale.is_empty(), "{stale:?}");

    // The metadata file carries the whole block, and says where it went.
    done(
        &s.app,
        s.app
            .start_export(&view, &[Network::YouTube, Network::TikTok])
            .unwrap(),
    );
    let file = |network: Network| {
        String::from_utf8(
            s.exports
                .read(&view.package, network, METADATA_FILE)
                .unwrap(),
        )
        .unwrap()
    };
    let tiktok_file = file(Network::TikTok);
    assert!(
        tiktok_file.contains("Courtesy of Studio Name"),
        "{tiktok_file}"
    );
    assert!(tiktok_file.contains("credits card"), "{tiktok_file}");
    assert!(file(Network::YouTube).contains("Not endorsed by Studio Name."));
}

#[test]
fn a_text_that_grew_past_the_credits_room_refuses_the_export_until_rendered_again() {
    let (s, _, _) = credited();
    render_all(&s.app, s.project.id);
    generated(&s);
    // Room for the description and the footer, not for the credits too.
    let footer = "Sources in the channel.";
    let long = "a".repeat(5_000 - footer.len() - 2 - 10);
    s.app
        .edit_metadata(
            s.project.id,
            Network::YouTube,
            VideoMetadataDraft {
                title: "The probe nobody found".into(),
                description: long,
                tags: vec!["space".into()],
            },
        )
        .unwrap();
    let view = s.app.export_view(s.project.id).unwrap();
    let youtube = target(&view, Network::YouTube);
    assert!(youtube.problems.is_empty(), "{:?}", youtube.problems);
    assert_eq!(youtube.placement(), Placement::Missing);
    assert_eq!(youtube.block(), Some(ExportBlock::Credits));
    assert!(matches!(
        s.app.start_export(&view, &[Network::YouTube]),
        Err(ExportError::Blocked)
    ));
    // The render now needs a card: it is out of date until rendered again.
    let review = checked(&s.app, s.project.id);
    let target_now = review
        .targets
        .iter()
        .find(|target| target.network == Network::YouTube)
        .unwrap();
    assert!(target_now.card.is_some() && !target_now.last_current);

    render_all(&s.app, s.project.id);
    let view = s.app.export_view(s.project.id).unwrap();
    let youtube = target(&view, Network::YouTube);
    assert_eq!(youtube.placement(), Placement::Card);
    assert_eq!(youtube.block(), None);
    // The pointer line has no room either: the text is left as it is.
    let text = youtube.post().unwrap().text.unwrap();
    assert!(text.ends_with(footer), "{}", &text[text.len() - 40..]);
}

#[test]
fn an_old_render_whose_credit_was_removed_is_not_exported_without_it() {
    let (s, asset, mut editor) = credited();
    render_all(&s.app, s.project.id);
    generated(&s);
    // Taken off the cut and removed: its declaration goes with it, but
    // the rendered files still show it.
    s.app.edit(&mut editor, EditAction::Undo).unwrap();
    s.app
        .remove_declared_import(s.project.id, asset.id)
        .unwrap();
    let view = s.app.export_view(s.project.id).unwrap();
    for network in [Network::YouTube, Network::TikTok] {
        let target = target(&view, network);
        assert!(target.lost_credit, "{network:?}");
        assert_eq!(target.placement(), Placement::Missing);
        assert_eq!(target.block(), Some(ExportBlock::Credits));
    }
    // Rendered again, the files no longer show it.
    render_all(&s.app, s.project.id);
    let view = s.app.export_view(s.project.id).unwrap();
    assert!(view.targets.iter().all(|target| target.block().is_none()));
}

#[test]
fn a_render_with_nothing_to_credit_keeps_no_files() {
    let s = unrendered_in(Harness::new(), &[]);
    render_all(&s.app, s.project.id);
    assert!(render_of(&s, Network::YouTube).credits.files.is_empty());
    let review = checked(&s.app, s.project.id);
    assert!(
        review
            .targets
            .iter()
            .filter(|target| !target.file_only)
            .all(|target| target.last_current)
    );
}

#[test]
fn a_credit_on_screen_is_drawn_while_its_clip_plays_and_outdates_the_render() {
    let (s, asset, _) = credited();
    render_all(&s.app, s.project.id);
    let media = s.app.dossier_media(s.project.id).unwrap();
    assert_eq!(media.credits.len(), 1);
    assert_eq!(media.credits[0].asset.id, asset.id);
    assert!(!media.credits[0].on_screen);
    assert!(media.credits[0].line.contains("Courtesy of Studio Name"));

    s.app
        .set_credit_on_screen(s.project.id, asset.id, true)
        .unwrap();
    assert!(s.app.dossier_media(s.project.id).unwrap().credits[0].on_screen);
    let review = checked(&s.app, s.project.id);
    assert!(
        review
            .targets
            .iter()
            .filter(|target| !target.file_only)
            .all(|target| !target.last_current)
    );
    s.h.media.renders.lock().unwrap().clear();
    render_all(&s.app, s.project.id);
    let renders = s.h.media.renders.lock().unwrap();
    for call in renders.iter() {
        let corner: Vec<_> = call
            .plan
            .credits
            .iter()
            .filter(|credit| credit.place == bardo_media::ffmpeg::CreditPlace::Corner)
            .collect();
        assert_eq!(corner.len(), 1);
        assert_eq!(corner[0].duration, Duration::from_secs(6));
        assert_eq!(corner[0].lines, vec!["Courtesy of Studio Name".to_owned()]);
    }
    drop(renders);

    // Only footage with a credit can show one.
    assert!(
        s.app
            .set_credit_on_screen(s.project.id, MediaAssetId::new(), true)
            .is_err()
    );
}

#[test]
fn the_pages_of_found_media_are_checked_again_for_free() {
    let mut h = Harness::new();
    let bank = Arc::new(FakeBank::new(BankCode::Openverse));
    h.banks = vec![Arc::clone(&bank) as _];
    let (s, _, _) = credited_in(h);
    // No found media on the renders: nothing to check.
    render_all(&s.app, s.project.id);
    assert!(s.app.page_recheck(s.project.id).unwrap().is_none());

    let record =
        |asset: MediaAssetId, id: &str, licence: LicenceCode| bardo_domain::LicenceRecord {
            id: bardo_domain::LicenceRecordId::new(),
            project: s.project.id,
            asset,
            bank: "openverse".into(),
            result_id: id.into(),
            page: format!("https://www.flickr.com/photos/a/{id}"),
            raw_licence: "{}".into(),
            title: format!("Photo {id}"),
            author: "Author".into(),
            author_page: None,
            licence,
            stated: vec![licence],
            mapping: None,
            credit_line: format!("Photo {id}, Author"),
            conditions: licence.conditions(),
            found_at: std::time::SystemTime::now(),
            downloaded_at: std::time::SystemTime::now(),
            size: 10,
            checksum: "c".repeat(64),
        };
    let found = |id: &str| {
        let asset_id = MediaAssetId::new();
        let asset = MediaAsset {
            id: asset_id,
            project: s.project.id,
            owner: s.project.owner,
            kind: bardo_domain::MediaKind::Video,
            source: bardo_domain::AssetSource::Found,
            file: MediaAsset::file_name(asset_id, &format!("{id}.mp4")),
            name: id.into(),
            duration: Duration::from_secs(4),
            picture: Some(bardo_domain::PictureSize::new(1920, 1080)),
            imported_at: std::time::SystemTime::now(),
        };
        s.h.db
            .save_found_asset(&asset, &record(asset_id, id, LicenceCode::Cc0))
            .unwrap();
        asset
    };
    let kept = found("kept");
    let gone = found("gone");
    let changed = found("changed");
    // The renders show the three; the fake bank still has two.
    let mut render = render_of(&s, Network::YouTube);
    render.credits.files = vec![kept.file.clone(), gone.file.clone(), changed.file.clone()];
    RenderRepository::save_render(&*s.h.db, &render).unwrap();
    let result = |id: &str, licence: LicenceCode| BankResult {
        bank: BankCode::Openverse,
        id: id.into(),
        kind: FoundKind::Footage,
        page: format!("https://www.flickr.com/photos/a/{id}"),
        file: String::new(),
        thumbnail: String::new(),
        preview: None,
        title: id.into(),
        author: "Author".into(),
        author_page: None,
        width: None,
        height: None,
        seconds: None,
        stated: vec![LicenceReading::Known(licence)],
        raw_licence: "{}".into(),
        origins: Vec::new(),
        restrictions: Vec::new(),
    };
    bank.results.lock().unwrap().insert(
        "any".into(),
        vec![
            result("kept", LicenceCode::Cc0),
            result("changed", LicenceCode::Pexels),
        ],
    );

    let recheck = s.app.page_recheck(s.project.id).unwrap().unwrap();
    assert_eq!(recheck.len(), 3);
    let checked = recheck.run(&AtomicBool::new(false));
    let check_of = |title: &str| {
        checked
            .iter()
            .find(|item| item.title == format!("Photo {title}"))
            .unwrap()
            .check
            .clone()
    };
    assert_eq!(check_of("kept"), PageCheck::Same);
    assert_eq!(check_of("gone"), PageCheck::Changed(PageChange::Gone));
    assert!(matches!(
        check_of("changed"),
        PageCheck::Changed(PageChange::Relicensed { .. })
    ));
    assert_eq!(
        bank.looked_up.lock().unwrap().as_slice(),
        ["kept", "gone", "changed"]
    );

    // A bank that cannot be reached is asked once, and nothing is known.
    bank.looked_up.lock().unwrap().clear();
    *bank.failing.lock().unwrap() = Some(bardo_domain::BankError::Unreachable("offline".into()));
    let checked = recheck.run(&AtomicBool::new(false));
    assert!(
        checked
            .iter()
            .all(|item| item.check == PageCheck::NotChecked)
    );
    assert_eq!(bank.looked_up.lock().unwrap().len(), 1);
}

#[test]
fn a_custom_banks_reading_of_a_licence_is_shown_before_publishing() {
    let (s, _, _) = credited();
    render_all(&s.app, s.project.id);
    let asset_id = MediaAssetId::new();
    let asset = MediaAsset {
        id: asset_id,
        project: s.project.id,
        owner: s.project.owner,
        kind: bardo_domain::MediaKind::Video,
        source: bardo_domain::AssetSource::Found,
        file: MediaAsset::file_name(asset_id, "moon.mp4"),
        name: "moon".into(),
        duration: Duration::from_secs(4),
        picture: Some(bardo_domain::PictureSize::new(1920, 1080)),
        imported_at: std::time::SystemTime::now(),
    };
    let licence = LicenceCode::CcBy(bardo_domain::CcVersion::V4_0);
    let record = bardo_domain::LicenceRecord {
        id: bardo_domain::LicenceRecordId::new(),
        project: s.project.id,
        asset: asset_id,
        bank: "Example Archive".into(),
        result_id: "1".into(),
        page: "https://archive.example.org/item/1".into(),
        raw_licence: "{}".into(),
        title: "Moon".into(),
        author: "Author".into(),
        author_page: None,
        licence,
        stated: vec![licence],
        mapping: Some(bardo_domain::LicenceMapping {
            description: "Example Archive".into(),
            version: "3".into(),
            raw_value: "CC BY 4.0".into(),
        }),
        credit_line: "Moon, Author".into(),
        conditions: licence.conditions(),
        found_at: std::time::SystemTime::now(),
        downloaded_at: std::time::SystemTime::now(),
        size: 10,
        checksum: "c".repeat(64),
    };
    s.h.db.save_found_asset(&asset, &record).unwrap();
    let mut render = render_of(&s, Network::YouTube);
    render.credits.files.push(asset.file.clone());
    RenderRepository::save_render(&*s.h.db, &render).unwrap();

    let view = s.app.export_view(s.project.id).unwrap();
    let youtube = target(&view, Network::YouTube);
    assert_eq!(youtube.claims.len(), 1);
    assert_eq!(
        s.app.licence_claim(&youtube.claims[0]),
        "“Moon”: Example Archive (version 3) read “CC BY 4.0” as CC BY 4.0."
    );
    // A built-in bank's licence was read by Bardo itself: no claim.
    assert!(target(&view, Network::TikTok).claims.is_empty());
}
