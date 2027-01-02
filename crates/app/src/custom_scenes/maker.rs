//! The maker of custom scenes: reads a page, has the browser draw its
//! frames and films its clip. It is the one place that knows both what a
//! page is and how a writing speaks of scene code
//! ([`bardo_domain::SceneMaker`]).

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use bardo_domain::{
    AttemptFrame, CodeFinding, CodeFrame, CodeWriting, DrawnCode, FilmedClip, FrameShape,
    GraphicsColours, JobFailure, JobFailureKind, MakerFailure, PAGE_CONTRACT, PageNumber,
    PageVersion, ProjectFiles, SceneCode, SceneMaker, SlotMap, VideoProjectId, no_origin,
    page_fingerprint,
};
use bardo_media::MediaEngine;
use bardo_media::ffmpeg::Monitor;
use bardo_media::filmer::read::{self, Page, Words};
use bardo_media::filmer::{FilmError, Filmed, Finding, Scene, check_times};

use super::contract::PageFacts;
use super::room::FilmRoom;

/// The longest side of a frame a model is shown.
const FRAME_SIDE: u32 = 1_024;

/// What filming needs besides the page.
#[derive(Clone, Copy)]
pub(super) struct Camera<'a> {
    pub room: &'a FilmRoom,
    pub media: &'a dyn MediaEngine,
    pub files: &'a dyn ProjectFiles,
    pub project: VideoProjectId,
    pub monitor: &'a dyn Monitor,
}

impl Camera<'_> {
    /// Films the whole of `scene` into a new file of the project and gives
    /// its name. A clip that fails leaves no file.
    pub(super) fn film(&self, scene: &Scene<'_>) -> Result<(String, Filmed), FilmError> {
        let file = format!("filmed-{}.mp4", uuid::Uuid::new_v4());
        let path = self.files.path(self.project, &file);
        let encoder = self.media.encoders()?.for_drawn_clips()?;
        let filmed = self.film_to(scene, &path, encoder);
        if filmed.is_err() {
            let _ = self.files.remove(self.project, &file);
        }
        Ok((file, filmed?))
    }

    fn film_to(
        &self,
        scene: &Scene<'_>,
        path: &Path,
        encoder: bardo_media::ffmpeg::VideoEncoder,
    ) -> Result<Filmed, FilmError> {
        self.room.clip(
            scene,
            &|| self.media.filmed_writer(path, encoder),
            self.monitor,
        )
    }
}

/// Why filming gave nothing, as a job says it.
pub(super) fn failure_of(error: &FilmError) -> JobFailure {
    let kind = match error {
        FilmError::CannotRun(_) => JobFailureKind::Browser,
        FilmError::Media(_) => JobFailureKind::Media,
        FilmError::CannotBeDrawn(_) | FilmError::NoTime(_) | FilmError::Cancelled => {
            JobFailureKind::Unexpected
        }
    };
    JobFailure::new(kind, error.to_string())
}

/// The filmer's findings as a writing keeps them.
pub(super) fn findings_of(found: &[Finding]) -> Vec<CodeFinding> {
    found
        .iter()
        .cloned()
        .map(|finding| match finding {
            Finding::Outside { text } => CodeFinding::Outside { text },
            Finding::TextOverText { text, other } => CodeFinding::TextOverText { text, other },
            Finding::Small { text, pixels } => CodeFinding::Small { text, pixels },
            Finding::Late {
                animation,
                milliseconds,
            } => CodeFinding::Late {
                motion: animation,
                milliseconds,
            },
            Finding::Endless { animation, text } => CodeFinding::Endless {
                motion: animation,
                text,
            },
            Finding::EmptyStart => CodeFinding::EmptyStart,
            Finding::Typeface { family } => CodeFinding::Typeface { family },
        })
        .collect()
}

/// The numbers a page `written_in` a language shows with no origin in the
/// `narration`, of the video's `language`, as findings.
pub(super) fn numbers_found(
    page: &Page,
    numbers: &[PageNumber],
    written_in: bardo_domain::ContentLanguage,
    narration: &str,
    language: bardo_domain::ContentLanguage,
    entries: &[bardo_domain::DossierEntry],
) -> Vec<CodeFinding> {
    no_origin(
        &page.texts(),
        numbers,
        written_in,
        narration,
        language,
        |id| {
            entries.iter().find(|entry| entry.id == id).map(|entry| {
                [Some(&entry.text), entry.when.as_ref()]
                    .into_iter()
                    .flatten()
                    .cloned()
                    .collect()
            })
        },
    )
    .into_iter()
    .map(|number| CodeFinding::NoOrigin { number })
    .collect()
}

/// A maker of scene code, and what it makes of an accepted one.
pub(super) trait CodeMaker: SceneMaker {
    /// The version `code` makes, with no clip and no frames yet.
    fn version(&self, writing: &CodeWriting, code: &SceneCode) -> PageVersion;

    /// `version` with what its clip gave. Its files are in the project.
    fn accepted(&self, version: PageVersion, clip: Self::Clip) -> Result<PageVersion, JobFailure>;

    /// Why it could not run, for the job.
    fn failure(&mut self) -> Option<JobFailure>;

    /// What a job says of a maker that cannot run.
    fn cannot_run_kind(&self) -> JobFailureKind;
}

/// Writes `frames` into new files of `project`. One that fails leaves none.
pub(super) fn keep_frames(
    files: &dyn ProjectFiles,
    project: VideoProjectId,
    what: &str,
    frames: &[CodeFrame],
) -> Result<Vec<AttemptFrame>, JobFailure> {
    let mut kept: Vec<AttemptFrame> = Vec::new();
    for frame in frames {
        let file = format!("{what}-{}.jpg", uuid::Uuid::new_v4());
        if let Err(error) = files.write(project, &file, &frame.jpeg) {
            for frame in kept {
                crate::proxies::remove_media(files, project, &frame.file);
            }
            return Err(JobFailure::new(JobFailureKind::Files, error.to_string()));
        }
        kept.push(AttemptFrame {
            file,
            at_ms: u64::try_from(frame.at.as_millis()).unwrap_or(u64::MAX),
        });
    }
    Ok(kept)
}

/// Makes the pages of one writing into frames and a clip.
pub(super) struct PageMaker<'a> {
    pub camera: Camera<'a>,
    pub facts: &'a PageFacts,
    pub colours: GraphicsColours,
    /// The map of the page a change starts from.
    pub base: Option<SlotMap>,
    /// Why the maker could not run, for the job.
    pub failure: Option<JobFailure>,
}

/// A page read, with its words' times.
struct ReadPage {
    page: Page,
    slots: SlotMap,
    times: BTreeMap<u32, Duration>,
}

impl PageMaker<'_> {
    /// Reads `code`: a page of this writing may read the variables it was
    /// offered, one kept before those of its map.
    fn read(&self, code: &SceneCode, kept: bool) -> Result<ReadPage, MakerFailure> {
        let map = match (&self.base, kept) {
            (Some(base), true) => {
                SlotMap::offered(&self.facts.words, Some(base)).of_page(&base.numbers())
            }
            _ => self.facts.offered.clone(),
        };
        let page = read::read(&code.text, Words::Slots(&map.numbers())).map_err(|refused| {
            MakerFailure::Code {
                shown: read::without_comments(&code.text, read::MAX_CHARACTERS),
                reasons: refused.iter().map(ToString::to_string).collect(),
            }
        })?;
        let slots = map.of_page(page.slots());
        let times = slots.times(&self.facts.words).unwrap_or_default();
        Ok(ReadPage { page, slots, times })
    }

    fn scene<'s>(&'s self, read: &'s ReadPage) -> Scene<'s> {
        Scene {
            page: &read.page,
            shape: FrameShape::from(self.facts.aspect),
            colours: &self.colours,
            words: &read.times,
            length: self.facts.length,
        }
    }

    fn failed(&mut self, error: &FilmError, shown: String) -> MakerFailure {
        match error {
            FilmError::Cancelled => MakerFailure::Stopped,
            FilmError::CannotBeDrawn(_) | FilmError::NoTime(_) => MakerFailure::Code {
                shown,
                reasons: vec![error.to_string()],
            },
            FilmError::CannotRun(_) | FilmError::Media(_) => {
                self.failure = Some(failure_of(error));
                MakerFailure::CannotRun(error.to_string())
            }
        }
    }

    /// The map of the page `code` holds, for the version made of it.
    fn slots_of(&self, code: &SceneCode) -> SlotMap {
        self.read(code, false)
            .map(|read| read.slots)
            .unwrap_or_default()
    }
}

impl SceneMaker for PageMaker<'_> {
    type Clip = (FilmedClip, Vec<CodeFinding>);

    fn draw(&mut self, code: &SceneCode, kept: bool) -> Result<DrawnCode, MakerFailure> {
        let read = self.read(code, kept)?;
        let shown = read.page.text();
        let times = check_times(self.facts.length);
        let taken =
            self.camera
                .room
                .stills(&self.scene(&read), &times, FRAME_SIDE, self.camera.monitor);
        let taken = match taken {
            Ok(taken) => taken,
            Err(error) => return Err(self.failed(&error, shown)),
        };
        let mut findings = findings_of(&taken.findings);
        findings.extend(numbers_found(
            &read.page,
            &PageNumber::read(&code.beside),
            self.facts.language,
            &self.facts.said.join(" "),
            self.facts.language,
            &self.facts.entries,
        ));
        Ok(DrawnCode {
            shown,
            frames: taken
                .stills
                .into_iter()
                .map(|still| CodeFrame {
                    at: still.at,
                    jpeg: still.jpeg,
                })
                .collect(),
            findings,
        })
    }

    fn clip(&mut self, code: &SceneCode) -> Result<Self::Clip, MakerFailure> {
        let read = self.read(code, false)?;
        let filmed = self.camera.film(&self.scene(&read));
        let (file, filmed) = match filmed {
            Ok(filmed) => filmed,
            Err(error) => return Err(self.failed(&error, read.page.text())),
        };
        let mut findings = findings_of(&filmed.findings);
        findings.extend(numbers_found(
            &read.page,
            &PageNumber::read(&code.beside),
            self.facts.language,
            &self.facts.said.join(" "),
            self.facts.language,
            &self.facts.entries,
        ));
        let fingerprint = page_fingerprint(
            &code.text,
            &self.colours,
            self.facts.aspect,
            &read.slots,
            &read.times,
            self.facts.length,
        );
        Ok((
            FilmedClip {
                file,
                fingerprint,
                length_ms: u64::try_from(self.facts.length.as_millis()).unwrap_or(u64::MAX),
                browser: filmed.browser,
            },
            findings,
        ))
    }
}

impl CodeMaker for PageMaker<'_> {
    fn version(&self, writing: &CodeWriting, code: &SceneCode) -> PageVersion {
        PageVersion {
            page: code.text.clone(),
            contract: PAGE_CONTRACT,
            shape: self.facts.aspect.code().to_owned(),
            faces: self.facts.faces.code().to_owned(),
            language: self.facts.language.code().to_owned(),
            slots: self.slots_of(code),
            numbers: PageNumber::read(&code.beside),
            writer: writing.writer().cloned(),
            checker: writing.checker().cloned(),
            corrections: writing.corrections(),
            findings: writing.findings().to_vec(),
            note: writing.change().map(|change| change.note.clone()),
            clip: None,
            not_filmed: None,
            made: None,
            frames: Vec::new(),
            from_outside: false,
        }
    }

    fn accepted(
        &self,
        version: PageVersion,
        (clip, findings): Self::Clip,
    ) -> Result<PageVersion, JobFailure> {
        Ok(PageVersion {
            clip: Some(clip),
            findings,
            ..version
        })
    }

    fn failure(&mut self) -> Option<JobFailure> {
        self.failure.take()
    }

    fn cannot_run_kind(&self) -> JobFailureKind {
        JobFailureKind::Browser
    }
}
