//! Boards of reference videos (#389, `docs/spec/learned-styles.md`,
//! ADR-0052): what the user can look at to remember a reference video,
//! made only when they tick *Make a board* while adding it.
//!
//! A **frame board** (a file) is up to [`MAX_BOARD_STILLS`] small stills
//! the media sidecar takes at the analysis's moments, kept as rows and
//! files of their own in the style's owner's `Boards` folder, outside the
//! media bin. A **moments board** (a YouTube link) is the moments as a
//! list, each a link rebuilt from the video's id and the time, opened by
//! the user's browser on their click; it holds no stills.
//!
//! A board is for the user's eyes only: no picker offers a still, and no
//! request to a model that draws, animates or performs reads one. Boards
//! move with *Make global* and are in backups; linked and independent
//! copies, item files and project packages leave them behind, and a
//! style that arrives without its board says so.

use std::time::{Duration, SystemTime};

use crate::ReferenceVideo;

uuid_id!(
    /// Identifies a still of a frame board.
    BoardStillId
);

/// The most stills one frame board holds.
pub const MAX_BOARD_STILLS: usize = 12;

/// The tallest a still is, in lines: small, to remember a moment by.
pub const BOARD_STILL_LINES: u32 = 360;

/// The largest a still's file may be.
pub const MAX_BOARD_STILL_BYTES: u64 = 200 * 1024;

/// One still of a frame board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardStill {
    pub id: BoardStillId,
    /// The moment it shows, from the video's start.
    pub at: Duration,
    /// Its file's name in the style's owner's `Boards` folder.
    pub file: String,
}

impl BoardStill {
    /// A still of the moment `at`, named after its id.
    pub fn new(at: Duration) -> Self {
        let id = BoardStillId::new();
        Self {
            id,
            at,
            file: format!("still-{id}.jpg"),
        }
    }
}

/// A board as kept: when it was made and its stills (none for a link,
/// or for a file no still could be taken from).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Board {
    pub made_at: SystemTime,
    pub stills: Vec<BoardStill>,
}

/// What a reference video's board is, as its style shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BoardState {
    /// *Make a board* was not ticked.
    NotAsked,
    /// Ticked; made once the video is analysed.
    Waiting,
    /// A frame board and its stills.
    Frames(Vec<BoardStill>),
    /// A frame board no still could be taken for.
    NoStills,
    /// A moments board: the times to open on YouTube.
    Moments(Vec<Duration>),
    /// Asked for, analysed, but the style arrived without it: a copy, an
    /// item file or a project package leaves boards behind.
    LeftBehind,
}

impl BoardState {
    /// The state of `video`'s board, given what is kept of it.
    pub fn of(video: &ReferenceVideo, kept: Option<&Board>) -> Self {
        if !video.board {
            return Self::NotAsked;
        }
        if !video.is_analysed() {
            // A board kept before an analysis that was then not saved
            // waits with the video.
            return Self::Waiting;
        }
        match kept {
            None => Self::LeftBehind,
            Some(_) if video.is_link() => Self::Moments(video.board_moments()),
            Some(board) if board.stills.is_empty() => Self::NoStills,
            Some(board) => Self::Frames(board.stills.clone()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Analysed, AnalysisLimit, Excerpt, LearnedStyleId, ReferenceInput, ReferenceVideoDraft,
        VideoAnalysis, YouTubeVideo,
    };
    use serde_json::json;

    fn secs(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    fn analysis(seconds: &[u64], excerpt: Excerpt) -> VideoAnalysis {
        let mut answer = json!({
            "script": "s", "pacing": "p", "music": "m", "narration": "n",
            "visual": "v", "themes": "t", "subject": "x", "names": [],
            "moments": seconds.iter().map(|s| json!({"second": s, "shows": "a shot"})).collect::<Vec<_>>(),
        });
        answer["music_share_percent"] = json!(20);
        VideoAnalysis::read(&answer.to_string(), excerpt).expect("an analysis")
    }

    fn file_video(board: bool, length: u64, start: u64) -> ReferenceVideo {
        let draft = ReferenceVideoDraft {
            input: ReferenceInput::File("C:/v/a.mp4".into()),
            label: String::new(),
            start: secs(start),
            confirmed: true,
            board,
        };
        ReferenceVideo::from_file(
            LearnedStyleId::new(),
            &draft,
            secs(length),
            AnalysisLimit::DEFAULT,
            SystemTime::UNIX_EPOCH,
        )
        .unwrap()
    }

    fn analysed(mut video: ReferenceVideo, seconds: &[u64]) -> ReferenceVideo {
        let analysis = analysis(seconds, video.excerpt);
        video.take_analysis(Analysed {
            at: SystemTime::UNIX_EPOCH,
            model: "m".into(),
            analysis,
        });
        video
    }

    fn made(stills: Vec<BoardStill>) -> Board {
        Board {
            made_at: SystemTime::UNIX_EPOCH,
            stills,
        }
    }

    #[test]
    fn a_board_is_made_only_when_ticked() {
        let video = analysed(file_video(false, 120, 0), &[5]);
        assert_eq!(BoardState::of(&video, None), BoardState::NotAsked);
        assert_eq!(
            BoardState::of(&video, Some(&made(vec![BoardStill::new(secs(5))]))),
            BoardState::NotAsked
        );
    }

    #[test]
    fn a_ticked_board_waits_for_the_analysis_then_shows_its_stills() {
        let video = file_video(true, 120, 0);
        assert_eq!(BoardState::of(&video, None), BoardState::Waiting);
        let video = analysed(video, &[5, 9]);
        let stills = vec![BoardStill::new(secs(5)), BoardStill::new(secs(9))];
        assert_eq!(
            BoardState::of(&video, Some(&made(stills.clone()))),
            BoardState::Frames(stills)
        );
        assert_eq!(
            BoardState::of(&video, Some(&made(Vec::new()))),
            BoardState::NoStills
        );
    }

    #[test]
    fn an_analysed_video_without_its_board_arrived_without_it() {
        let video = analysed(file_video(true, 120, 0), &[5]);
        assert_eq!(BoardState::of(&video, None), BoardState::LeftBehind);
    }

    #[test]
    fn a_link_board_is_its_moments() {
        let draft = ReferenceVideoDraft {
            input: ReferenceInput::Link(YouTubeVideo::from_id("dQw4w9WgXcQ").unwrap()),
            label: String::new(),
            start: secs(0),
            confirmed: false,
            board: true,
        };
        let video = ReferenceVideo::from_link(
            LearnedStyleId::new(),
            &draft,
            AnalysisLimit::DEFAULT,
            SystemTime::UNIX_EPOCH,
        )
        .unwrap();
        let video = analysed(video, &[42, 7]);
        assert_eq!(
            BoardState::of(&video, Some(&made(Vec::new()))),
            BoardState::Moments(vec![secs(7), secs(42)])
        );
    }

    #[test]
    fn board_moments_stay_in_the_excerpt_and_the_file() {
        // A 2-minute file from 0:30: its excerpt is the last 90 seconds,
        // and a moment is counted from the excerpt's start.
        let video = analysed(file_video(true, 120, 30), &[10, 30, 60, 90, 119]);
        assert_eq!(video.board_moments(), vec![secs(40), secs(60), secs(90)]);
    }

    #[test]
    fn a_still_is_named_after_its_id() {
        let still = BoardStill::new(secs(3));
        assert_eq!(still.file, format!("still-{}.jpg", still.id));
        assert_ne!(BoardStill::new(secs(3)).file, still.file);
    }
}
