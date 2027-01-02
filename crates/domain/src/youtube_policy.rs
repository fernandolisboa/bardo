//! What the YouTube API Services Developer Policies ask of Bardo (issue
//! #145, ADR-0012): the privacy policy the user accepts before Bardo uses
//! YouTube, and how long data read from YouTube may stay in the database.
//!
//! The retention rule: nothing read from YouTube is kept more than
//! [`KEEP_AT_MOST`], except the numbers of a channel's own posts while
//! Bardo holds that channel's authorization and has confirmed it within
//! that time. Numbers Bardo works out from YouTube data (research scores,
//! theme rankings) go with the data they came from. A daily upkeep
//! deletes what the rule no longer allows, so it deletes anything that
//! would pass the limit before the next upkeep.

use std::time::{Duration, SystemTime};

use crate::{NetworkAccountId, NetworkConnection, ProfileId, RepositoryError};

const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// The privacy policy's version. Raised when Bardo starts using YouTube
/// data in a way the accepted version did not describe, so the user is
/// asked to accept it again (policy III.D.1).
///
/// Version 2: the policy says what a reference video's analysis sends
/// to Google's Gemini API and when it is removed (#384).
/// Version 3: the policy says what a question to Ask Bardo sends to
/// Anthropic, what Bardo never adds, and that questions are kept (#422).
/// Version 4: the policy says that a YouTube link added to a learned
/// style sends its address to Google's Gemini API, which reads the video
/// itself, and that Bardo fetches nothing of it (#386).
/// Version 5: the policy says what a dossier's research sends to Anthropic
/// and what its web tools fetch and search for (#436).
/// Version 6: the policy says what a dossier's story bible sends to
/// Anthropic: its confirmed entries, the typed ones included (#437).
/// Version 7: the policy says what the dossier check of a script sends to
/// Anthropic: the script and the dossier's confirmed entries (#438).
/// Version 8: the policy says what searching the media banks sends to each
/// bank switched on, what the banks and their file hosts see, and that
/// nothing of a video goes to them (#440).
/// Version 9: the policy says what the media review sends to Anthropic:
/// the re-encoded thumbnails, the media terms and the confirmed entries'
/// names (#441).
/// Version 10: the policy says what the free re-check of found media's
/// pages sends to each bank: the ids of the results the renders show
/// (#442).
/// Version 11: the policy says what a custom bank added from a
/// description file is sent: the same as a built-in bank, at the address
/// and with the key the user's description names (#443).
/// Version 12: the policy says what the scene plan is sent of found media,
/// the look line a drawn neighbour's image request carries, and the found
/// frames an AI bridge sends to a video model (#444).
/// Version 13: the policy says what a clip that starts from the scene
/// before sends its video model: that scene's last frame, found media's
/// only under the bridge's rules, and the scene's image as its end (#446).
/// Version 14: the policy says what a suggestion in the line of a learned
/// style sends Claude: the style's Themes section and its reference
/// videos' subjects, with the names it keeps out masked (#391).
/// Version 15: the policy says that text goes to OpenAI or Google's Gemini
/// in place of Claude when the user picks them, and research to OpenAI
/// (#570).
/// Version 16: the policy says that pictures go to OpenAI when the user
/// picks one of its picture models, for the default or a channel (#573).
/// Version 17: the policy says that a capture's sound goes to Google's
/// Gemini Transcribe when the user picks Google for transcription, and the
/// music prompt to Lyria when the user composes with it (#574).
/// Version 18: the policy says that a narrator with one of Google's voices
/// sends the script's text to Gemini to read, and the reading back to
/// Gemini Transcribe to time its words (#575).
/// Version 19: the policy says that checking the Google AI plan sends
/// Google one fixed tiny request through the user's own Antigravity
/// command line, kept in its saved conversations (#577).
/// Version 20: the policy says that, with the Google AI plan as the Google
/// route, Gemini's text requests go to Google through that program, each
/// an Interaction kept in its saved conversations (#578).
/// Version 21: the policy says that, with OpenAI chosen for video
/// analysis, a reference video file's frames and sound go to OpenAI as
/// the model asks for them, never the file (#588).
/// Version 22: the policy says that, with a Firecrawl key saved and an
/// index switched on, each pass of a dossier research is preceded by a
/// lookup of its focus in Firecrawl's free indexes, and what that sends
/// (#672).
/// Version 23: the policy says what the ChatGPT plan's sign-in and checks
/// send OpenAI, and that with the plan as the OpenAI route OpenAI's text
/// goes under the plan instead of the key (#590).
/// Version 24: the policy says that the link the user pastes for a source
/// video goes to its own network, YouTube, TikTok, X or Vimeo, which
/// answers with the title and the author (#705).
/// Version 25: the policy says that reading a source video sends the sound
/// of the part chosen, and nothing of its picture, to the transcription
/// provider the user picked (#706).
/// Version 26: the policy says that finding highlights sends what is said
/// in a source video to the text provider, and each highlight's words to
/// the decision engine (#707).
/// Version 27: the policy says that making a highlight's video may send the
/// sound of what was not read of it to the transcription provider, and
/// that its posts are written from what is said in it (#709).
/// Version 28: the policy says that a clip that continues the clip
/// before it sends Google that clip's last seconds (#494).
/// Version 29: the policy says that cleaning or changing a highlight's
/// voice sends its sound to ElevenLabs, and that composing a soundtrack
/// sends the line that asks for it to its composer (#714).
/// Version 30: the policy says that the checks of what an AI wrote or found
/// go to the provider of the model picked for them, which may not be the
/// one that writes (#787).
/// Version 31: the policy says that a highlight's words go to the text
/// provider when its opening or closing is written, and that text to the
/// narration provider when it is read (#715).
/// Version 32: the policy says that a motion guide, its scene's text and
/// its contact sheet go to the provider of the model picked for the AI
/// checks, and what that model finds wrong to the writer's (#788).
/// Version 33: the policy says that the script check sends the script and
/// what the video is to the provider of the AI checks (#790).
/// Version 34: the policy says that looking for highlights in what is seen
/// sends Google a small copy of the source, or the address of a public
/// YouTube video (#716).
/// Version 35: the policy says that the check of a dossier's entries sends
/// them and the notes of their research to the provider of the AI checks
/// (#794).
/// Version 36: the policy says that the picture check sends the scenes'
/// pictures, narration and prompts to the provider of the AI checks (#791).
/// Version 37: the policy says that the narration check sends a narration's
/// sound to the transcription provider (#795).
/// Version 38: the policy says that the post texts check sends the texts, the
/// thumbnail and what is said in the video to that provider (#796).
/// Version 39: the policy says that the clip check sends frames of the
/// clips, and the pictures they were made from, to the provider of the AI
/// checks (#792).
/// Version 40: the policy says that dubbing a highlight sends its sound to
/// ElevenLabs, and that translating its captions sends what is said to the
/// provider that writes (#718).
/// Version 41: the policy says that the scene plan check sends the image
/// prompts, with the narration, the characters and the names the dossier
/// confirmed, to the provider of the AI checks (#793).
/// Version 42: the policy says that writing a custom scene sends its
/// narration, the confirmed entries, its page and frames of it to the
/// provider that writes scenes and to that of the AI checks (#741).
/// Version 43: the policy says that reading footage of a video sends its
/// sound to the transcription provider (#477).
/// Version 44: the policy says that drawing a character's pose sheet sends
/// its description, the look, its portrait and its own poses to Google
/// (#823).
/// Version 45: the policy says that planning a video's scenes sends the
/// text model the poses of the characters who appear (#827).
/// Version 46: the policy says that writing a script sends the first words
/// of the channel's last videos (#852).
/// Version 47: the policy says that writing a script again with a note
/// sends the writer the current script and the note (#854).
/// Version 48: the policy says that writing the music prompt, the thumbnail
/// or the post texts sends what the video says (#855).
/// Version 49: the policy says what of an idea the decision engine reads,
/// its first line among it, and that writing a script sends that line
/// (#859).
/// Version 50: the policy says that suggesting ideas sends the provider
/// that writes them the titles, niches and first-week views of the
/// channel's own published videos (#860).
/// Version 51: the policy says what making a version in another language
/// sends, the opening text on screen among it (#863).
/// Version 52: the policy says what the decision engine reads to pick a
/// video's title (#861).
/// Version 53: the policy says that a pose sheet may be drawn by OpenAI,
/// and what it is asked not to keep (#828).
/// Version 54: the policy says that fetching the ground of a relief map
/// shows Amazon this computer's address and about where the map is (#735).
/// Version 55: the policy says what having a 3D scene written sends, and
/// what its program could read (#736).
pub const PRIVACY_POLICY_VERSION: u32 = 55;

/// The privacy policy the user accepted, and when.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrivacyConsent {
    pub version: u32,
    pub accepted_at: SystemTime,
}

impl PrivacyConsent {
    /// The current policy, accepted `at`.
    pub fn current(at: SystemTime) -> Self {
        Self {
            version: PRIVACY_POLICY_VERSION,
            accepted_at: at,
        }
    }

    /// Whether it is the policy Bardo has now.
    pub fn is_current(&self) -> bool {
        self.version == PRIVACY_POLICY_VERSION
    }
}

/// The longest YouTube data may be kept, and how long a channel's
/// authorization may go unconfirmed (policies III.E.4 and III.D.2).
pub const KEEP_AT_MOST: Duration = Duration::from_secs(30 * 24 * 60 * 60);

/// How often the upkeep runs while Bardo or its background agent is up.
pub const UPKEEP_EVERY: Duration = DAY;

/// How old a channel's post numbers may get before a start reads them
/// again, whatever the automatic sync setting, so they are refreshed
/// rather than deleted.
pub const REFRESH_AFTER: Duration = Duration::from_secs(25 * 24 * 60 * 60);

/// The oldest YouTube data an upkeep at `now` keeps: anything older would
/// pass [`KEEP_AT_MOST`] before the next upkeep.
pub fn keep_since(now: SystemTime) -> SystemTime {
    now.checked_sub(KEEP_AT_MOST - UPKEEP_EVERY)
        .unwrap_or(SystemTime::UNIX_EPOCH)
}

/// When the network last confirmed the connection's authorization: its
/// last accepted refresh, or the connection itself.
pub fn confirmed_at(connection: &NetworkConnection) -> SystemTime {
    connection
        .refreshed_at
        .map_or(connection.connected_at, |refreshed| {
            refreshed.max(connection.connected_at)
        })
}

/// Whether an upkeep at `now` may keep what Bardo read through the
/// connection.
pub fn authorization_current(connection: &NetworkConnection, now: SystemTime) -> bool {
    confirmed_at(connection) >= keep_since(now)
}

/// What one upkeep keeps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YouTubeRetention {
    /// See [`keep_since`].
    pub keep_since: SystemTime,
    /// The YouTube accounts whose authorization is current: their posts'
    /// numbers stay whatever their age.
    pub authorized: Vec<NetworkAccountId>,
}

impl YouTubeRetention {
    pub fn at(now: SystemTime, authorized: Vec<NetworkAccountId>) -> Self {
        Self {
            keep_since: keep_since(now),
            authorized,
        }
    }
}

/// What a deletion removed, for the log and the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Forgotten {
    /// Niche research results.
    pub research: usize,
    /// Theme rankings cleared.
    pub rankings: usize,
    /// Post snapshots deleted.
    pub snapshots: usize,
    /// Snapshots that lost the owner's numbers (YouTube Analytics).
    pub owner_numbers: usize,
    /// Posts that lost their retention curve.
    pub curves: usize,
}

impl Forgotten {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

impl std::ops::Add for Forgotten {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self {
            research: self.research + other.research,
            rankings: self.rankings + other.rankings,
            snapshots: self.snapshots + other.snapshots,
            owner_numbers: self.owner_numbers + other.owner_numbers,
            curves: self.curves + other.curves,
        }
    }
}

/// Deletes stored YouTube data. Bardo's own records stay: the channels,
/// themes, projects, the address of each post and what Bardo uploaded.
pub trait YouTubeDataStore: Send + Sync {
    /// Deletes the owner's YouTube data `rule` no longer allows: niche
    /// research fetched and theme rankings made before `keep_since`; the
    /// numbers of YouTube posts taken before it, unless the post's account
    /// is authorized; the owner's numbers and retention curves of posts
    /// whose account is not; and every number of a post YouTube has not
    /// shown since before `keep_since`.
    fn forget_expired(
        &self,
        owner: ProfileId,
        rule: &YouTubeRetention,
    ) -> Result<Forgotten, RepositoryError>;

    /// Deletes what Bardo read through `account`'s authorization: the
    /// owner's numbers and retention curves of its YouTube posts, and
    /// their numbers taken before `keep_since`.
    fn forget_account(
        &self,
        account: NetworkAccountId,
        keep_since: SystemTime,
    ) -> Result<Forgotten, RepositoryError>;

    /// Deletes every YouTube datum the owner has: research, rankings, and
    /// the numbers and curves of their YouTube posts.
    fn forget_all(&self, owner: ProfileId) -> Result<Forgotten, RepositoryError>;

    /// Whether the owner accepted the current privacy policy, as stored
    /// now: background work reads it fresh, since another process (the
    /// window or the agent) may have changed it.
    fn privacy_accepted(&self, owner: ProfileId) -> Result<bool, RepositoryError>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ConnectedIdentity, ConnectionStatus};

    fn at(days: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_000 * 86_400) + DAY * days as u32
    }

    fn connection(connected: SystemTime, refreshed: Option<SystemTime>) -> NetworkConnection {
        NetworkConnection {
            account: NetworkAccountId::new(),
            owner: ProfileId::new(),
            status: ConnectionStatus::Connected,
            identity: ConnectedIdentity {
                id: "UC123".into(),
                name: "Channel".into(),
            },
            scopes: Vec::new(),
            expires_at: connected,
            connected_at: connected,
            refreshed_at: refreshed,
        }
    }

    #[test]
    fn an_upkeep_keeps_what_stays_within_thirty_days_until_the_next() {
        let now = at(100);
        assert_eq!(keep_since(now), at(71));
        // Kept today, it is 30 days old at the next upkeep: no older.
        assert_eq!(
            (now + UPKEEP_EVERY).duration_since(keep_since(now)).ok(),
            Some(KEEP_AT_MOST)
        );
    }

    #[test]
    fn a_connection_is_confirmed_by_its_last_refresh_or_its_start() {
        assert_eq!(confirmed_at(&connection(at(10), None)), at(10));
        assert_eq!(confirmed_at(&connection(at(10), Some(at(40)))), at(40));
        // Reconnected after the last refresh of the earlier connection.
        assert_eq!(confirmed_at(&connection(at(50), Some(at(40)))), at(50));
    }

    #[test]
    fn authorization_lapses_once_confirmed_before_the_kept_window() {
        let now = at(100);
        assert!(authorization_current(&connection(at(71), None), now));
        assert!(!authorization_current(
            &connection(at(71) - Duration::from_secs(1), None),
            now
        ));
        assert!(authorization_current(&connection(at(1), Some(at(99))), now));
        assert!(!authorization_current(
            &connection(at(1), Some(at(70))),
            now
        ));
    }

    #[test]
    fn only_the_current_policy_counts_as_accepted() {
        assert!(PrivacyConsent::current(at(1)).is_current());
        let older = PrivacyConsent {
            version: PRIVACY_POLICY_VERSION - 1,
            accepted_at: at(1),
        };
        assert!(!older.is_current());
    }

    #[test]
    fn deletions_add_up() {
        let one = Forgotten {
            research: 1,
            snapshots: 2,
            ..Forgotten::default()
        };
        let two = Forgotten {
            snapshots: 3,
            curves: 1,
            ..Forgotten::default()
        };
        assert!(Forgotten::default().is_empty());
        assert_eq!(
            one + two,
            Forgotten {
                research: 1,
                snapshots: 5,
                curves: 1,
                ..Forgotten::default()
            }
        );
    }
}
