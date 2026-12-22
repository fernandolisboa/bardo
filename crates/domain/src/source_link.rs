//! The link of a source video (#705, `docs/spec/highlights.md` *Credit*,
//! ADR-0065): the address of the original, where the user has one.
//!
//! A video of YouTube, TikTok, X or Vimeo is recognised by its address,
//! parsed and with the host compared whole, and its address is rebuilt in
//! one form: what the user copied around it (tracking, a playlist) is
//! dropped. Only such a link is ever asked who its author is. Any other
//! web address is kept as the credit's address and asked nothing.

use std::fmt;

use crate::YouTubeVideo;
use crate::source_video::{CreditFound, MAX_LINK_CHARS};

/// The networks that say who made a video, with no key (oEmbed).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LinkNetwork {
    YouTube,
    TikTok,
    X,
    Vimeo,
}

impl LinkNetwork {
    pub const ALL: [LinkNetwork; 4] = [Self::YouTube, Self::TikTok, Self::X, Self::Vimeo];

    /// Its name, the same in every language.
    pub fn name(self) -> &'static str {
        match self {
            Self::YouTube => "YouTube",
            Self::TikTok => "TikTok",
            Self::X => "X",
            Self::Vimeo => "Vimeo",
        }
    }
}

const YOUTUBE_HOSTS: [&str; 3] = ["youtube.com", "www.youtube.com", "m.youtube.com"];
const TIKTOK_HOSTS: [&str; 3] = ["tiktok.com", "www.tiktok.com", "m.tiktok.com"];
const X_HOSTS: [&str; 6] = [
    "x.com",
    "www.x.com",
    "mobile.x.com",
    "twitter.com",
    "www.twitter.com",
    "mobile.twitter.com",
];
const VIMEO_HOSTS: [&str; 2] = ["vimeo.com", "www.vimeo.com"];
const VIMEO_PLAYER_HOST: &str = "player.vimeo.com";

/// A source video's link.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SourceLink {
    network: Option<LinkNetwork>,
    address: String,
    /// The author's handle, where the address names one that is theirs.
    handle: Option<String>,
}

impl SourceLink {
    /// The link the user typed or pasted. `None` when the text is not one
    /// web address.
    pub fn parse(typed: &str) -> Option<Self> {
        let typed = typed.trim();
        if typed.is_empty()
            || typed.chars().count() > MAX_LINK_CHARS
            || typed
                .chars()
                .any(|c| c.is_whitespace() || c.is_control() || c == '\\')
        {
            return None;
        }
        let parts = Parts::of(typed)?;
        Some(known(typed, &parts).unwrap_or_else(|| Self {
            network: None,
            address: format!("{}://{}", parts.scheme, parts.rest),
            handle: None,
        }))
    }

    /// The network that can be asked who made the video, when it is one of
    /// a network Bardo knows.
    pub fn network(&self) -> Option<LinkNetwork> {
        self.network
    }

    /// The address, in the one form Bardo keeps, shows and asks about.
    pub fn address(&self) -> &str {
        &self.address
    }

    /// What the link itself says, before anyone is asked: the address,
    /// and TikTok's author, whose handle is part of the address (its
    /// oEmbed answer may leave the author out).
    pub fn says(&self) -> CreditFound {
        CreditFound {
            author: self.handle.as_ref().map(|handle| format!("@{handle}")),
            title: None,
            address: Some(self.address.clone()),
        }
    }

    fn of(network: LinkNetwork, address: String) -> Self {
        Self {
            network: Some(network),
            address,
            handle: None,
        }
    }
}

/// Why a network did not say who made a video.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LookupError {
    /// The link is no video of a network Bardo knows: nothing was asked.
    #[error("the link is of no network that says who made a video")]
    NotAsked,
    /// The network does not say: the video is private, removed, or never
    /// was.
    #[error("the network says nothing of the video ({0})")]
    Refused(u16),
    /// Too many questions for now.
    #[error("the network asks to wait")]
    Wait,
    #[error("the network could not be reached: {0}")]
    Unreachable(String),
    #[error("the network's answer could not be read: {0}")]
    Answer(String),
}

/// Asks a link's network who made the video. Only a link the user pasted
/// is ever asked about, and only for the names: the video, its page and
/// its thumbnail are never fetched.
pub trait CreditLookup: Send + Sync {
    /// Waits for the network: for a background thread.
    fn look_up(&self, link: &SourceLink) -> Result<CreditFound, LookupError>;
}

impl fmt::Display for SourceLink {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.address)
    }
}

/// An address taken apart.
struct Parts<'a> {
    scheme: &'static str,
    /// Everything after `://`.
    rest: &'a str,
    /// In lowercase, with its port when it names one.
    host: String,
    path: &'a str,
    query: &'a str,
}

impl<'a> Parts<'a> {
    fn of(typed: &'a str) -> Option<Self> {
        // A scheme comes before anything else: `://` further on is part of
        // the path or of the query.
        let scheme = typed
            .split_once("://")
            .filter(|(scheme, _)| !scheme.contains(['/', '?', '#']));
        let (scheme, rest) = match scheme {
            Some((scheme, rest)) if scheme.eq_ignore_ascii_case("https") => ("https", rest),
            Some((scheme, rest)) if scheme.eq_ignore_ascii_case("http") => ("http", rest),
            Some(_) => return None,
            None => ("https", typed),
        };
        let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let (host, after) = rest.split_at(end);
        let host = host.to_ascii_lowercase();
        let name = host.split(':').next().unwrap_or_default();
        // A name with a dot in it, and no user name: `a@b` points
        // somewhere else than it looks.
        let plain = !host.contains(['@', '%', '[', ']'])
            && name.contains('.')
            && name.split('.').all(|label| !label.is_empty());
        if !plain {
            return None;
        }
        let after = after.split('#').next().unwrap_or_default();
        let (path, query) = after.split_once('?').unwrap_or((after, ""));
        Some(Self {
            scheme,
            rest,
            host,
            path: path.trim_end_matches('/'),
            query,
        })
    }

    fn query(&self, name: &str) -> Option<&'a str> {
        self.query
            .split('&')
            .filter_map(|pair| pair.split_once('='))
            .find_map(|(key, value)| (key == name).then_some(value))
    }
}

/// The video of a known network at this address, if it is one.
fn known(typed: &str, parts: &Parts<'_>) -> Option<SourceLink> {
    if let Some(video) = YouTubeVideo::parse(typed) {
        return Some(SourceLink::of(LinkNetwork::YouTube, video.address()));
    }
    let host = parts.host.as_str();
    let segments: Vec<&str> = parts
        .path
        .strip_prefix('/')
        .unwrap_or_default()
        .split('/')
        .collect();
    if YOUTUBE_HOSTS.contains(&host) {
        // A stream keeps its own address once it is over.
        let ["live", id] = segments[..] else {
            return None;
        };
        let video = YouTubeVideo::from_id(id)?;
        return Some(SourceLink::of(LinkNetwork::YouTube, video.address()));
    }
    if TIKTOK_HOSTS.contains(&host) {
        let [user, "video", id] = segments[..] else {
            return None;
        };
        let handle = user.strip_prefix('@').filter(|name| is_handle(name))?;
        return is_number(id).then(|| SourceLink {
            handle: Some(handle.to_owned()),
            ..SourceLink::of(
                LinkNetwork::TikTok,
                format!("https://www.tiktok.com/@{handle}/video/{id}"),
            )
        });
    }
    if X_HOSTS.contains(&host) {
        // `…/video/1` may follow. X opens the post whatever handle the
        // address names, so the handle is not taken for the author's.
        let [user, "status", id, ..] = segments[..] else {
            return None;
        };
        return (is_handle(user) && is_number(id))
            .then(|| SourceLink::of(LinkNetwork::X, format!("https://x.com/{user}/status/{id}")));
    }
    let (id, hash) = if VIMEO_HOSTS.contains(&host) {
        match segments[..] {
            [id] | ["channels", _, id] | ["groups", _, "videos", id] => (id, None),
            // An unlisted video's address ends in its own key.
            [id, hash] => (id, Some(hash)),
            _ => return None,
        }
    } else if host == VIMEO_PLAYER_HOST {
        let ["video", id] = segments[..] else {
            return None;
        };
        (id, parts.query("h"))
    } else {
        return None;
    };
    if !is_number(id) {
        return None;
    }
    let address = match hash {
        None => format!("https://vimeo.com/{id}"),
        Some(hash) if is_key(hash) => format!("https://vimeo.com/{id}/{hash}"),
        Some(_) => return None,
    };
    Some(SourceLink::of(LinkNetwork::Vimeo, address))
}

fn is_number(text: &str) -> bool {
    (1..=25).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit())
}

fn is_key(text: &str) -> bool {
    (1..=40).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn is_handle(text: &str) -> bool {
    (1..=40).contains(&text.len())
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'.')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(typed: &str) -> (Option<LinkNetwork>, String) {
        let link = SourceLink::parse(typed).unwrap_or_else(|| panic!("{typed} is a link"));
        (link.network(), link.address().to_owned())
    }

    #[test]
    fn a_known_networks_video_is_rebuilt_in_one_form() {
        use LinkNetwork::{TikTok, Vimeo, X, YouTube};
        for (typed, network, address) in [
            (
                "https://youtu.be/dQw4w9WgXcQ?si=abc",
                YouTube,
                "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            ),
            (
                "https://www.youtube.com/live/dQw4w9WgXcQ?feature=share",
                YouTube,
                "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            ),
            (
                "https://www.tiktok.com/@some.one_1/video/7212345678901234567?is_from_webapp=1",
                TikTok,
                "https://www.tiktok.com/@some.one_1/video/7212345678901234567",
            ),
            (
                "twitter.com/Someone/status/1234567890/video/1",
                X,
                "https://x.com/Someone/status/1234567890",
            ),
            (
                "https://X.com/i/status/1234567890?s=20",
                X,
                "https://x.com/i/status/1234567890",
            ),
            (
                "https://vimeo.com/76979871",
                Vimeo,
                "https://vimeo.com/76979871",
            ),
            (
                "https://vimeo.com/76979871/abcdef1234?share=copy",
                Vimeo,
                "https://vimeo.com/76979871/abcdef1234",
            ),
            (
                "https://player.vimeo.com/video/76979871?h=abcdef1234&title=0",
                Vimeo,
                "https://vimeo.com/76979871/abcdef1234",
            ),
            (
                "https://vimeo.com/channels/staffpicks/76979871",
                Vimeo,
                "https://vimeo.com/76979871",
            ),
        ] {
            assert_eq!(read(typed), (Some(network), address.to_owned()), "{typed}");
        }
    }

    #[test]
    fn another_address_is_kept_and_names_no_network() {
        for (typed, address) in [
            (
                "https://example.com/talk?id=4",
                "https://example.com/talk?id=4",
            ),
            ("example.com/talk", "https://example.com/talk"),
            (
                "example.com/open?to=https://vimeo.com/76979871",
                "https://example.com/open?to=https://vimeo.com/76979871",
            ),
            ("http://example.com:8080/a", "http://example.com:8080/a"),
            // Look-alikes, and pages of a network that are no video.
            (
                "https://youtube.com.example.net/watch?v=dQw4w9WgXcQ",
                "https://youtube.com.example.net/watch?v=dQw4w9WgXcQ",
            ),
            (
                "https://notvimeo.com/76979871",
                "https://notvimeo.com/76979871",
            ),
            (
                "https://x.com:444/a/status/1",
                "https://x.com:444/a/status/1",
            ),
            (
                "https://www.youtube.com/@someone",
                "https://www.youtube.com/@someone",
            ),
            (
                "https://vm.tiktok.com/ZM1234567/",
                "https://vm.tiktok.com/ZM1234567/",
            ),
            (
                "https://vimeo.com/76979871/a-b",
                "https://vimeo.com/76979871/a-b",
            ),
        ] {
            assert_eq!(read(typed), (None, address.to_owned()), "{typed}");
        }
    }

    #[test]
    fn text_that_is_no_web_address_is_no_link() {
        for typed in [
            "",
            "   ",
            "the talk",
            "talk",
            "ftp://example.com/a",
            "file:///C:/talk.mp4",
            "javascript://example.com/%0aalert(1)",
            "https://youtube.com@example.net/watch?v=dQw4w9WgXcQ",
            "https://example..com/a",
            "https://",
            "https://example.com/a b",
            "https://example.com\\a",
        ] {
            assert_eq!(SourceLink::parse(typed), None, "{typed}");
        }
    }

    #[test]
    fn a_link_says_its_address_and_tiktoks_its_author() {
        let tiktok = SourceLink::parse("https://www.tiktok.com/@someone/video/72").unwrap();
        assert_eq!(tiktok.says().author.as_deref(), Some("@someone"));
        let x = SourceLink::parse("https://x.com/someone/status/72").unwrap();
        assert_eq!(x.says().author, None, "X opens any handle");
        assert_eq!(
            x.says().address.as_deref(),
            Some("https://x.com/someone/status/72")
        );
    }
}
