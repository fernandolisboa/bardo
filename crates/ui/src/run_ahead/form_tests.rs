//! The form of a run ahead while it is open: it sends the user to switch a
//! bank on or save a key, and knows it when they are back.

use bardo_app::bardo_domain::{BankCode, Network, NetworkAccountId, Provider, Visibility};
use bardo_app::{ExtraLack, RunExtra, RunPostRow, Stage};
use gpui_kit::{AppContext as _, TestAppContext};

use super::{Dialog, OpenForm, RunAheadPanel, same_posts};

fn form(panel: &RunAheadPanel) -> &OpenForm {
    match &panel.dialog {
        Some(Dialog::Form(open)) => open,
        _ => panic!("the form is open"),
    }
}

fn lacks(extra: Option<RunExtra>) -> Option<ExtraLack> {
    extra.expect("a video with no music").lacks
}

#[gpui_kit::test]
fn the_open_form_knows_the_bank_and_the_keys_that_came(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = crate::headless::showcase(folder.path());
    cx.update(gpui_kit::init);
    for bank in [BankCode::Commons, BankCode::Openverse, BankCode::Nasa] {
        bardo.set_media_bank_on(bank, false).unwrap();
    }
    let video = (bardo.channels().unwrap().into_iter())
        .flat_map(|channel| bardo.video_projects(channel.id).unwrap())
        .map(|video| video.id)
        .find(|video| {
            bardo.run_ahead_form(*video).is_ok_and(|form| {
                form.refusal.is_none() && form.before_script && form.music.is_some()
            })
        })
        .expect("a video that can run from before its script");
    let bardo = cx.new(|_| bardo);
    let cx = cx.add_empty_window();
    let panel = cx.update(|window, cx| cx.new(|cx| RunAheadPanel::new(bardo.clone(), window, cx)));
    panel.update_in(cx, |panel, window, cx| {
        panel.show(Some(video), cx);
        panel.open_form(window, cx);
        panel.choose(|choices| choices.research = true, cx);
        let Some(Dialog::Form(open)) = panel.dialog.as_mut() else {
            panic!("the form is open");
        };
        open.accepted = true;
        assert!(!open.form.banks_on);
        assert!(matches!(lacks(open.form.music), Some(ExtraLack::Key(_))));
        assert!(!open.choices.music);

        // A bank comes on: nothing chosen changes, and the tick stays.
        let bardo = panel.bardo.read(cx);
        bardo.set_media_bank_on(BankCode::Nasa, true).unwrap();
        panel.show(Some(video), cx);
        let open = form(panel);
        assert!(open.form.banks_on && open.choices.research && open.accepted);
        assert!(!open.choices.found_media);

        // The keys come: the music starts as in a form just opened, and the
        // statement, which now has a line for it, is accepted again.
        for (provider, key) in [
            (Provider::Claude, "sk-ant-api03-run-ahead-0001"),
            (Provider::ElevenLabs, "sk_run_ahead_0123456789abcdef"),
        ] {
            panel.bardo.update(cx, |bardo, _| {
                bardo.save_provider_key(provider, key).unwrap();
            });
        }
        panel.show(Some(video), cx);
        let open = form(panel);
        assert_eq!(lacks(open.form.music), None);
        assert!(open.choices.music && open.choices.research && !open.accepted);

        // What the user turns off stays off.
        panel.choose(|choices| choices.music = false, cx);
        panel.show(Some(video), cx);
        assert!(!form(panel).choices.music);

        // The stage chosen was done meanwhile: the next one is accepted anew.
        let Some(Dialog::Form(open)) = panel.dialog.as_mut() else {
            panic!("the form is open");
        };
        assert!(!open.form.last_stages.contains(&Stage::Dossier));
        open.choices.last = Stage::Dossier;
        open.accepted = true;
        let bardo = panel.bardo.read(cx);
        bardo.set_media_bank_on(BankCode::Nasa, false).unwrap();
        panel.show(Some(video), cx);
        let open = form(panel);
        assert!(open.form.last_stages.contains(&open.choices.last));
        assert!(!open.accepted);
    });
}

#[test]
fn a_post_to_another_channel_or_seen_by_others_is_accepted_again() {
    let row = |network| RunPostRow {
        network,
        account: NetworkAccountId::new(),
        handle: "@spacearchives".to_owned(),
        channel: Some("Space Archives".to_owned()),
        block: None,
        visibility: Visibility::Private,
    };
    let before = [row(Network::YouTube), row(Network::TikTok)];
    let public = RunPostRow {
        visibility: Visibility::Public,
        ..before[0].clone()
    };
    let other = RunPostRow {
        channel: Some("Other".to_owned()),
        ..before[0].clone()
    };
    let ticked = [Network::YouTube];
    assert!(same_posts(&ticked, &before, &before));
    for now in [public, other] {
        let now = [now, before[1].clone()];
        assert!(!same_posts(&ticked, &before, &now));
        assert!(same_posts(&[Network::TikTok], &before, &now));
    }
    assert!(!same_posts(&ticked, &before, &before[1..]));
}
