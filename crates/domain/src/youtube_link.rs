//! A YouTube link as a reference video (#386, `docs/spec/learned-styles.md`,
//! ADR-0052): the analysis model reads a public YouTube video from its
//! address; Bardo itself never requests it.
//!
//! Bardo reads YouTube addresses only: `youtube.com/watch?v=<id>`,
//! `youtu.be/<id>` and `youtube.com/shorts/<id>`. The text is parsed and
//! its host compared whole, never by how the text starts, so a look-alike
//! (`youtube.com.example.net`, `youtube.com@example.net`) is refused.
//! Only the video's id is kept, and every address Bardo sends or shows is
//! rebuilt from it in one form: the text as typed is never kept.

use std::fmt;

/// The hosts whose addresses Bardo reads, compared whole.
const WATCH_HOSTS: [&str; 3] = ["youtube.com", "www.youtube.com", "m.youtube.com"];
const SHORT_HOSTS: [&str; 1] = ["youtu.be"];
/// Every YouTube video id is this long.
const ID_CHARS: usize = 11;

/// A YouTube video, by its id.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct YouTubeVideo(String);

impl YouTubeVideo {
    /// The video an address the user typed or pasted points at, when it
    /// is one of the YouTube addresses Bardo reads. `None` for anything
    /// else.
    pub fn parse(typed: &str) -> Option<Self> {
        let typed = typed.trim();
        // One address, and nothing an address does not hold as typed:
        // no spaces and no backslashes. Escapes are refused in the host
        // and the path below; the query may hold them in pairs Bardo
        // never reads, as links copied from YouTube do.
        if typed.is_empty()
            || typed
                .chars()
                .any(|c| c.is_whitespace() || c.is_control() || c == '\\')
        {
            return None;
        }
        let rest = match typed.split_once("://") {
            Some((scheme, rest)) => {
                let scheme = scheme.to_ascii_lowercase();
                (scheme == "https" || scheme == "http").then_some(rest)?
            }
            None => typed,
        };
        let host_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let (host, rest) = rest.split_at(host_end);
        // A user name or a port means another address than YouTube's.
        if host.contains(['@', ':']) {
            return None;
        }
        let host = host.to_ascii_lowercase();
        let rest = rest.split('#').next().unwrap_or_default();
        let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
        let path = path.strip_suffix('/').unwrap_or(path);
        if host.contains('%') || path.contains('%') {
            return None;
        }
        let id = if WATCH_HOSTS.contains(&host.as_str()) {
            match path {
                "/watch" => query.split('&').find_map(|pair| pair.strip_prefix("v="))?,
                _ => path.strip_prefix("/shorts/")?,
            }
        } else if SHORT_HOSTS.contains(&host.as_str()) {
            path.strip_prefix('/')?
        } else {
            return None;
        };
        Self::from_id(id)
    }

    /// A video by its id, when it is one: eleven letters, digits, `-` or
    /// `_`. What a project package or a backup holds is read through it.
    pub fn from_id(id: &str) -> Option<Self> {
        let plain = id.len() == ID_CHARS
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
        plain.then(|| Self(id.to_owned()))
    }

    pub fn id(&self) -> &str {
        &self.0
    }

    /// The video's address, in the one form Bardo sends and shows.
    pub fn address(&self) -> String {
        format!("https://www.youtube.com/watch?v={}", self.0)
    }
}

impl YouTubeVideo {
    /// The address of the moment `at` from the video's start, as a
    /// moments board links it (#389): the one address form with the time
    /// in whole seconds. Opened by the user's browser on their click;
    /// Bardo never requests it.
    pub fn address_at(&self, at: std::time::Duration) -> String {
        format!("{}&t={}s", self.address(), at.as_secs())
    }
}

impl fmt::Display for YouTubeVideo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.address())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "dQw4w9WgXcQ";

    fn id_of(typed: &str) -> Option<String> {
        YouTubeVideo::parse(typed).map(|video| video.id().to_owned())
    }

    #[test]
    fn the_three_forms_are_read_and_rebuilt_to_one() {
        for typed in [
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://youtube.com/watch?v=dQw4w9WgXcQ&t=42s",
            "http://m.youtube.com/watch?feature=share&v=dQw4w9WgXcQ",
            "youtube.com/watch?v=dQw4w9WgXcQ",
            "  HTTPS://WWW.YouTube.com/watch/?v=dQw4w9WgXcQ#comments  ",
            "https://youtu.be/dQw4w9WgXcQ",
            "https://youtu.be/dQw4w9WgXcQ?si=abc123",
            "youtu.be/dQw4w9WgXcQ",
            "https://www.youtube.com/shorts/dQw4w9WgXcQ",
            "https://youtube.com/shorts/dQw4w9WgXcQ/?feature=share",
            // Copied from search results or a share sheet: escapes in
            // pairs Bardo never reads.
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&pp=ygUJcmljayByb2xs%3D%3D",
            "https://youtu.be/dQw4w9WgXcQ?si=Ab%2Dcd",
        ] {
            let video = YouTubeVideo::parse(typed).unwrap_or_else(|| panic!("{typed} is read"));
            assert_eq!(video.id(), ID, "{typed}");
            assert_eq!(
                video.address(),
                "https://www.youtube.com/watch?v=dQw4w9WgXcQ"
            );
        }
    }

    #[test]
    fn a_moment_links_the_rebuilt_address_with_whole_seconds() {
        let video = YouTubeVideo::parse("https://youtu.be/dQw4w9WgXcQ?si=x&t=99").unwrap();
        assert_eq!(
            video.address_at(std::time::Duration::from_millis(83_900)),
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=83s"
        );
        assert_eq!(
            video.address_at(std::time::Duration::ZERO),
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=0s"
        );
    }

    #[test]
    fn look_alikes_and_other_hosts_are_refused() {
        for typed in [
            "https://youtube.com.example.net/watch?v=dQw4w9WgXcQ",
            "https://www.youtube.com.example.net/watch?v=dQw4w9WgXcQ",
            "https://example.net/youtube.com/watch?v=dQw4w9WgXcQ",
            "https://notyoutube.com/watch?v=dQw4w9WgXcQ",
            "https://youtube.com@example.net/watch?v=dQw4w9WgXcQ",
            "https://user@youtube.com/watch?v=dQw4w9WgXcQ",
            "https://youtube.com:8080/watch?v=dQw4w9WgXcQ",
            "https://youtu.be.example.net/dQw4w9WgXcQ",
            "https://example.net/?u=https://youtu.be/dQw4w9WgXcQ",
            "https://youtube.com\\@example.net/watch?v=dQw4w9WgXcQ",
            "https://youtube%2Ecom/watch?v=dQw4w9WgXcQ",
            "https://www.youtube.com/watch%3Fv=dQw4w9WgXcQ",
            "https://www.youtube.com/watch?v=dQw4w9WgXc%51",
            "https://youtu.be/dQw4w9WgXc%51",
            "ftp://youtube.com/watch?v=dQw4w9WgXcQ",
            "javascript://youtube.com/watch?v=dQw4w9WgXcQ",
            "file:///C:/videos/clip.mp4",
            "https://vimeo.com/123456",
            "https://www.tiktok.com/@someone/video/1234567890",
        ] {
            assert_eq!(id_of(typed), None, "{typed} is refused");
        }
    }

    #[test]
    fn only_a_video_of_the_three_forms_is_read() {
        for typed in [
            "",
            "dQw4w9WgXcQ",
            "https://www.youtube.com/",
            "https://www.youtube.com/watch",
            "https://www.youtube.com/watch?list=PL123",
            "https://www.youtube.com/watch?vv=dQw4w9WgXcQ",
            "https://www.youtube.com/@somechannel",
            "https://www.youtube.com/embed/dQw4w9WgXcQ",
            "https://www.youtube.com/shorts/",
            "https://youtu.be/",
            "https://youtu.be/dQw4w9WgXcQ/extra",
            "https://youtu.be/dQw4w9WgXc",
            "https://youtu.be/dQw4w9WgXcQQ",
            "https://youtu.be/dQw4w9Wg.cQ",
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ extra",
        ] {
            assert_eq!(id_of(typed), None, "{typed:?} is refused");
        }
    }

    #[test]
    fn an_id_is_eleven_plain_characters() {
        assert!(YouTubeVideo::from_id("a-b_c1D2e3F").is_some());
        assert!(YouTubeVideo::from_id("a-b_c1D2e3").is_none());
        assert!(YouTubeVideo::from_id("a-b_c1D2e3F/").is_none());
        assert!(YouTubeVideo::from_id("../../etc/p").is_none());
    }
}
