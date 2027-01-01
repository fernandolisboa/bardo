//! The maker of written 3D scenes: has the user's Blender build a script
//! and draw three frames of it. Its clip is not drawn here: that takes
//! minutes, so it waits for the user, and what the writing leaves are the
//! frames the script was accepted on.

use std::collections::BTreeSet;
use std::time::Duration;

use bardo_domain::{
    CodeFinding, CodeFrame, CodeWriting, DrawnCode, GraphicsColours, JobFailure, JobFailureKind,
    MakerFailure, PageVersion, ProjectFiles, SCRIPT_CONTRACT, SceneCode, SceneMaker, SlotMap,
    THREE_D_FPS, VideoProjectId, drawn_frames,
};
use bardo_media::blender::{DrawError, Scene};
use bardo_media::ffmpeg::Monitor;
use bardo_media::three_d::written;

use super::maker::{CodeMaker, keep_frames};
use super::script::{ScriptFacts, cues_of};
use crate::BlenderRoom;
use crate::blender_room::Ready;

/// The longest side of a frame a model is shown.
const FRAME_SIDE: u32 = 1_024;
const SAMPLES: u32 = 16;
/// Where in the scene its frames are.
const AT: [f64; 3] = [0.1, 0.5, 0.9];

/// The frames of an accepted script, and what the free checks found.
pub(super) type Accepted = (Vec<CodeFrame>, Vec<CodeFinding>);

pub(super) struct ScriptMaker<'a> {
    pub room: &'a BlenderRoom,
    pub ready: &'a Ready,
    pub files: &'a dyn ProjectFiles,
    pub project: VideoProjectId,
    pub monitor: &'a dyn Monitor,
    pub facts: &'a ScriptFacts,
    pub colours: GraphicsColours,
    /// The map of the script a change starts from.
    pub base: Option<SlotMap>,
    /// What was drawn last: an accepted script is not drawn again.
    pub drawn: Option<(SceneCode, Accepted)>,
    /// Why the maker could not run, for the job.
    pub failure: Option<JobFailure>,
}

impl ScriptMaker<'_> {
    /// The words `code` waits for, out of those it was offered.
    fn slots(&self, code: &SceneCode, kept: bool) -> Result<SlotMap, String> {
        let cues = cues_of(&code.beside)?;
        let offered = match (&self.base, kept) {
            (Some(base), true) => {
                SlotMap::offered(&self.facts.words, Some(base)).of_page(&base.numbers())
            }
            _ => self.facts.offered.clone(),
        };
        let unknown: Vec<String> = (cues.difference(&offered.numbers()))
            .map(u32::to_string)
            .collect();
        match unknown.is_empty() {
            true => Ok(offered.of_page(&cues)),
            false => Err(format!(
                "`cues` lists {}, and the narration has no word of that number",
                unknown.join(", ")
            )),
        }
    }

    fn take(&mut self, code: &SceneCode, kept: bool) -> Result<Accepted, MakerFailure> {
        let refused = |reasons: Vec<String>| MakerFailure::Code {
            shown: shown(code),
            reasons,
        };
        if let Some(why) = written::refusal(&code.text) {
            return Err(refused(vec![why]));
        }
        let slots = self.slots(code, kept).map_err(|why| refused(vec![why]))?;
        let cues: Vec<(u32, f64)> = (slots.times(&self.facts.words).unwrap_or_default())
            .into_iter()
            .map(|(word, at)| (word, at.as_secs_f64()))
            .collect();
        let files = written::files(&code.text, &cues, &self.colours);
        let files: Vec<(&str, &[u8])> = (files.iter())
            .map(|(name, bytes)| (*name, bytes.as_slice()))
            .collect();
        let (width, height) = crate::three_d::size_of(self.facts.aspect);
        let longest = width.max(height);
        let size = (
            FRAME_SIDE * width / longest / 2 * 2,
            FRAME_SIDE * height / longest / 2 * 2,
        );
        let frames = drawn_frames(self.facts.length);
        let times = AT.map(|share| self.facts.length.mul_f64(share));
        let wanted = times.map(|at| frame_at(at).min(frames));
        let scene = Scene {
            script: written::SCRIPT,
            files: &files,
            size,
            frames,
            fps: THREE_D_FPS,
            samples: SAMPLES,
        };
        let stills = match self.room.stills(self.ready, &scene, &wanted, self.monitor) {
            Ok(stills) => stills,
            Err(DrawError::CannotBeDrawn(fault)) => {
                return Err(refused(vec![written::reason(&fault)]));
            }
            Err(error) => return Err(self.cannot_run(&error)),
        };
        let pictures: Vec<_> = stills.frames.iter().map(|still| &still.picture).collect();
        let mut findings = Vec::new();
        for (picture, at) in pictures.iter().zip(times) {
            if written::is_one_colour(picture) {
                let milliseconds = u64::try_from(at.as_millis()).unwrap_or(u64::MAX);
                findings.push(CodeFinding::OneColour { milliseconds });
            }
        }
        if (pictures.windows(2)).all(|two| written::are_the_same(two[0], two[1])) {
            findings.push(CodeFinding::Still);
        }
        let built = written::Built::of(&stills.told);
        if built.triangles > written::MANY_TRIANGLES {
            let triangles = built.triangles;
            findings.push(CodeFinding::Heavy { triangles });
        }
        if built.seconds > written::LONG_BUILD {
            let seconds = built.seconds;
            findings.push(CodeFinding::Slow { seconds });
        }
        let frames = (pictures.iter().zip(times))
            .map(|(picture, at)| {
                written::jpeg(picture)
                    .map(|jpeg| CodeFrame { at, jpeg })
                    .map_err(|error| self.cannot_run(&DrawError::from(error)))
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok((frames, findings))
    }

    fn cannot_run(&mut self, error: &DrawError) -> MakerFailure {
        match crate::three_d::failure_of(error) {
            None => MakerFailure::Stopped,
            Some(failure) => {
                self.failure = Some(failure);
                MakerFailure::CannotRun(error.to_string())
            }
        }
    }
}

/// The frame on screen `at` into the scene.
fn frame_at(at: Duration) -> u32 {
    (at.as_secs_f64() * f64::from(THREE_D_FPS)).round() as u32 + 1
}

/// `code` as a model may see it: no more of it than it may have.
fn shown(code: &SceneCode) -> String {
    code.text.chars().take(written::MAX_SCRIPT).collect()
}

impl SceneMaker for ScriptMaker<'_> {
    type Clip = Accepted;

    fn draw(&mut self, code: &SceneCode, kept: bool) -> Result<DrawnCode, MakerFailure> {
        let (frames, findings) = self.take(code, kept)?;
        self.drawn = Some((code.clone(), (frames.clone(), findings.clone())));
        Ok(DrawnCode {
            shown: shown(code),
            frames,
            findings,
        })
    }

    fn clip(&mut self, code: &SceneCode) -> Result<Self::Clip, MakerFailure> {
        match self.drawn.take() {
            Some((of, accepted)) if of == *code => Ok(accepted),
            _ => self.take(code, false),
        }
    }
}

impl CodeMaker for ScriptMaker<'_> {
    fn version(&self, writing: &CodeWriting, code: &SceneCode) -> PageVersion {
        PageVersion {
            page: code.text.clone(),
            contract: SCRIPT_CONTRACT,
            shape: self.facts.aspect.code().to_owned(),
            // It holds no text.
            faces: String::new(),
            language: String::new(),
            slots: self.slots(code, false).unwrap_or_else(|_| {
                // One that was refused for what it waits for: of that, what
                // there is.
                let cues: BTreeSet<u32> = cues_of(&code.beside).unwrap_or_default();
                self.facts.offered.of_page(&cues)
            }),
            numbers: Vec::new(),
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
        (frames, findings): Accepted,
    ) -> Result<PageVersion, JobFailure> {
        Ok(PageVersion {
            frames: keep_frames(self.files, self.project, "script", &frames)?,
            findings,
            ..version
        })
    }

    fn failure(&mut self) -> Option<JobFailure> {
        self.failure.take()
    }

    fn cannot_run_kind(&self) -> JobFailureKind {
        JobFailureKind::Blender
    }
}
