//! Scene code (docs/spec/custom-scenes.md § *Writing it* and *Shared with
//! 3D scenes*, ADR-0066): the text a model writes that a scene is made
//! from. The writing is one state machine over three ports that know
//! nothing of each other: a **maker** turns scene code into frames and a
//! clip ([`SceneMaker`]), the models are asked ([`SceneModels`]), and the
//! record is saved ([`WritingLog`]). Nothing here knows what a scene code
//! is written in: the filmer is the maker of custom scenes, Blender will
//! be the maker of 3D scenes.
//!
//! What the machine holds to, whatever the models answer: at most two
//! corrections and at most four answered calls, six when a checker apart
//! judges the frames; a call is written down before it is sent and never
//! sent again by itself; an answer is saved before anything is done with
//! it, so a writing stopped anywhere goes on from the last paid answer.

use std::fmt;
use std::time::Duration;

use serde::{Deserialize, Serialize};

mod estimate;
#[cfg(test)]
mod tests;

pub use estimate::{SizedCall, SizedCalls, WritingLeft, calls_left};

/// The most corrections of one writing: Bardo never pays a third time in
/// the hope of a better one.
pub const MAX_CORRECTIONS: u8 = 2;

/// Scene code as an answer brought it, and what its maker asks beside it
/// (a page's list of the numbers it shows), both as the model wrote them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SceneCode {
    pub text: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub beside: String,
}

/// A model that wrote or checked scene code, by its provider's and its
/// own code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeAuthor {
    pub provider: String,
    pub model: String,
}

/// A paid call of a writing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CodeCall {
    /// The writer writes the scene code.
    Write,
    /// The frames are checked: by the writer, or by a checker apart.
    Check,
    /// The writer corrects the scene code: after it was refused, could
    /// not be drawn or came as no answer, or after a checker apart found
    /// something.
    Correct,
}

/// What the free checks found on the frames of a scene code. Its
/// [`fmt::Display`] is for a model, in English.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum CodeFinding {
    /// Text outside the room captions and buttons leave.
    Outside { text: String },
    /// Text drawn over other text.
    TextOverText { text: String, other: String },
    /// Text too small to read on a phone, in pixels as seen.
    Small { text: String, pixels: u32 },
    /// Motion that ends in the last 0.3 s or after: when it ends.
    Late { motion: String, milliseconds: u64 },
    /// Endless motion on something that holds text.
    Endless { motion: String, text: String },
    /// Nothing on screen by 0.5 s.
    EmptyStart,
    /// Text drawn in a typeface that is not Bardo's.
    Typeface { family: String },
    /// A number on screen with no origin.
    NoOrigin { number: String },
    /// A frame that is nearly one colour: when it is.
    OneColour { milliseconds: u64 },
    /// The frames show the same picture: nothing moves.
    Still,
    /// More triangles than a scene should need.
    Heavy { triangles: u64 },
    /// It took this long to get ready to be drawn.
    Slow { seconds: u64 },
}

impl fmt::Display for CodeFinding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Outside { text } => write!(f, "text outside the room: \"{text}\""),
            Self::TextOverText { text, other } => {
                write!(f, "text over text: \"{text}\" and \"{other}\"")
            }
            Self::Small { text, pixels } => {
                write!(
                    f,
                    "text too small: \"{text}\" is {pixels} px high as seen; at least 34 px is needed"
                )
            }
            Self::Late {
                motion,
                milliseconds,
            } => write!(
                f,
                "the motion \"{motion}\" ends at {:.2} s, after everything should have settled",
                *milliseconds as f64 / 1000.0
            ),
            Self::Endless { motion, text } => write!(
                f,
                "the endless motion \"{motion}\" moves something that holds text: \"{text}\""
            ),
            Self::EmptyStart => f.write_str("nothing is on screen by 0.5 s"),
            Self::Typeface { family } => {
                write!(f, "text drawn in \"{family}\", which is not one of Bardo's")
            }
            Self::NoOrigin { number } => write!(
                f,
                "the number {number} on screen has no origin: it is not listed, or what it is \
                 said to come from does not hold it"
            ),
            Self::OneColour { milliseconds } => write!(
                f,
                "the frame at {:.2} s is nearly one colour: nothing is in view, or nothing is lit",
                *milliseconds as f64 / 1000.0
            ),
            Self::Still => f.write_str("the frames are the same picture: nothing moves"),
            Self::Heavy { triangles } => {
                write!(
                    f,
                    "it holds {triangles} triangles, over the limit it was given"
                )
            }
            Self::Slow { seconds } => {
                write!(f, "it took {seconds} s to build, which is far too long")
            }
        }
    }
}

/// Who says that a scene code is not right.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FaultSource {
    /// Bardo's reading refused it, or it could not be drawn.
    Refused,
    /// An answer that was not what was asked for.
    Answer,
    /// The model that checked the frames.
    Checked,
}

/// Something wrong with a scene code, in one sentence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeFault {
    pub source: FaultSource,
    pub text: String,
}

/// One frame of a scene code: when it is, from the scene's start, and its
/// picture as a JPEG.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeFrame {
    pub at: Duration,
    pub jpeg: Vec<u8>,
}

/// A scene code drawn: how it is shown to a model (as Bardo wrote it out
/// again), its frames, and what the free checks found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DrawnCode {
    pub shown: String,
    pub frames: Vec<CodeFrame>,
    pub findings: Vec<CodeFinding>,
}

/// Why a maker gave nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MakerFailure {
    /// The code is not allowed, too heavy, or fails by an error of its
    /// own: the code's fault, which costs a correction. `shown` is the
    /// code as a model may see it.
    Code { shown: String, reasons: Vec<String> },
    /// The maker cannot run (no browser that passes): not the code's
    /// fault, and it costs nothing.
    CannotRun(String),
    /// The job was told to stop.
    Stopped,
}

/// What turns scene code into pictures.
pub trait SceneMaker {
    /// The clip it makes.
    type Clip;

    /// Reads `code`, draws its frames and runs the free checks. `kept` is
    /// for a code read before (a change starts from it), whose words are
    /// held to its own map.
    fn draw(&mut self, code: &SceneCode, kept: bool) -> Result<DrawnCode, MakerFailure>;

    /// Makes the accepted code's clip.
    fn clip(&mut self, code: &SceneCode) -> Result<Self::Clip, MakerFailure>;
}

/// What a call is asked with.
#[derive(Debug, Clone, Copy)]
pub struct CodeRequest<'a> {
    pub call: CodeCall,
    /// The check is a checker's of its own: it only judges, and is not
    /// told who wrote the code.
    pub apart: bool,
    /// Both corrections are spent: the check is for the verdict alone.
    pub last: bool,
    pub subject: &'a str,
    /// What the user asked to change, for a writing that starts from a
    /// code.
    pub note: Option<&'a str>,
    /// The code as it stands, as a model may see it, and what its writer
    /// said beside it.
    pub code: Option<(&'a str, &'a str)>,
    pub frames: &'a [CodeFrame],
    /// What the free checks found on those frames.
    pub findings: &'a [CodeFinding],
    /// What a correction is asked for.
    pub faults: &'a [CodeFault],
}

/// What a model answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodeAnswer {
    /// A scene code, written or corrected.
    Code(SceneCode),
    /// It cannot be done, with the reason.
    Cannot(String),
    /// The frames are right.
    Right,
    /// What is wrong with the frames, one sentence each, with the
    /// corrected code when the writer checked.
    Wrong {
        faults: Vec<String>,
        code: Option<SceneCode>,
    },
    /// Nothing that reads as what was asked for.
    Malformed(String),
}

/// Why a call brought no answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AskFailed {
    /// Nothing was charged: no key, no credit, a budget, a model no
    /// longer offered, or a network that never took the request.
    NotAnswered(String),
    /// The answer was lost, or given up while the call was out: it may
    /// have been charged.
    Lost,
    /// The job was told to stop before the call was sent.
    Stopped,
}

/// The models of a writing.
pub trait SceneModels {
    /// Whether a checker apart from the writer checks the frames, as the
    /// choices in force now say.
    fn checks_apart(&self) -> bool;

    /// Whether the job was told to stop.
    fn should_stop(&self) -> bool;

    /// Sends one paid call and waits for its answer and who gave it.
    fn ask(&mut self, request: &CodeRequest<'_>) -> Result<(CodeAnswer, CodeAuthor), AskFailed>;
}

/// Where the writing record is kept.
pub trait WritingLog {
    fn save(&mut self, writing: &CodeWriting) -> Result<(), String>;
}

/// Why a writing stopped before its verdict.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "why", content = "detail")]
pub enum WritingStop {
    /// Cancelled, or cut between two calls.
    Interrupted,
    /// An answer was lost and may have been charged.
    AnswerLost,
    /// The model asked could not answer.
    NotAnswered(String),
    /// The maker could not run.
    MakerCannotRun(String),
}

/// A change of a scene that has a code already.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeChange {
    pub note: String,
    pub base: SceneCode,
}

/// What comes next in a writing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WritingStep {
    Write,
    Check,
    Correct,
    /// The code was accepted: its clip, which is free.
    Clip,
    /// It did not come out right: what is left to look at, for free.
    Over,
}

/// The writing record: everything a writing stopped anywhere goes on
/// from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeWriting {
    subject: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    change: Option<CodeChange>,
    /// The code as it stands: the last one that came.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    code: Option<SceneCode>,
    /// What the correction owed is asked for, or what was wrong at the
    /// end.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    faults: Vec<CodeFault>,
    /// What the free checks found on the code as it stands.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    findings: Vec<CodeFinding>,
    /// Why a model said that it cannot be done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cannot: Option<String>,
    next: WritingStep,
    #[serde(default)]
    corrections: u8,
    #[serde(default)]
    answered: u8,
    /// A call that was sent and whose answer is not here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sent: Option<CodeCall>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stopped: Option<WritingStop>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    writer: Option<CodeAuthor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    checker: Option<CodeAuthor>,
}

/// How a writing ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WritingEnd<C> {
    /// Accepted, with its clip.
    Right { code: SceneCode, clip: C },
    /// Still wrong after the corrections, or accepted and too slow to
    /// make a clip of. A code that was refused leaves only the reasons.
    NotRight(LeftCode),
    /// A model said that it cannot be done.
    Cannot { reason: String, left: LeftCode },
    /// Stopped before its verdict: the record goes on from here.
    Stopped(WritingStop),
}

/// What a writing that did not come out right leaves to look at.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LeftCode {
    /// The last code with its frames, when it could be drawn.
    pub code: Option<(SceneCode, Vec<CodeFrame>)>,
    pub faults: Vec<CodeFault>,
}

/// The record could not be saved: the writing goes no further, since what
/// it would do next could not be known after a stop.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("the writing could not be saved: {0}")]
pub struct NotSaved(pub String);

impl CodeWriting {
    /// A writing from the subject alone.
    pub fn new(subject: &str) -> Self {
        Self {
            subject: subject.to_owned(),
            change: None,
            code: None,
            faults: Vec::new(),
            findings: Vec::new(),
            cannot: None,
            next: WritingStep::Write,
            corrections: 0,
            answered: 0,
            sent: None,
            stopped: None,
            writer: None,
            checker: None,
        }
    }

    /// A writing that changes `change.base` as its note asks.
    pub fn changing(subject: &str, change: CodeChange) -> Self {
        Self {
            change: Some(change),
            ..Self::new(subject)
        }
    }

    pub fn subject(&self) -> &str {
        &self.subject
    }

    pub fn change(&self) -> Option<&CodeChange> {
        self.change.as_ref()
    }

    /// The code as it stands.
    pub fn code(&self) -> Option<&SceneCode> {
        self.code.as_ref()
    }

    pub fn findings(&self) -> &[CodeFinding] {
        &self.findings
    }

    pub fn corrections(&self) -> u8 {
        self.corrections
    }

    /// How many calls were answered, which is what the limit counts.
    pub fn answered(&self) -> u8 {
        self.answered
    }

    pub fn writer(&self) -> Option<&CodeAuthor> {
        self.writer.as_ref()
    }

    pub fn checker(&self) -> Option<&CodeAuthor> {
        self.checker.as_ref()
    }

    pub fn next(&self) -> WritingStep {
        self.next
    }

    /// Why it is not going on, read while no job runs it: a call with no
    /// answer was lost, whatever stopped the job.
    pub fn stop(&self) -> WritingStop {
        match (&self.sent, &self.stopped) {
            (Some(_), _) => WritingStop::AnswerLost,
            (None, Some(why)) => why.clone(),
            (None, None) => WritingStop::Interrupted,
        }
    }

    /// Whether going on sends again a call that may have been charged.
    pub fn lost_an_answer(&self) -> bool {
        self.stop() == WritingStop::AnswerLost
    }

    /// Whether a job cut short finds it as it left it, with nothing the
    /// user has to say first: no call is out and none was lost.
    pub fn goes_on_by_itself(&self) -> bool {
        self.sent.is_none()
            && self
                .stopped
                .as_ref()
                .is_none_or(|why| *why == WritingStop::Interrupted)
    }

    /// The user pressed *Go on*: what stopped it is behind.
    pub fn go_on(&mut self) {
        self.sent = None;
        self.stopped = None;
    }

    /// Runs the writing to its end, or to where it stops.
    pub fn run<M: SceneMaker>(
        &mut self,
        maker: &mut M,
        models: &mut impl SceneModels,
        log: &mut impl WritingLog,
    ) -> Result<WritingEnd<M::Clip>, NotSaved> {
        // A call that was out when the last job ended: never sent again
        // but by the user.
        if self.sent.is_some() {
            return self.stop_for(WritingStop::AnswerLost, log);
        }
        if let Some(why) = self.stopped.clone().filter(|_| !self.goes_on_by_itself()) {
            return Ok(WritingEnd::Stopped(why));
        }
        self.stopped = None;
        // The frames of the code as it stands (of the base, before the
        // first answer): never kept, since taking them again is free.
        let mut drawn: Option<DrawnCode> = None;
        loop {
            let call = match self.next {
                WritingStep::Clip => return self.make_clip(maker, log),
                WritingStep::Over => return self.over(maker, drawn, log),
                WritingStep::Write => CodeCall::Write,
                WritingStep::Check => CodeCall::Check,
                WritingStep::Correct => CodeCall::Correct,
            };
            if models.should_stop() {
                return self.stop_for(WritingStop::Interrupted, log);
            }
            if drawn.is_none() {
                match self.draw(maker, call) {
                    Ok(taken) => drawn = Some(taken),
                    Err(Undrawn::Refused(shown)) => {
                        // Never checked: a correction, or the end with only
                        // the reasons.
                        self.owe_a_correction();
                        if self.next == WritingStep::Over {
                            self.code = None;
                        }
                        log.save(self).map_err(NotSaved)?;
                        drawn = Some(shown);
                        continue;
                    }
                    Err(Undrawn::Stop(why)) => return self.stop_for(why, log),
                }
            }
            let shown = drawn.as_ref().expect("drawn above");
            let apart = models.checks_apart();
            self.sent = Some(call);
            log.save(self).map_err(NotSaved)?;
            let asked = models.ask(&self.request(call, apart, shown));
            let (answer, by) = match asked {
                Ok(answered) => answered,
                Err(AskFailed::NotAnswered(why)) => {
                    return self.stop_for(WritingStop::NotAnswered(why), log);
                }
                Err(AskFailed::Lost) => {
                    return self.stop_for(WritingStop::AnswerLost, log);
                }
                Err(AskFailed::Stopped) => {
                    return self.stop_for(WritingStop::Interrupted, log);
                }
            };
            match call {
                CodeCall::Check => self.checker = Some(by),
                CodeCall::Write | CodeCall::Correct => self.writer = Some(by),
            }
            if self.answer(call, apart, answer) {
                drawn = None;
            }
            // Saved before anything is done with it.
            log.save(self).map_err(NotSaved)?;
        }
    }

    /// The code as it stands drawn for `call`: nothing for a writing from
    /// the subject alone, and only as a model may see it for a correction
    /// of a code that was refused.
    fn draw<M: SceneMaker>(&mut self, maker: &mut M, call: CodeCall) -> Result<DrawnCode, Undrawn> {
        let (code, kept) = match (call, &self.change, &self.code) {
            (CodeCall::Write, Some(change), _) => (change.base.clone(), true),
            (_, _, Some(code)) => (code.clone(), false),
            // Written from the subject, or an answer that brought none.
            (_, _, None) => return Ok(DrawnCode::default()),
        };
        match maker.draw(&code, kept) {
            Ok(drawn) => {
                self.findings = match call {
                    CodeCall::Write => Vec::new(),
                    _ => drawn.findings.clone(),
                };
                Ok(drawn)
            }
            Err(MakerFailure::Code { shown, reasons }) => {
                self.findings = Vec::new();
                let refused = refusals(reasons);
                if call == CodeCall::Check {
                    self.faults = refused;
                    return Err(Undrawn::Refused(DrawnCode {
                        shown,
                        ..DrawnCode::default()
                    }));
                }
                // The writer is asked all the same, with the code and no
                // frames: a base that no longer draws, or a code whose
                // reasons are what the correction is for.
                if call == CodeCall::Correct
                    && !self
                        .faults
                        .iter()
                        .any(|fault| fault.source == FaultSource::Refused)
                {
                    self.faults.extend(refused);
                }
                Ok(DrawnCode {
                    shown,
                    ..DrawnCode::default()
                })
            }
            Err(MakerFailure::CannotRun(why)) => {
                Err(Undrawn::Stop(WritingStop::MakerCannotRun(why)))
            }
            Err(MakerFailure::Stopped) => Err(Undrawn::Stop(WritingStop::Interrupted)),
        }
    }

    fn request<'a>(&'a self, call: CodeCall, apart: bool, drawn: &'a DrawnCode) -> CodeRequest<'a> {
        let beside = match call {
            CodeCall::Write => self.change.as_ref().map(|change| &change.base),
            CodeCall::Check | CodeCall::Correct => self.code.as_ref(),
        };
        CodeRequest {
            call,
            apart: apart && call == CodeCall::Check,
            last: self.corrections >= MAX_CORRECTIONS,
            subject: &self.subject,
            note: self.change.as_ref().map(|change| change.note.as_str()),
            code: beside.map(|code| (drawn.shown.as_str(), code.beside.as_str())),
            frames: &drawn.frames,
            findings: &drawn.findings,
            faults: match call {
                CodeCall::Correct => &self.faults,
                CodeCall::Write | CodeCall::Check => &[],
            },
        }
    }

    /// Takes an answer in and says what comes next. Returns whether it
    /// brought a new code, whose frames have yet to be taken.
    fn answer(&mut self, call: CodeCall, apart: bool, answer: CodeAnswer) -> bool {
        self.sent = None;
        self.answered += 1;
        if call == CodeCall::Correct {
            self.corrections += 1;
        }
        match (call, answer) {
            (_, CodeAnswer::Cannot(reason)) => {
                self.cannot = Some(reason);
                self.next = WritingStep::Over;
            }
            (CodeCall::Write | CodeCall::Correct, CodeAnswer::Code(code)) => {
                self.take(code);
                return true;
            }
            (CodeCall::Write | CodeCall::Correct, other) => {
                // What the correction was asked for still stands.
                self.faults
                    .retain(|fault| fault.source != FaultSource::Answer);
                self.faults
                    .push(not_as_asked(other, "the answer brought no scene code"));
                self.owe_a_correction();
            }
            (CodeCall::Check, CodeAnswer::Right) => {
                self.faults = Vec::new();
                self.next = WritingStep::Clip;
            }
            (CodeCall::Check, CodeAnswer::Wrong { faults, code }) => {
                self.faults = faults
                    .into_iter()
                    .map(|text| CodeFault {
                        source: FaultSource::Checked,
                        text,
                    })
                    .collect();
                if !apart && self.corrections < MAX_CORRECTIONS {
                    // The writer's own check owed a corrected code: an
                    // answer without one spends that correction.
                    self.corrections += 1;
                    if let Some(code) = code {
                        self.take(code);
                        return true;
                    }
                }
                self.owe_a_correction();
            }
            (CodeCall::Check, other) => {
                self.faults = vec![not_as_asked(other, "the frame check gave no verdict")];
                // Nothing was learnt of the code: it is checked again, at
                // the price of a correction.
                match self.corrections < MAX_CORRECTIONS {
                    true => self.corrections += 1,
                    false => self.next = WritingStep::Over,
                }
            }
        }
        false
    }

    fn take(&mut self, code: SceneCode) {
        self.code = Some(code);
        self.findings = Vec::new();
        self.next = WritingStep::Check;
    }

    fn owe_a_correction(&mut self) {
        self.next = match self.corrections < MAX_CORRECTIONS {
            true => WritingStep::Correct,
            false => WritingStep::Over,
        };
    }

    /// What is left to look at: the last code with its frames, when it
    /// could be drawn, and what is wrong.
    fn over<M: SceneMaker>(
        &mut self,
        maker: &mut M,
        drawn: Option<DrawnCode>,
        log: &mut impl WritingLog,
    ) -> Result<WritingEnd<M::Clip>, NotSaved> {
        let code = match (self.code.clone(), drawn) {
            (None, _) => None,
            (Some(code), Some(drawn)) => Some((code, drawn.frames)),
            // Cut after the last answer: its frames are taken again.
            (Some(code), None) => match maker.draw(&code, false) {
                Ok(drawn) => Some((code, drawn.frames)),
                Err(MakerFailure::Code { .. }) => None,
                Err(MakerFailure::CannotRun(why)) => {
                    return self.stop_for(WritingStop::MakerCannotRun(why), log);
                }
                Err(MakerFailure::Stopped) => {
                    return self.stop_for(WritingStop::Interrupted, log);
                }
            },
        };
        let left = LeftCode {
            code: code.filter(|(_, frames)| !frames.is_empty()),
            faults: self.faults.clone(),
        };
        Ok(match self.cannot.clone() {
            Some(reason) => WritingEnd::Cannot { reason, left },
            None => WritingEnd::NotRight(left),
        })
    }

    fn make_clip<M: SceneMaker>(
        &mut self,
        maker: &mut M,
        log: &mut impl WritingLog,
    ) -> Result<WritingEnd<M::Clip>, NotSaved> {
        let code = self.code.clone().unwrap_or_default();
        match maker.clip(&code) {
            Ok(clip) => Ok(WritingEnd::Right { code, clip }),
            // Accepted, and too slow for this computer: over, with no
            // further call and only the reasons.
            Err(MakerFailure::Code { reasons, .. }) => {
                self.faults = refusals(reasons);
                self.code = None;
                self.next = WritingStep::Over;
                log.save(self).map_err(NotSaved)?;
                self.over(maker, None, log)
            }
            Err(MakerFailure::CannotRun(why)) => {
                self.stop_for(WritingStop::MakerCannotRun(why), log)
            }
            Err(MakerFailure::Stopped) => self.stop_for(WritingStop::Interrupted, log),
        }
    }

    fn stop_for<C>(
        &mut self,
        why: WritingStop,
        log: &mut impl WritingLog,
    ) -> Result<WritingEnd<C>, NotSaved> {
        self.sent = None;
        self.stopped = Some(why.clone());
        log.save(self).map_err(NotSaved)?;
        Ok(WritingEnd::Stopped(why))
    }
}

fn refusals(reasons: Vec<String>) -> Vec<CodeFault> {
    reasons
        .into_iter()
        .map(|text| CodeFault {
            source: FaultSource::Refused,
            text,
        })
        .collect()
}

fn not_as_asked(answer: CodeAnswer, otherwise: &str) -> CodeFault {
    CodeFault {
        source: FaultSource::Answer,
        text: match answer {
            CodeAnswer::Malformed(why) => why,
            _ => otherwise.to_owned(),
        },
    }
}

/// Why the code as it stands was not drawn.
enum Undrawn {
    /// It was refused: how it is shown to a model, with no frames.
    Refused(DrawnCode),
    Stop(WritingStop),
}
