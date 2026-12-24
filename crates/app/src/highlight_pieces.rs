//! Cutting a highlight's piece (#708, `docs/spec/highlights.md`, *The cut
//! of a highlight*): the stretch of the source its video plays, with
//! seconds to spare on each side, into the video's own folder, the voice in
//! a file beside it, and the words said in it on the piece's own clock.
//!
//! It takes the source's file and nothing else: no request leaves the
//! computer. It is as long as reading the stretch once, so a job runs it.
//! From then on the video needs neither the source nor its reading.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use bardo_domain::{
    HeardSound, HighlightId, HighlightPiece, HighlightPieceId, HighlightPieceRepository, ProfileId,
    ProjectFiles, ReadWord, RepositoryError, SourceRange, VideoCodec, VideoProjectId, in_piece,
    piece_range, words_in_piece,
};
use bardo_media::MediaEngine;
use bardo_media::ffmpeg::{MediaError, Monitor, PieceCut};

use crate::Bardo;
use crate::highlights::HighlightError;
use crate::proxies::remove_media;

/// How much of a highlight's end the piece may lack: a file's picture and
/// sound seldom end together, nor where it says it does.
const END_SLACK: Duration = Duration::from_millis(300);

/// What to cut for a video that is a highlight, and where it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PieceOrder {
    pub project: VideoProjectId,
    pub owner: ProfileId,
    /// The source's file, wherever the user keeps it.
    pub source: PathBuf,
    /// The file that was read: another one in its place is not cut.
    pub fingerprint: String,
    /// How long the source is.
    pub length: Duration,
    /// What the highlight is of it.
    pub stretch: SourceRange,
    /// The words read of the source, in its time.
    pub words: Vec<ReadWord>,
    /// Where the highlight's strongest sentence is said, in its time.
    pub strongest: Option<SourceRange>,
    /// The same of the others that carry it.
    pub strong: Vec<SourceRange>,
    /// Where laughter and the like were heard in it, in its time.
    pub sounds: Vec<SourceRange>,
}

/// Why a piece was not cut.
#[derive(Debug, thiserror::Error)]
pub enum PieceError {
    /// Told to stop: nothing went wrong.
    #[error("stopped")]
    Cancelled,
    #[error("the video file is not where it was, or cannot be opened")]
    FileAway,
    /// The stretch and the words are of the file that was read.
    #[error("the video file changed since it was added")]
    OtherFile,
    /// The file has less in it than it says: the highlight is not all there.
    #[error("the video file ends before the highlight does")]
    EndsBefore,
    /// The media tools failed. Their words name files, and where the
    /// user's are stays out of what is kept and logged.
    #[error("{0}")]
    Media(String),
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

impl PieceError {
    fn media(error: &MediaError, source: &Path, folder: Option<&Path>) -> PieceError {
        match error {
            MediaError::Cancelled => PieceError::Cancelled,
            MediaError::PastEnd => PieceError::EndsBefore,
            error => {
                let mut words = error.to_string();
                words = words.replace(&*source.to_string_lossy(), "the video file");
                if let Some(folder) = folder.filter(|folder| !folder.as_os_str().is_empty()) {
                    words = words.replace(&*folder.to_string_lossy(), "the video's folder");
                }
                PieceError::Media(words)
            }
        }
    }
}

/// Where each of `sounds` was heard.
pub(crate) fn sound_ranges(sounds: &[HeardSound]) -> Vec<SourceRange> {
    sounds
        .iter()
        .map(|sound| SourceRange {
            start: sound.start,
            end: sound.end,
        })
        .collect()
}

/// Cuts pieces, on a background job.
#[derive(Clone)]
pub struct PieceCutter {
    pub(crate) media: Arc<dyn MediaEngine>,
    pub(crate) files: Arc<dyn ProjectFiles>,
    pub(crate) pieces: Arc<dyn HighlightPieceRepository>,
}

impl PieceCutter {
    /// Cuts what `order` asks and keeps it as its video's piece, in place
    /// of the one it had, whose files go. A cut made on that one is left
    /// behind: the editor starts over on the new piece. Nothing is left of
    /// a piece that was stopped, or could not be kept. Of two cuts of one
    /// video at the same time, the one asked for first may be stopped by the
    /// other, which clears its files.
    pub fn cut(
        &self,
        order: &PieceOrder,
        monitor: &dyn Monitor,
    ) -> Result<HighlightPiece, PieceError> {
        match bardo_media::fingerprint(&order.source) {
            Ok(known) if known.code == order.fingerprint => {}
            Ok(_) => return Err(PieceError::OtherFile),
            Err(_) => return Err(PieceError::FileAway),
        }
        self.sweep(order.project)?;
        let id = HighlightPieceId::new();
        // The piece's id is in the names: another one never writes over
        // files a preview or a render is reading.
        let (picture, voice) = (format!("piece-{id}.mp4"), format!("piece-{id}.flac"));
        let made = self.take(order, &picture, &voice, monitor);
        let made = made.and_then(|cut| {
            let is_there = |file: &String| self.files.exists(order.project, file);
            if ![&picture, &voice].into_iter().all(is_there) {
                return Err(PieceError::Cancelled);
            }
            if cut.start + cut.length + END_SLACK < order.stretch.end {
                return Err(PieceError::EndsBefore);
            }
            let end = cut.start + cut.length;
            let held = |range: &SourceRange| range.start < end && range.end > cut.start;
            let piece = HighlightPiece {
                id,
                project: order.project,
                owner: order.owner,
                picture: picture.clone(),
                voice: voice.clone(),
                from: cut.start,
                length: cut.length,
                stretch: in_piece(order.stretch, cut.start, cut.length),
                words: words_in_piece(&order.words, cut.start, cut.length),
                strongest: order
                    .strongest
                    .filter(held)
                    .map(|said| in_piece(said, cut.start, cut.length)),
                strong: (order.strong.iter())
                    .filter(|said| held(said))
                    .map(|said| in_piece(*said, cut.start, cut.length))
                    .collect(),
                sounds: order
                    .sounds
                    .iter()
                    .filter(|sound| held(sound))
                    .map(|sound| in_piece(*sound, cut.start, cut.length))
                    .collect(),
                made_at: SystemTime::now(),
                dub: None,
            };
            let before = self.pieces.highlight_piece(order.project)?;
            let voices = match &before {
                Some(before) => self.pieces.piece_voices(before.id)?,
                None => Vec::new(),
            };
            self.pieces.save_highlight_piece(&piece)?;
            Ok((piece, before, voices))
        });
        match made {
            Ok((piece, before, voices)) => {
                if let Some(before) = before {
                    // The voices made for it say what it said.
                    let filmed = before.first_voice();
                    let made = voices.iter().map(|voice| &voice.file);
                    for file in [&before.picture, &filmed].into_iter().chain(made) {
                        remove_media(self.files.as_ref(), order.project, file);
                    }
                }
                Ok(piece)
            }
            Err(error) => {
                for file in [&picture, &voice] {
                    let _ = self.files.remove(order.project, file);
                }
                Err(error)
            }
        }
    }

    /// Removes the files of pieces the video no longer has: what a cut left
    /// when the app or the computer went down in the middle of it.
    fn sweep(&self, project: VideoProjectId) -> Result<(), RepositoryError> {
        let kept = self.pieces.highlight_piece(project)?;
        let names = self.files.list(project).unwrap_or_else(|error| {
            tracing::warn!(%error, "a video's folder could not be read");
            Vec::new()
        });
        for name in names {
            let of = ["proxy-", "peaks-"]
                .iter()
                .find_map(|made| name.strip_prefix(made))
                .unwrap_or(&name);
            // By the name without its ending: other files of the same piece
            // are its own too.
            let is_kept = kept.as_ref().is_some_and(|kept| {
                [&kept.picture, &kept.voice]
                    .into_iter()
                    .filter_map(|file| Path::new(file).file_stem()?.to_str())
                    .any(|stem| of.starts_with(stem))
            });
            if of.starts_with("piece-") && !is_kept {
                let _ = self.files.remove(project, &name);
            }
        }
        Ok(())
    }

    /// The two files, the picture encoded by the best encoder that works
    /// where it cannot be copied.
    fn take(
        &self,
        order: &PieceOrder,
        picture: &str,
        voice: &str,
        monitor: &dyn Monitor,
    ) -> Result<PieceCut, PieceError> {
        let range = piece_range(order.stretch, order.length);
        let picture = self.files.path(order.project, picture);
        let voice = self.files.path(order.project, voice);
        let failed = |error: MediaError| PieceError::media(&error, &order.source, picture.parent());
        let encoders = self.media.encoders().map_err(failed)?;
        let best = encoders.best(VideoCodec::H264).map_err(failed)?;
        let take = |encoder| {
            let taken = self.media.cut_piece(
                &order.source,
                (range.start, range.end - range.start),
                encoder,
                &picture,
                &voice,
                monitor,
            );
            taken.map_err(failed)
        };
        match take(best) {
            // Another encoder changes neither.
            Err(error @ (PieceError::Cancelled | PieceError::EndsBefore)) => Err(error),
            Err(error) if best.is_hardware() => {
                tracing::warn!(%error, encoder = best.name(), "a piece's encoder failed");
                take(encoders.software(VideoCodec::H264).map_err(failed)?)
            }
            taken => taken,
        }
    }
}

impl Bardo {
    /// What cuts pieces, for a background job.
    pub fn piece_cutter(&self) -> PieceCutter {
        PieceCutter {
            media: Arc::clone(&self.media),
            files: Arc::clone(&self.files),
            pieces: Arc::clone(&self.highlight_pieces),
        }
    }

    /// What to cut for the video `project` to be `highlight`: its stretch
    /// as it is now, with every word read around it. A highlight marked
    /// where nothing was read comes without words, and its cut without
    /// captions.
    pub fn piece_order(
        &self,
        highlight: HighlightId,
        project: VideoProjectId,
    ) -> Result<PieceOrder, HighlightError> {
        let (highlight, source) = self.own_highlight(highlight)?;
        let (text, _) = self.whole_reading(&source)?;
        Ok(PieceOrder {
            project,
            owner: self.profile.id,
            source: source.file.path.ok_or(HighlightError::FileMissing)?,
            fingerprint: source.file.fingerprint,
            length: source.file.facts.length,
            stretch: highlight.stretch,
            words: text.words,
            strongest: highlight.strongest(),
            strong: highlight.strong(),
            sounds: sound_ranges(&text.sounds),
        })
    }
}

#[cfg(test)]
mod tests;
