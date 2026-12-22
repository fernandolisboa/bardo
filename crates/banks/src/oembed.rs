//! Who made the video at a pasted link (#705, docs/spec/highlights.md
//! *Credit*, ADR-0065 point 4), asked of its own network over oEmbed.
//!
//! - One fixed address per network, with the video's address, as Bardo
//!   rebuilt it, as its only parameter. No key and nothing of the user.
//! - No redirect is followed.
//! - Only `title` and `author_name` are read, as plain text. The embed
//!   code, the thumbnail's address and the author's page are left unread,
//!   and nothing else is fetched.
//!
//! Checked on 2026-12-22: YouTube and Vimeo answer both fields; X answers
//! the author and no title; TikTok answers neither, though its
//! documentation lists them, so they are read in case it does again.

use std::sync::Arc;
use std::time::Duration;

use bardo_domain::{BankError, CreditFound, CreditLookup, LinkNetwork, LookupError, SourceLink};

use crate::fetcher::read_limited;
use crate::{UreqWire, Wire, WireError};

/// An answer is a few kilobytes; one much larger is no oEmbed answer.
const ANSWER_LIMIT: u64 = 256 * 1024;
const BODY_WAIT: Duration = Duration::from_secs(20);

/// Asks the networks' oEmbed addresses.
pub struct OEmbed {
    wire: Arc<dyn Wire>,
}

impl OEmbed {
    pub fn new(wire: Arc<dyn Wire>) -> Self {
        Self { wire }
    }

    pub fn https() -> Self {
        Self::new(Arc::new(UreqWire::waiting(BODY_WAIT)))
    }
}

fn endpoint(network: LinkNetwork) -> &'static str {
    match network {
        LinkNetwork::YouTube => "https://www.youtube.com/oembed",
        LinkNetwork::TikTok => "https://www.tiktok.com/oembed",
        LinkNetwork::X => "https://publish.x.com/oembed",
        LinkNetwork::Vimeo => "https://vimeo.com/api/oembed.json",
    }
}

impl CreditLookup for OEmbed {
    fn look_up(&self, link: &SourceLink) -> Result<CreditFound, LookupError> {
        let network = link.network().ok_or(LookupError::NotAsked)?;
        let query = form_urlencoded::Serializer::new(String::new())
            .append_pair("url", link.address())
            .append_pair("format", "json")
            .finish();
        let url = format!("{}?{query}", endpoint(network));
        let agent = format!(
            "Bardo/{} (https://fernandolisboa.github.io/bardo/)",
            env!("CARGO_PKG_VERSION")
        );
        let answer = self
            .wire
            .get(
                &url,
                &[
                    ("user-agent", agent),
                    ("accept", "application/json".to_owned()),
                ],
            )
            .map_err(|error| {
                LookupError::Unreachable(match error {
                    WireError::NotPublic => "the address is not public".to_owned(),
                    WireError::Failed(detail) => detail,
                })
            })?;
        match answer.status {
            200 => {}
            // YouTube says 400 for a video that never was, 401 for one
            // that may not be embedded and 403 for a private one.
            400 | 401 | 403 | 404 | 410 => return Err(LookupError::Refused(answer.status)),
            429 => return Err(LookupError::Wait),
            status => return Err(LookupError::Answer(format!("status {status}"))),
        }
        let body = read_limited(answer.body, ANSWER_LIMIT).map_err(|error| match error {
            BankError::Unreachable(detail) => LookupError::Unreachable(detail),
            error => LookupError::Answer(error.to_string()),
        })?;
        let answer: serde_json::Value = serde_json::from_slice(&body)
            .map_err(|error| LookupError::Answer(error.to_string()))?;
        let text = |name: &str| {
            answer
                .get(name)
                .and_then(serde_json::Value::as_str)
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map(str::to_owned)
        };
        let said = link.says();
        Ok(CreditFound {
            author: text("author_name").or(said.author),
            title: text("title"),
            address: said.address,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fetcher::testing::{Canned, TableWire};

    const YOUTUBE: &str = "https://www.youtube.com/oembed?url=https%3A%2F%2Fwww.youtube.com%2Fwatch%3Fv%3DjNQXAC9IVRw&format=json";
    const VIMEO: &str =
        "https://vimeo.com/api/oembed.json?url=https%3A%2F%2Fvimeo.com%2F76979871&format=json";
    const X: &str = "https://publish.x.com/oembed?url=https%3A%2F%2Fx.com%2Fi%2Fstatus%2F507185938620219395&format=json";
    const TIKTOK: &str = "https://www.tiktok.com/oembed?url=https%3A%2F%2Fwww.tiktok.com%2F%40someone%2Fvideo%2F7106594312292453675&format=json";

    fn ask(link: &str, url: &str, answer: Canned) -> Result<CreditFound, LookupError> {
        let wire = Arc::new(TableWire::default());
        wire.answer(url, answer);
        let link = SourceLink::parse(link).unwrap();
        let found = OEmbed::new(Arc::clone(&wire) as _).look_up(&link);
        let sent = wire.sent();
        assert_eq!(
            sent.iter().map(|(url, _)| url.as_str()).collect::<Vec<_>>(),
            [url],
            "one request, to the network's own address"
        );
        found
    }

    fn found(author: &str, title: Option<&str>, address: &str) -> CreditFound {
        CreditFound {
            author: Some(author.into()),
            title: title.map(Into::into),
            address: Some(address.into()),
        }
    }

    #[test]
    fn youtube_and_vimeo_say_the_title_and_the_author() {
        assert_eq!(
            ask(
                "https://youtu.be/jNQXAC9IVRw?si=tracking",
                YOUTUBE,
                Canned::ok(include_str!("../fixtures/oembed-youtube.json")),
            ),
            Ok(found(
                "jawed",
                Some("Me at the zoo"),
                "https://www.youtube.com/watch?v=jNQXAC9IVRw"
            ))
        );
        assert_eq!(
            ask(
                "https://vimeo.com/76979871",
                VIMEO,
                Canned::ok(include_str!("../fixtures/oembed-vimeo.json")),
            ),
            Ok(found(
                "Vimeo",
                Some("The New Vimeo Player (You Know, For Videos)"),
                "https://vimeo.com/76979871"
            ))
        );
    }

    #[test]
    fn x_says_the_author_and_no_title() {
        assert_eq!(
            ask(
                "https://twitter.com/i/status/507185938620219395",
                X,
                Canned::ok(include_str!("../fixtures/oembed-x.json")),
            ),
            Ok(found(
                "U.S. Department of the Interior",
                None,
                "https://x.com/i/status/507185938620219395"
            ))
        );
    }

    #[test]
    fn tiktoks_author_is_the_links_when_it_names_none() {
        let link = "https://www.tiktok.com/@someone/video/7106594312292453675";
        assert_eq!(
            ask(
                link,
                TIKTOK,
                Canned::ok(include_str!("../fixtures/oembed-tiktok.json")),
            ),
            Ok(found("@someone", None, link))
        );
        assert_eq!(
            ask(
                link,
                TIKTOK,
                Canned::ok(r#"{"title": "A dance", "author_name": "Some One"}"#),
            ),
            Ok(found("Some One", Some("A dance"), link))
        );
    }

    #[test]
    fn a_refusal_says_which_kind_it_is() {
        let link = "https://youtu.be/jNQXAC9IVRw";
        for (status, error) in [
            (400, LookupError::Refused(400)),
            (401, LookupError::Refused(401)),
            (403, LookupError::Refused(403)),
            (404, LookupError::Refused(404)),
            (429, LookupError::Wait),
            (500, LookupError::Answer("status 500".into())),
        ] {
            assert_eq!(ask(link, YOUTUBE, Canned::status(status)), Err(error));
        }
        // A redirect is never followed.
        assert_eq!(
            ask(
                link,
                YOUTUBE,
                Canned::status(302).with("location", "https://example.com/")
            ),
            Err(LookupError::Answer("status 302".into()))
        );
    }

    #[test]
    fn an_answer_that_is_no_json_or_far_too_large_is_refused() {
        let link = "https://youtu.be/jNQXAC9IVRw";
        for body in [
            "<!DOCTYPE html>".to_owned(),
            format!(r#"{{"title": "{}"}}"#, "a".repeat(300 * 1024)),
        ] {
            assert!(matches!(
                ask(link, YOUTUBE, Canned::ok(body)),
                Err(LookupError::Answer(_))
            ));
        }
        // Fields of another kind, or empty, are as good as absent.
        assert_eq!(
            ask(
                link,
                YOUTUBE,
                Canned::ok(r#"{"title": 4, "author_name": " "}"#)
            )
            .unwrap(),
            CreditFound {
                address: Some("https://www.youtube.com/watch?v=jNQXAC9IVRw".into()),
                ..CreditFound::default()
            }
        );
    }

    #[test]
    fn another_host_is_never_asked() {
        let wire = Arc::new(TableWire::default());
        let lookup = OEmbed::new(Arc::clone(&wire) as _);
        for link in [
            "https://example.com/watch?v=jNQXAC9IVRw",
            "https://youtube.com.example.net/watch?v=jNQXAC9IVRw",
            "https://vm.tiktok.com/ZM1234567/",
        ] {
            let link = SourceLink::parse(link).unwrap();
            assert_eq!(lookup.look_up(&link), Err(LookupError::NotAsked));
        }
        assert!(wire.sent().is_empty());
    }

    #[test]
    fn a_request_carries_bardos_name_and_nothing_of_the_user() {
        let wire = Arc::new(TableWire::default());
        let link = SourceLink::parse("https://vimeo.com/76979871").unwrap();
        let _ = OEmbed::new(Arc::clone(&wire) as _).look_up(&link);
        let headers: Vec<String> = wire.sent()[0]
            .1
            .iter()
            .map(|(name, _)| name.clone())
            .collect();
        assert_eq!(headers, ["user-agent", "accept"]);
    }

    #[test]
    fn no_connection_is_said_as_such() {
        let wire = Arc::new(TableWire {
            private: vec!["vimeo.com".into()],
            ..TableWire::default()
        });
        let link = SourceLink::parse("https://vimeo.com/76979871").unwrap();
        assert!(matches!(
            OEmbed::new(wire as _).look_up(&link),
            Err(LookupError::Unreachable(_))
        ));
    }
}
