use std::time::{Duration, SystemTime};

use super::*;
use crate::{
    Basis, CcVersion, Declaration, DerivedLink, FoundKind, MediaKind, PictureSize, ProfileId,
    VideoProjectId,
};

fn asset(project: VideoProjectId, source: AssetSource, name: &str) -> MediaAsset {
    let id = MediaAssetId::new();
    MediaAsset {
        id,
        project,
        owner: ProfileId::new(),
        kind: MediaKind::Video,
        source,
        file: MediaAsset::file_name(id, name),
        name: name.into(),
        duration: Duration::from_secs(4),
        picture: Some(PictureSize::new(1920, 1080)),
        imported_at: SystemTime::UNIX_EPOCH,
    }
}

fn record(asset: &MediaAsset, licence: LicenceCode, title: &str, author: &str) -> LicenceRecord {
    LicenceRecord {
        id: LicenceRecordId::new(),
        project: asset.project,
        asset: asset.id,
        bank: "wikimedia-commons".into(),
        result_id: "M1".into(),
        page: "https://commons.wikimedia.org/wiki/File:Saturn.webm#Summary".into(),
        raw_licence: "{}".into(),
        title: title.into(),
        author: author.into(),
        author_page: None,
        licence,
        stated: vec![licence],
        mapping: None,
        credit_line: String::new(),
        conditions: licence.conditions(),
        found_at: SystemTime::UNIX_EPOCH,
        downloaded_at: SystemTime::UNIX_EPOCH,
        size: 1,
        checksum: "a".repeat(64),
    }
}

fn declared(asset: &MediaAsset, basis: Basis, credit: &str, notice: &str) -> Declaration {
    Declaration {
        asset: asset.id,
        project: asset.project,
        basis,
        credit_line: credit.into(),
        notice: notice.into(),
        declared_at: SystemTime::UNIX_EPOCH,
    }
}

struct Project {
    assets: Vec<MediaAsset>,
    rights: MediaRights,
}

/// A found CC BY clip, a NASA clip, a declared trailer, the user's own
/// footage and a bridge made from the CC BY clip.
fn project() -> Project {
    let id = VideoProjectId::new();
    let by = asset(id, AssetSource::Found, "saturn.webm");
    let nasa = asset(id, AssetSource::Found, "launch.mp4");
    let trailer = asset(id, AssetSource::Imported, "trailer.mp4");
    let own = asset(id, AssetSource::Imported, "mine.mp4");
    let by_record = record(
        &by,
        LicenceCode::CcBy(CcVersion::V4_0),
        "Saturn <b>rising</b>",
        "@jane #space",
    );
    let nasa_record = LicenceRecord {
        bank: "nasa".into(),
        page: "https://images.nasa.gov/details/as11-launch".into(),
        ..record(&nasa, LicenceCode::UsGov, "Apollo 11 launch", "")
    };
    let rights = MediaRights {
        derived: vec![DerivedLink {
            project: id,
            file: "bridge-1.mp4".into(),
            record: by_record.id,
        }],
        licences: vec![by_record, nasa_record],
        declarations: vec![
            declared(
                &trailer,
                Basis::PressKit {
                    address: "https://press.example.com".into(),
                },
                "Trailer courtesy of Example Games",
                "Not endorsed by #Example Games",
            ),
            declared(&own, Basis::MyOwn, "", ""),
        ],
        ..MediaRights::default()
    };
    Project {
        assets: vec![by, nasa, trailer, own],
        rights,
    }
}

fn files(p: &Project, order: &[usize]) -> Vec<String> {
    order.iter().map(|&i| p.assets[i].file.clone()).collect()
}

#[test]
fn credits_follow_the_order_things_first_appear_and_leave_the_users_own_out() {
    let p = project();
    let shown =
        first_appearances(["nasa", "by", "nasa", "own", "trailer"].iter().map(
            |name| match *name {
                "nasa" => p.assets[1].file.as_str(),
                "by" => p.assets[0].file.as_str(),
                "own" => p.assets[3].file.as_str(),
                _ => p.assets[2].file.as_str(),
            },
        ));
    assert_eq!(shown.len(), 4, "each file once");
    let attribution = RenderAttribution::of(&shown, &p.assets, &p.rights, false);
    assert_eq!(attribution.credits.len(), 3);
    assert!(matches!(&attribution.credits[0], Credit::Found(r) if r.licence == LicenceCode::UsGov));
    assert!(matches!(&attribution.credits[1], Credit::Found(r) if r.title.starts_with("Saturn")));
    assert!(matches!(&attribution.credits[2], Credit::Declared { .. }));
    // NASA's condition speaks to the viewer; the declared notice follows.
    assert_eq!(
        attribution.notices,
        vec![
            Notice::NoEndorsement,
            Notice::Declared("Not endorsed by Example Games".into())
        ]
    );
}

#[test]
fn a_derived_clip_credits_what_it_was_adapted_from() {
    let p = project();
    let attribution =
        RenderAttribution::of(&["bridge-1.mp4".to_owned()], &p.assets, &p.rights, false);
    assert!(
        matches!(&attribution.credits[..], [Credit::Adapted(r)] if r.licence == LicenceCode::CcBy(CcVersion::V4_0))
    );
    let block = attribution.block(ContentLanguage::English);
    assert!(block.contains("- Adapted from \u{201c}Saturn rising\u{201d} by jane space"));
    // The clip itself and its source credited once each.
    let both = RenderAttribution::of(
        &[p.assets[0].file.clone(), "bridge-1.mp4".to_owned()],
        &p.assets,
        &p.rights,
        false,
    );
    assert_eq!(both.credits.len(), 2);
}

#[test]
fn the_block_names_licence_address_changed_and_page_cleaned_for_posts() {
    let p = project();
    let attribution = RenderAttribution::of(&files(&p, &[0]), &p.assets, &p.rights, false);
    let block = attribution.block(ContentLanguage::English);
    assert_eq!(
        block,
        "Credits:\n- \u{201c}Saturn rising\u{201d} by jane space \u{b7} CC BY 4.0 \u{b7} \
         https://creativecommons.org/licenses/by/4.0/ \u{b7} changed \u{b7} \
         https://commons.wikimedia.org/wiki/File:Saturn.webm"
    );
    for c in ['<', '>', '@', '#'] {
        assert!(!block.contains(c), "{c} in {block}");
    }
}

#[test]
fn lookalike_signs_bidi_marks_and_placeholders_never_reach_a_post() {
    let mut p = project();
    // A title that holds the line's own placeholder, full-width and small
    // signs a network may still read as a mention or a tag, and marks
    // that turn text around.
    p.rights.licences[0].title = "{author} \u{ff20}rising \u{202e}tes\u{202c}".into();
    p.rights.licences[0].author = "\u{ff03}jane \u{fe6b}space\u{200b}".into();
    let attribution = RenderAttribution::of(&files(&p, &[0]), &p.assets, &p.rights, false);
    let block = attribution.block(ContentLanguage::English);
    assert!(
        block.contains("\u{201c}{author} rising tes\u{201d} by jane space"),
        "{block}"
    );
    for c in [
        '\u{ff20}', '\u{ff03}', '\u{fe6b}', '\u{202e}', '\u{202c}', '\u{200b}',
    ] {
        assert!(!block.contains(c), "{c:?} in {block}");
    }
    assert_eq!(clean_post_text("a\u{fe5f}b \u{ff1c}i\u{ff1e}"), "ab i");
}

#[test]
fn the_block_is_in_the_videos_language() {
    let p = project();
    let attribution = RenderAttribution::of(&files(&p, &[1, 2]), &p.assets, &p.rights, true);
    let pt = attribution.block(ContentLanguage::Portuguese);
    assert!(pt.starts_with("Créditos:\n"));
    assert!(
        pt.contains("\u{201c}Apollo 11 launch\u{201d}, de NASA"),
        "{pt}"
    );
    assert!(pt.contains("https://images.nasa.gov/details/as11-launch"));
    assert!(pt.contains("Domínio público (obra do governo dos EUA)"));
    assert!(pt.contains("com alterações"));
    assert!(pt.contains("Trailer courtesy of Example Games"));
    assert!(pt.ends_with("Este vídeo é dramatizado: mistura fatos reais com ficção."));
    for language in ContentLanguage::ALL {
        let block = attribution.block(language);
        assert!(!block.is_empty());
        assert!(!card_pointer(language).is_empty());
    }
    // With no author, the bank is named.
    assert!(
        attribution
            .block(ContentLanguage::English)
            .contains("\u{201c}Apollo 11 launch\u{201d} by NASA Image and Video Library")
            || attribution
                .block(ContentLanguage::English)
                .contains("by NASA")
    );
}

#[test]
fn a_dramatized_video_with_no_found_media_still_has_a_block() {
    let p = project();
    let none = RenderAttribution::of(&files(&p, &[3]), &p.assets, &p.rights, false);
    assert!(none.is_empty());
    assert_eq!(none.block(ContentLanguage::English), "");
    assert!(none.card_lines(ContentLanguage::English).is_empty());
    let dramatized = RenderAttribution::of(&files(&p, &[3]), &p.assets, &p.rights, true);
    assert_eq!(
        dramatized.block(ContentLanguage::English),
        "This video is dramatized: it tells real facts together with fiction."
    );
}

#[test]
fn sharealike_adds_its_note_once() {
    let p = project();
    let mut rights = p.rights.clone();
    for record in &mut rights.licences {
        record.licence = LicenceCode::CcBySa(CcVersion::V3_0);
        record.conditions = record.licence.conditions();
    }
    let attribution = RenderAttribution::of(&files(&p, &[0, 1]), &p.assets, &rights, false);
    assert_eq!(attribution.notices, vec![Notice::ShareAlike]);
    let card = attribution.card_lines(ContentLanguage::English);
    assert_eq!(card[0], "Credits");
    assert!(
        card[1]
            .contains("CC BY-SA 3.0 \u{b7} creativecommons.org/licenses/by-sa/3.0 \u{b7} changed")
    );
    assert!(!card[1].contains("https://"), "the card has no pages");
    assert!(card.last().unwrap().contains("ShareAlike"));
}

#[test]
fn kick_and_tiktok_always_get_the_card_the_others_when_it_does_not_fit() {
    let draft = VideoMetadataDraft {
        title: "A title".into(),
        description: "A short description.".into(),
        tags: vec!["space".into()],
    };
    let block = &PostCredits::all_required("Credits:\n- a credit line \u{b7} CC BY 4.0".into());
    for network in Network::ALL {
        let card = needs_card(network, Some(&draft), "", block);
        assert_eq!(
            card,
            matches!(network, Network::Kick | Network::TikTok),
            "{network:?}"
        );
        assert!(
            !needs_card(network, Some(&draft), "", &PostCredits::default()),
            "nothing to credit"
        );
    }
    // X's 280 characters cannot spare half for a long block.
    let long = PostCredits::all_required(format!("Credits:\n- {}", "word ".repeat(40)));
    assert!(needs_card(Network::X, None, "", &long));
    assert!(!needs_card(Network::YouTube, None, "", &long));
    // A post already near its limit sends the block to the card.
    let full = VideoMetadataDraft {
        description: "x".repeat(4_990),
        ..draft.clone()
    };
    assert!(needs_card(Network::YouTube, Some(&full), "", block));
}

#[test]
fn placement_prefers_the_card_that_shows_this_block_then_the_text() {
    let draft = VideoMetadataDraft {
        title: "T".into(),
        description: "D".into(),
        tags: Vec::new(),
    };
    let block = &PostCredits::all_required("Credits:\n- a line".into());
    let card = block_fingerprint(&block.card);
    assert_eq!(
        placement(Network::Kick, None, "", &PostCredits::default(), None),
        Placement::None
    );
    assert_eq!(
        placement(Network::Kick, Some(&draft), "", block, Some(&card)),
        Placement::Card
    );
    assert_eq!(
        placement(Network::Kick, Some(&draft), "", block, None),
        Placement::Missing
    );
    assert_eq!(
        placement(Network::TikTok, Some(&draft), "", block, Some("other")),
        Placement::Missing,
        "a card that shows another block does not count"
    );
    assert_eq!(
        placement(Network::YouTube, Some(&draft), "", block, None),
        Placement::Text
    );
    let footer = footer_for(
        Network::YouTube,
        &draft,
        "Follow us",
        block,
        &Placement::Text,
        ContentLanguage::English,
    );
    assert_eq!(footer, "Follow us\n\nCredits:\n- a line");
    let pointer = footer_for(
        Network::TikTok,
        &draft,
        "",
        block,
        &Placement::Card,
        ContentLanguage::Spanish,
    );
    assert_eq!(pointer, "Créditos al final del video.");
    assert_eq!(
        footer_for(
            Network::Kick,
            &draft,
            "",
            block,
            &Placement::Card,
            ContentLanguage::English
        ),
        "",
        "Kick has no text to point from"
    );
}

#[test]
fn the_card_pages_whole_lines_at_a_readable_pace() {
    let lines: Vec<String> = (0..40)
        .map(|n| format!("\u{201c}Clip {n}\u{201d} by Someone \u{b7} CC BY 4.0 \u{b7} creativecommons.org/licenses/by/4.0 \u{b7} changed"))
        .collect();
    for aspect in [AspectRatio::Vertical, AspectRatio::Landscape] {
        let pages = card_pages(&lines, aspect);
        assert!(pages.len() > 1, "{aspect:?}");
        let kept: Vec<String> = pages.iter().flat_map(|p| p.lines.clone()).collect();
        let letters = |text: &[String]| {
            text.concat()
                .chars()
                .filter(|c| !c.is_whitespace())
                .collect::<String>()
        };
        assert_eq!(
            letters(&kept),
            letters(&lines),
            "every letter once, in order"
        );
        // The licence's address breaks after a slash, not inside a word.
        assert!(
            kept.iter()
                .all(|row| !row.starts_with("enses") && !row.starts_with("ommons"))
        );
        let (across, down) = card_room(aspect);
        for page in &pages {
            assert!(page.lines.len() <= down, "{aspect:?}");
            assert!(
                page.lines
                    .iter()
                    .all(|row| row.chars().map(advance).sum::<usize>() <= across)
            );
            assert!(page.length >= CARD_PAGE_LEAST);
            assert!(page.length >= Duration::from_secs(page.lines.len().div_ceil(2) as u64));
        }
        assert_eq!(
            card_length(&pages),
            pages.iter().map(|p| p.length).sum::<Duration>()
        );
    }
    let one = card_pages(
        &["Credits".to_owned(), "a".to_owned()],
        AspectRatio::Vertical,
    );
    assert_eq!(one.len(), 1);
    assert_eq!(one[0].length, CARD_PAGE_LEAST);
    assert!(card_pages(&[], AspectRatio::Vertical).is_empty());
}

#[test]
fn a_word_too_long_for_a_row_or_wide_letters_never_run_past_the_frame() {
    let (across, down) = card_room(AspectRatio::Vertical);
    let long = "A_".repeat(across * 2);
    let broken = rows(&long, across);
    assert_eq!(broken.concat(), long);
    assert!(broken.iter().all(|row| row.chars().count() <= across));
    let wide = "\u{6708}".repeat(across);
    let wide_rows = rows(&wide, across);
    assert!(wide_rows.len() >= 2, "a wide letter takes two advances");
    assert!(
        wide_rows
            .iter()
            .all(|row| row.chars().map(advance).sum::<usize>() <= across)
    );
    // A line taller than a page goes on across pages.
    let tall = "word ".repeat(across * down);
    let pages = card_pages(&[tall], AspectRatio::Vertical);
    assert!(pages.len() > 1);
    assert!(pages.iter().all(|page| page.lines.len() <= down));
}

#[test]
fn a_page_found_gone_or_relicensed_is_told() {
    let p = project();
    let record = p.rights.licences[0].clone();
    let result = |stated: Vec<LicenceReading>| BankResult {
        bank: BankCode::Commons,
        id: "M1".into(),
        kind: FoundKind::Footage,
        page: record.page.clone(),
        file: "https://upload.wikimedia.org/a.webm".into(),
        thumbnail: "https://upload.wikimedia.org/a.jpg".into(),
        preview: None,
        title: "Saturn".into(),
        author: "Jane".into(),
        author_page: None,
        width: None,
        height: None,
        seconds: None,
        stated,
        raw_licence: "{}".into(),
        origins: Vec::new(),
        restrictions: Vec::new(),
    };
    assert_eq!(page_change(&record, None), Some(PageChange::Gone));
    let same = result(vec![
        LicenceReading::Known(LicenceCode::CcBySa(CcVersion::V4_0)),
        LicenceReading::Known(record.licence),
    ]);
    assert_eq!(page_change(&record, Some(&same)), None);
    let changed = result(vec![LicenceReading::Refused(crate::Refusal::NonCommercial)]);
    assert_eq!(
        page_change(&record, Some(&changed)),
        Some(PageChange::Relicensed {
            now: vec![LicenceReading::Refused(crate::Refusal::NonCommercial)]
        })
    );
}

#[test]
fn addresses_shorten_for_the_card() {
    assert_eq!(
        short_address("https://creativecommons.org/licenses/by/4.0/"),
        "creativecommons.org/licenses/by/4.0"
    );
    assert_eq!(
        short_address("https://www.pexels.com/license/"),
        "pexels.com/license"
    );
    assert_eq!(clean_post_text(" a\n<b>@c #d "), "a bc d");
}

fn source() -> VideoCredit {
    VideoCredit {
        author: "@anareis".into(),
        title: "Two hours on sleep".into(),
        address: "https://www.tiktok.com/@anareis/video/7".into(),
    }
}

#[test]
fn a_highlights_source_is_credited_with_what_is_known_of_it() {
    let line = |credit: &VideoCredit, language| {
        let block = RenderAttribution::default()
            .with_source(credit)
            .block(language);
        block.lines().nth(1).unwrap_or_default().to_owned()
    };
    use ContentLanguage::{English, Portuguese};
    assert_eq!(
        line(&source(), English),
        "- \u{201c}Two hours on sleep\u{201d} by anareis \u{b7} \
         https://www.tiktok.com/@anareis/video/7"
    );
    let author = VideoCredit {
        author: "Ana Reis".into(),
        ..VideoCredit::default()
    };
    assert_eq!(line(&author, Portuguese), "- Ana Reis");
    let title = VideoCredit {
        title: "Two <b>hours</b> #sleep".into(),
        ..VideoCredit::default()
    };
    assert_eq!(line(&title, English), "- Two bhours/b sleep");
    // An address that is no web page, or could mention somebody, stays out.
    for address in ["file:///c/user/a.mp4", "https://a.b/x @me", "javascript:1"] {
        let credit = VideoCredit {
            address: address.into(),
            ..author.clone()
        };
        assert_eq!(line(&credit, English), "- Ana Reis", "{address}");
    }
    assert!(
        RenderAttribution::default()
            .with_source(&VideoCredit::default())
            .is_empty()
    );
}

#[test]
fn a_highlight_shows_its_author_over_the_picture_or_what_stands_for_one() {
    use ContentLanguage::{English, Portuguese};
    let shown = |credit: &VideoCredit, language| source_on_screen(credit, language);
    assert_eq!(shown(&source(), English).unwrap(), "Video: @anareis");
    assert_eq!(shown(&source(), Portuguese).unwrap(), "Vídeo: @anareis");
    let mut credit = source();
    credit.author.clear();
    assert_eq!(
        shown(&credit, English).unwrap(),
        "Video: Two hours on sleep"
    );
    credit.title.clear();
    assert_eq!(
        shown(&credit, English).unwrap(),
        "Video: tiktok.com/@anareis/video/7"
    );
    assert_eq!(shown(&VideoCredit::default(), English), None);
}

/// Where `credits` go in a post for `network` whose text is short, and one
/// whose text is full, with the card the render was given.
fn both(network: Network, credits: &PostCredits) -> [Placement; 2] {
    let limit = network.metadata_rules().text.unwrap_or(10);
    [10, limit - 5].map(|length| {
        let draft = VideoMetadataDraft {
            title: "T".into(),
            description: "x".repeat(length),
            tags: Vec::new(),
        };
        let card = needs_card(network, Some(&draft), "", credits)
            .then(|| block_fingerprint(&credits.card));
        placement(network, Some(&draft), "", credits, card.as_deref())
    })
}

#[test]
fn a_source_credited_on_screen_needs_no_card_and_is_refused_nowhere() {
    let block = "Credits:\n- Ana Reis".to_owned();
    let credits = PostCredits {
        text: block.clone(),
        on_screen: Some("Video: Ana".into()),
        ..PostCredits::default()
    };
    for network in Network::ALL {
        let text = match network {
            Network::Kick | Network::TikTok => Placement::OnScreen,
            _ => Placement::Text,
        };
        assert_eq!(
            both(network, &credits),
            [text, Placement::OnScreen],
            "{network:?}"
        );
    }
    // Off the picture, #442's rules hold: a card where the text is no
    // place for it, and a refusal without one.
    let required = PostCredits::all_required(block.clone());
    for network in Network::ALL {
        let text = match network {
            Network::Kick | Network::TikTok => Placement::Card,
            _ => Placement::Text,
        };
        assert_eq!(
            both(network, &required),
            [text, Placement::Card],
            "{network:?}"
        );
    }
    // The card asked for is on every network, and the text keeps its own.
    let asked = PostCredits {
        card: block,
        card_asked: true,
        ..credits
    };
    let draft = VideoMetadataDraft {
        title: "T".into(),
        description: "D".into(),
        tags: Vec::new(),
    };
    for network in Network::ALL {
        assert_eq!(both(network, &asked), [Placement::Card, Placement::Card]);
    }
    let footer = |credits: &PostCredits| {
        footer_for(
            Network::YouTube,
            &draft,
            "",
            credits,
            &Placement::Card,
            ContentLanguage::English,
        )
    };
    assert_eq!(footer(&asked), "Credits:\n- Ana Reis");
    // With the text switched off, it says nothing of the card either.
    let card_alone = PostCredits {
        text: String::new(),
        ..asked
    };
    assert_eq!(footer(&card_alone), "");
    // Every place off: nothing to say, and nothing refused.
    for network in Network::ALL {
        assert_eq!(
            both(network, &PostCredits::default()),
            [Placement::None, Placement::None]
        );
    }
}

#[test]
fn found_media_in_a_highlight_keep_their_card_beside_a_source_on_screen() {
    let credits = PostCredits {
        required: "Credits:\n- A photo".into(),
        text: "Credits:\n- Ana Reis\n- A photo".into(),
        card: "Credits:\n- A photo".into(),
        card_asked: false,
        on_screen: Some("Video: Ana".into()),
        source_alone: false,
    };
    let tiktok = both(Network::TikTok, &credits);
    assert_eq!(tiktok, [Placement::Card, Placement::Card]);
    // X has room for the photo and not for both: the photo's stands.
    let draft = VideoMetadataDraft {
        title: String::new(),
        description: "x".repeat(280 - 25),
        tags: Vec::new(),
    };
    let footer = footer_for(
        Network::X,
        &draft,
        "",
        &credits,
        &Placement::Text,
        ContentLanguage::English,
    );
    assert_eq!(footer, "Credits:\n- A photo");
}

#[test]
fn the_end_card_says_where_the_whole_video_is_by_what_is_known() {
    let said = |credit: &VideoCredit, language| source_on_end_card(credit, language);
    let whole = said(&source(), ContentLanguage::English);
    assert_eq!(whole.len(), 3, "{whole:?}");
    assert_eq!(whole[1], source().title);
    assert!(!whole[2].contains("://"), "{whole:?}");
    // The author where there is no title, and no address where none is known.
    let author = VideoCredit {
        author: "Ana Reis".into(),
        ..VideoCredit::default()
    };
    let named = said(&author, ContentLanguage::Portuguese);
    assert_eq!(named[1..], ["Ana Reis".to_owned()]);
    assert_ne!(named[0], whole[0], "in the video's language");
    assert!(said(&VideoCredit::default(), ContentLanguage::English).is_empty());
}
