//! The networks' adapters of a QA build answering from the repository's
//! cassettes (`e2e/qa/cassettes`), and never from the network. The adapters
//! are made as Bardo makes them, with `new()`.

use std::time::{Duration, SystemTime};

use bardo_domain::{
    AppCredentials, BrowserSignIn, Network, NetworkSignIn, OwnerAnalytics, ReportPeriod,
    ScheduleChange, SecretText, UploadError, UploadOutcome, UploadRun, VideoState, VideoUpload,
    VideoUploader, Visibility,
};
use bardo_publish::{
    InstagramUploader, TikTokUploader, XUploader, YouTubeAnalytics, YouTubeSignIn, YouTubeUploader,
};
use bardo_replay::Report;
use bardo_replay::testing::replayed;

struct Run {
    session: Option<String>,
}

impl UploadRun for Run {
    fn access_token(&mut self) -> Result<SecretText, UploadError> {
        Ok(token())
    }
    fn account(&self) -> &str {
        "17841400008460056"
    }
    fn size(&self) -> u64 {
        1_000
    }
    fn read(&mut self, _offset: u64, len: usize) -> Result<Vec<u8>, UploadError> {
        Ok(vec![7; len])
    }
    fn session(&self) -> Option<String> {
        self.session.clone()
    }
    fn session_started(&mut self, session: &str) -> Result<(), UploadError> {
        self.session = Some(session.to_owned());
        Ok(())
    }
    fn confirmed(&mut self, _bytes: u64) -> Result<(), UploadError> {
        Ok(())
    }
    fn should_stop(&self) -> bool {
        false
    }
}

fn token() -> SecretText {
    SecretText::new("fixture-access-token-0001")
}

fn video() -> VideoUpload {
    VideoUpload {
        title: "Why the Voyager probes are still talking".into(),
        description: "Fifty years out.".into(),
        tags: Vec::new(),
        visibility: Visibility::Private,
        made_for_kids: false,
        synthetic: true,
        publish_at: None,
        share_to_feed: true,
        cover: Duration::ZERO,
        paid_partnership: false,
        sponsors: Vec::new(),
    }
}

/// Sends the video and gives its id.
fn sent(uploader: &dyn VideoUploader) -> String {
    match uploader.upload(&video(), &mut Run { session: None }) {
        Ok(UploadOutcome::Uploaded(video)) => video.id,
        other => panic!("{other:?}"),
    }
}

/// Every cassette named was played to its end, and nothing else was asked.
fn whole(report: &Report) {
    assert!(report.unmatched.is_empty(), "{:?}", report.unmatched);
    assert!(report.unfinished.is_empty(), "{:?}", report.unfinished);
    assert!(report.never_played.is_empty(), "{:?}", report.never_played);
}

/// The upload's last answer does not go on answering what comes after it.
#[test]
fn a_youtube_video_is_sent_scheduled_and_measured() {
    let ids = [
        "youtube-connect",
        "youtube-upload",
        "youtube-schedule",
        "youtube-video-numbers",
    ];
    let test = "a_youtube_video_is_sent_scheduled_and_measured";
    let Some(report) = replayed(test, &ids, || {
        let sign_in = YouTubeSignIn::new();
        let id = concat!("1234567890-abc123def456", ".apps.googleusercontent.com");
        let secret = concat!("GOCSPX", "-fixture-client-secret");
        let app = AppCredentials::parse(Network::YouTube, id, secret).unwrap();
        let code = SecretText::new("4/0AeaY-fixture-code");
        let verifier = SecretText::new("verifier-0001-abcdefghijklmnopqrstuvwxyz0123456789");
        let grant = sign_in
            .exchange(&app, &code, &verifier, "http://127.0.0.1:53682")
            .unwrap();
        sign_in.identity(grant.access_token.expose()).unwrap();

        let uploader = YouTubeUploader::new();
        let id = sent(&uploader);
        assert_eq!(uploader.state(&token(), &id), Ok(VideoState::Processing));
        let ready = uploader.state(&token(), &id).unwrap();
        assert!(matches!(ready, VideoState::Ready { .. }), "{ready:?}");
        let at = SystemTime::now() + Duration::from_secs(86_400);
        uploader
            .reschedule(
                &token(),
                &id,
                &ScheduleChange {
                    publish_at: Some(at),
                    made_for_kids: false,
                    synthetic: true,
                },
            )
            .unwrap();
        let day = |n: u64| SystemTime::UNIX_EPOCH + Duration::from_secs(n * 86_400);
        let period = ReportPeriod::for_post(day(20_727), day(20_729));
        YouTubeAnalytics::new()
            .video_report(&token(), &id, &period, false)
            .unwrap()
            .unwrap();
    }) else {
        return;
    };
    whole(&report);
}

#[test]
fn a_reel_is_sent_published_and_linked() {
    let test = "a_reel_is_sent_published_and_linked";
    let Some(report) = replayed(test, &["instagram-upload"], || {
        let uploader = InstagramUploader::new();
        let account = "17841400008460056";
        let room = uploader.publishing_limit(&token(), account).unwrap();
        assert!(room.unwrap().has_room());
        let id = sent(&uploader);
        assert_eq!(uploader.state(&token(), &id), Ok(VideoState::Processing));
        assert_eq!(uploader.state(&token(), &id), Ok(VideoState::Processed));
        let post = uploader.publish(&token(), account, &id, &video()).unwrap();
        assert!(post.link.is_some());
    }) else {
        return;
    };
    whole(&report);
}

#[test]
fn a_tiktok_draft_reaches_the_inbox() {
    let test = "a_tiktok_draft_reaches_the_inbox";
    let Some(report) = replayed(test, &["tiktok-upload"], || {
        let uploader = TikTokUploader::new();
        let id = sent(&uploader);
        assert_eq!(uploader.state(&token(), &id), Ok(VideoState::Processing));
        for _ in 0..2 {
            assert_ne!(uploader.state(&token(), &id), Ok(VideoState::Processing));
        }
    }) else {
        return;
    };
    whole(&report);
}

#[test]
fn an_x_video_is_sent_and_posted() {
    let test = "an_x_video_is_sent_and_posted";
    let Some(report) = replayed(test, &["x-upload"], || {
        let uploader = XUploader::new();
        let id = sent(&uploader);
        assert_eq!(uploader.state(&token(), &id), Ok(VideoState::Processing));
        assert_eq!(uploader.state(&token(), &id), Ok(VideoState::Processed));
        uploader
            .publish(&token(), "1840000000000000001", &id, &video())
            .unwrap();
    }) else {
        return;
    };
    whole(&report);
}
