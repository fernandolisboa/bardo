//! The voice of a highlight (#714, `docs/spec/highlights.md`, *Sound*):
//! cleaned of what is around it, or said in a narrator's voice, for everyone
//! or for one of the people heard.
//!
//! What a job makes is another voice file for the video's piece, as long as
//! the one it was cut with and with every word where it was
//! ([`bardo_media::voice`]), so neither the cut nor the captions change. The
//! one it was cut with stays, and so does each one made: going back, or
//! back again, sends nothing and costs nothing.
//!
//! ElevenLabs is sent what the cut plays and nothing else of the video, in
//! parts as long as it takes. Each answer is written beside the piece before
//! its cost is recorded, so a job that stops in between does not pay for it
//! again (ADR-0030).
//!
//! A dub (#718) is one more of these voices, in another language: what it
//! takes beside the others is in [`dubs`].

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use bardo_domain::{
    ApiKey, CostPurpose, DubOrder, Dubber, HighlightPiece, HighlightPieceRepository,
    HighlightVideo, Job, JobFailure, JobFailureKind, JobKind, Metered, NewVoice, Persona,
    PieceVoice, PieceVoiceId, ProfileId, Progress, ProjectFiles, ProjectId, Provider, ReadWord,
    RepositoryError, SecretStore, SourceRange, SyntheticReason, VideoProjectId, VoiceChangeRequest,
    VoiceChanger, VoiceChoice, VoiceIsolator, VoiceOrder, VoicePart, VoiceTreatment, dub_part,
    dubbed_words, joined, masks_said, voice_parts, voice_spans, with_margin,
};
use bardo_media::MediaEngine;
use bardo_media::voice::{self, VoiceSound};
use serde::{Deserialize, Serialize};

use crate::captures::{billed_seconds, planned, provider_failure};
use crate::costs::{BudgetConsent, CostBook, PaidCall, PlannedCall, SpendEstimate};
use crate::highlights::HighlightError;
use crate::jobs::work::Work;
use crate::jobs::{JobContext, JobHandler};
use crate::library::usable_in;
use crate::proxies::remove_media;
use crate::{Bardo, KeyState};

mod dubs;
#[cfg(test)]
pub(crate) mod testing;

/// Who cleans and changes voices.
pub(crate) const PROVIDER: Provider = Provider::ElevenLabs;
/// The longest sound sent to be cleaned at once: a quarter of the hour the
/// provider takes, and well under its 500 MB.
const CLEANED_AT_ONCE: Duration = Duration::from_secs(15 * 60);
/// The shortest sound sent: a word on its own goes with silence after it.
const SHORTEST_SENT: Duration = Duration::from_secs(5);
/// How much shorter than what was sent an answer may be, beside a fiftieth
/// of it.
const SHORT_BY: Duration = Duration::from_millis(500);

/// What a voice job makes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct VoicePayload {
    /// The video.
    project: String,
    /// Its piece when it was asked: another one says something else.
    piece: String,
    /// The voice it makes.
    voice: String,
    /// What was asked, as the voice keeps it.
    order: String,
    /// The stretches of the piece it is made of, in nanoseconds.
    ranges: Vec<(u64, u64)>,
    /// The voice made before that this one carries further, which it takes
    /// the place of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    further: Option<String>,
    /// The words the cut covers now, which a dub is made without: more than
    /// its order's when some were covered since.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    masked: Vec<String>,
}

fn unexpected(error: impl std::fmt::Display) -> JobFailure {
    JobFailure::unexpected(error.to_string())
}

fn nanos(at: Duration) -> u64 {
    u64::try_from(at.as_nanos()).unwrap_or(u64::MAX)
}

impl VoicePayload {
    fn of(job: &Job) -> Option<Self> {
        (job.kind() == JobKind::HighlightVoice)
            .then(|| serde_json::from_str(job.payload()).ok())
            .flatten()
    }

    fn ranges(&self) -> Vec<SourceRange> {
        self.ranges
            .iter()
            .map(|(start, end)| SourceRange {
                start: Duration::from_nanos(*start),
                end: Duration::from_nanos(*end),
            })
            .collect()
    }

    fn voice(&self) -> Option<PieceVoiceId> {
        uuid::Uuid::parse_str(&self.voice)
            .ok()
            .map(PieceVoiceId::from)
    }

    /// The same thing asked again.
    fn same(&self, other: &VoicePayload) -> bool {
        VoicePayload {
            voice: self.voice.clone(),
            ..other.clone()
        } == *self
    }
}

/// The parts `order` sends of what is said in `ranges`.
fn parts_of(order: &VoiceOrder, words: &[ReadWord], ranges: &[SourceRange]) -> Vec<VoicePart> {
    if order.dub.is_some() {
        return dub_part(ranges, words).into_iter().collect();
    }
    let longest = match order.treatment() {
        VoiceTreatment::Change => bardo_ai::elevenlabs::VOICE_CHANGER_MAX,
        _ => CLEANED_AT_ONCE,
    };
    voice_parts(&voice_spans(words, order.speaker, ranges), words, longest)
}

/// How long a part is as it is sent.
fn sent(part: &VoicePart) -> Duration {
    part.length().max(SHORTEST_SENT)
}

fn call(order: &VoiceOrder, sound: Duration) -> PlannedCall {
    let (purpose, model) = billed_as(order);
    planned(PROVIDER, purpose, model, sound)
}

fn billed_as(order: &VoiceOrder) -> (CostPurpose, &'static str) {
    match order.treatment() {
        VoiceTreatment::Change => (
            CostPurpose::VoiceChange,
            bardo_ai::elevenlabs::VOICE_CHANGER_MODEL,
        ),
        VoiceTreatment::Dub => (
            CostPurpose::Dubbing,
            bardo_ai::elevenlabs_dubbing::DUBBING_MODEL,
        ),
        _ => (
            CostPurpose::VoiceIsolation,
            bardo_ai::elevenlabs::ISOLATION_MODEL,
        ),
    }
}

/// The sound sent to make the voice `order` asks of `stretch` of a source,
/// before it is cut, and the calls that send it. Nobody knows who speaks in
/// the `unread` part of it: all of that is counted.
pub(crate) fn voice_calls_ahead(
    order: &VoiceOrder,
    words: &[ReadWord],
    (stretch, source_length): (SourceRange, Duration),
    unread: Duration,
) -> (Duration, Vec<PlannedCall>) {
    let range = match &order.dub {
        Some(_) => stretch,
        None => with_margin(stretch, source_length),
    };
    let mut sounds: Vec<Duration> = parts_of(order, words, &[range]).iter().map(sent).collect();
    if order.dub.is_some() {
        // One dub of all of it, where anything may be said.
        if sounds.is_empty() && !unread.is_zero() {
            sounds.push(stretch.length().max(SHORTEST_SENT));
        }
    } else if order.speaker.is_some() && !unread.is_zero() {
        sounds.push(unread);
    }
    (
        sounds.iter().sum(),
        sounds.into_iter().map(|sound| call(order, sound)).collect(),
    )
}

/// The names of what a job writes on its way.
fn part_audio(order: &VoiceOrder, file: &str, index: usize) -> String {
    let kind = match order.dub {
        Some(_) => "flac",
        None => "mp3",
    };
    format!("{}.part{:02}.{kind}", stem(file), index + 1)
}

fn part_record(file: &str, index: usize) -> String {
    format!("{}.part{:02}.json", stem(file), index + 1)
}

fn stem(file: &str) -> &str {
    file.rsplit_once('.').map_or(file, |(stem, _)| stem)
}

/// The model that made a part, written once its sound is.
#[derive(Serialize, Deserialize)]
struct PartRecord {
    model: String,
    /// What a dub says in it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    lines: Vec<dubs::SaidLine>,
}

/// Runs voice jobs.
pub(crate) struct VoiceHandler {
    pub(crate) owner: ProfileId,
    pub(crate) media: Arc<dyn MediaEngine>,
    pub(crate) files: Arc<dyn ProjectFiles>,
    pub(crate) pieces: Arc<dyn HighlightPieceRepository>,
    pub(crate) changer: Arc<dyn VoiceChanger>,
    pub(crate) isolator: Arc<dyn VoiceIsolator>,
    pub(crate) dubber: Arc<dyn Dubber>,
    pub(crate) secrets: Arc<dyn SecretStore>,
    pub(crate) costs: CostBook,
}

impl JobHandler for VoiceHandler {
    fn run(&self, payload: &str, cx: &mut JobContext) -> Result<(), JobFailure> {
        let payload: VoicePayload = serde_json::from_str(payload).map_err(unexpected)?;
        let project: VideoProjectId = uuid::Uuid::parse_str(&payload.project)
            .map_err(unexpected)?
            .into();
        let id = payload
            .voice()
            .ok_or_else(|| unexpected("a voice with no id"))?;
        let order = VoiceOrder::from_json(&payload.order)
            .ok_or_else(|| unexpected("the order of a voice does not read"))?;
        // The video is gone, or was cut anew: that is not what was asked.
        let Some(piece) = self
            .pieces
            .highlight_piece(project)
            .map_err(unexpected)?
            .filter(|piece| piece.id.to_string() == payload.piece)
        else {
            return Ok(());
        };
        let made = self.pieces.piece_voices(piece.id).map_err(unexpected)?;
        // Kept right before Bardo closed.
        if made.iter().any(|voice| voice.id == id) {
            self.clear_parts(&piece);
            return Ok(());
        }
        let further = made
            .into_iter()
            .find(|voice| Some(voice.id.to_string()) == payload.further);
        let ranges = payload.ranges();
        let parts = parts_of(&order, &piece.words, &ranges);
        if parts.is_empty() {
            return Ok(());
        }
        // What is sent is always what was filmed; it is laid over what the
        // voice has so far.
        let filmed = self.read(project, &piece.first_voice())?;
        let mut whole = match &further {
            Some(voice) => self.read(project, &voice.file)?,
            None => filmed.clone(),
        };
        let file = piece.voice_file(id);
        let filmed = match &order.dub {
            Some(_) => dubs::silenced(&filmed, &piece.words, piece.length, &payload.masked),
            None => filmed,
        };
        let mut model = String::new();
        let mut said = (further.iter())
            .flat_map(|voice| voice.said.clone())
            .collect::<Vec<_>>();
        for (index, part) in parts.iter().enumerate() {
            if cx.should_stop() {
                return Ok(());
            }
            let asked = asked(&filmed, part);
            let Some((answered, record)) =
                self.part(project, &order, (&file, index), &asked, cx)?
            else {
                return Ok(());
            };
            // An answer starts a little late, all of it by the same. A dub
            // is timed by its provider, and sounds like nothing sent.
            let late = match order.dub {
                Some(_) => 0,
                None => voice::delay(&asked.samples, &answered),
            };
            for (at, span) in part.places() {
                whole.lay(
                    &(span.start..span.end),
                    &answered,
                    voice::sample_at(at) + late,
                    order.treatment() == VoiceTreatment::Change,
                );
            }
            let lines: Vec<_> = record.lines.iter().map(Into::into).collect();
            said.extend(dubbed_words(&lines, part));
            model = record.model;
            let done = 900 * (index + 1) / parts.len();
            cx.save_checkpoint(
                format!("{} of {} parts", index + 1, parts.len()),
                Progress::from_permille(done as u16),
            )
            .map_err(unexpected)?;
        }
        self.media
            .write_voice(&whole, &self.files.path(project, &file))
            .map_err(|error| self.media_failure(project, &error))?;
        let mut covered = ranges;
        covered.extend(further.iter().flat_map(|voice| &voice.covered));
        said.sort_by_key(|word: &ReadWord| word.start);
        let voice = PieceVoice {
            id,
            piece: piece.id,
            project,
            order,
            file: file.clone(),
            model,
            covered: joined(&covered),
            said,
            made_at: SystemTime::now(),
        };
        let replaced = further.as_ref().map(|voice| voice.id);
        if !self
            .pieces
            .add_piece_voice(&voice, replaced)
            .map_err(unexpected)?
        {
            // Cut anew while it was made.
            let _ = self.files.remove(project, &file);
        } else if let Some(further) = &further {
            remove_media(self.files.as_ref(), project, &further.file);
        }
        self.clear_parts(&piece);
        tracing::info!(
            treatment = voice.order.treatment().code(),
            "made a voice for a highlight"
        );
        Ok(())
    }
}

/// `part` of the voice as it was filmed, as it is sent.
fn asked(filmed: &VoiceSound, part: &VoicePart) -> VoiceSound {
    let stretches: Vec<Vec<i16>> = part
        .spans
        .iter()
        .map(|span| filmed.mono(&(span.start..span.end)))
        .collect();
    voice::part(&stretches, part.gap, SHORTEST_SENT)
}

impl VoiceHandler {
    fn media_failure(&self, project: VideoProjectId, error: &impl ToString) -> JobFailure {
        // Where the user keeps their videos stays out of what is kept.
        let folder = self.files.path(project, "");
        let mut words = error.to_string();
        if !folder.as_os_str().is_empty() {
            words = words.replace(&*folder.to_string_lossy(), "the video's folder/");
        }
        JobFailure::new(JobFailureKind::Media, words)
    }

    fn read(&self, project: VideoProjectId, file: &str) -> Result<VoiceSound, JobFailure> {
        if !self.files.exists(project, file) {
            return Err(JobFailure::new(
                JobFailureKind::Files,
                "the voice of the video is not in its folder",
            ));
        }
        self.media
            .read_voice(&self.files.path(project, file))
            .map_err(|error| self.media_failure(project, &error))
    }

    /// Part `index` in the new voice, and the model that made it: what an
    /// earlier run paid for, else asked for now. `None` when the job was
    /// stopped while it was made.
    fn part(
        &self,
        project: VideoProjectId,
        order: &VoiceOrder,
        (file, index): (&str, usize),
        asked: &VoiceSound,
        cx: &JobContext,
    ) -> Result<Option<(Vec<i16>, PartRecord)>, JobFailure> {
        let (audio, record) = (part_audio(order, file, index), part_record(file, index));
        let kept = self
            .files
            .read(project, &record)
            .ok()
            .and_then(|record| serde_json::from_slice::<PartRecord>(&record).ok())
            .filter(|_| self.files.exists(project, &audio));
        let made = match kept {
            Some(record) => record,
            None if order.dub.is_some() => {
                match self.dub(project, order, (file, index), asked, cx)? {
                    Some(record) => record,
                    None => return Ok(None),
                }
            }
            None => self.send(project, order, (&audio, &record), asked, cx)?,
        };
        let answered = self.read(project, &audio).map(|sound| {
            let whole = Duration::ZERO..sound.duration();
            sound.mono(&whole)
        });
        let long = asked.duration();
        match answered {
            Ok(answered) if voice::length_of(answered.len()) + SHORT_BY + long / 50 >= long => {
                Ok(Some((answered, made)))
            }
            unusable => {
                // Asked again, it is sent again: this one is no use.
                for file in [&audio, &record] {
                    let _ = self.files.remove(project, file);
                }
                Err(JobFailure::new(
                    JobFailureKind::UnexpectedAnswer,
                    match unusable {
                        Ok(answered) => format!(
                            "ElevenLabs: {} ms came back of {} ms sent",
                            voice::length_of(answered.len()).as_millis(),
                            long.as_millis()
                        ),
                        Err(failure) => {
                            format!("ElevenLabs: the audio is not usable ({})", failure.detail)
                        }
                    },
                ))
            }
        }
    }

    fn key(&self) -> Result<ApiKey, JobFailure> {
        self.secrets
            .get(self.owner, PROVIDER)
            .map_err(|error| unexpected(format!("could not read the key: {error}")))?
            .ok_or_else(|| {
                JobFailure::new(JobFailureKind::MissingKey, "no ElevenLabs key is saved")
            })
    }

    fn send(
        &self,
        project: VideoProjectId,
        order: &VoiceOrder,
        (audio, record): (&str, &str),
        asked: &VoiceSound,
        cx: &JobContext,
    ) -> Result<PartRecord, JobFailure> {
        let key = self.key()?;
        let wav = asked.wav();
        let request = VoiceChangeRequest {
            audio: &wav,
            // Nothing of the video is in the name it is sent under.
            file_name: "voice.wav",
        };
        let planned = call(order, asked.duration());
        let answer = {
            let _paying = self.costs.paying_for_project(cx.id(), &planned, project)?;
            match &order.change {
                Some(new) => self.changer.change(&key, &new.voice, new.presets, &request),
                None => self.isolator.isolate(&key, &request),
            }
            .map_err(|failure| {
                self.costs
                    .record_failed_for_project(&failure, &planned, Some(cx.id()), project);
                provider_failure(PROVIDER, failure)
            })?
        };
        let made = PartRecord {
            model: answer.model.clone(),
            lines: Vec::new(),
        };
        let kept = self
            .files
            .write(project, audio, &answer.audio)
            .and_then(|()| {
                let said = serde_json::to_vec(&made).expect("a record becomes JSON");
                self.files.write(project, record, &said)
            });
        self.costs.record_for_project(
            PaidCall {
                provider: PROVIDER,
                model: &answer.model,
                purpose: billed_as(order).0,
                usage: Metered::audio_seconds(billed_seconds(asked.duration())),
                job: Some(cx.id()),
                reported: None,
            },
            project,
        );
        kept.map_err(unexpected)?;
        Ok(made)
    }

    /// Removes the parts kept of any voice of the piece: one job at a time
    /// makes them, and it is over.
    fn clear_parts(&self, piece: &HighlightPiece) {
        let of_piece = format!("{}-voice-", stem(&piece.picture));
        let mut names = self.files.list(piece.project).unwrap_or_default();
        names.retain(|name| name.starts_with(&of_piece) && name.contains(".part"));
        self.forget_orders(piece.project, &names);
        for name in names {
            let _ = self.files.remove(piece.project, &name);
        }
    }
}

/// A voice the highlight can play.
#[derive(Debug, Clone, PartialEq)]
pub struct MadeVoice {
    /// `None` for the one it was filmed with.
    pub id: Option<PieceVoiceId>,
    pub order: Option<VoiceOrder>,
    pub in_use: bool,
}

/// One of the people heard in a highlight.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Speaker {
    pub number: u32,
    /// As the user named them in the source's reading.
    pub name: Option<String>,
}

/// The voice of a highlight, for its stage.
#[derive(Debug, Clone, PartialEq)]
pub struct HighlightVoice {
    /// The project whose narrators can lend a voice, and whose keys pay.
    pub project: Option<ProjectId>,
    /// What the voice in use was asked as, to start another choice from.
    pub choice: VoiceChoice,
    /// The one it was filmed with first, then each one made.
    pub voices: Vec<MadeVoice>,
    /// Who is heard in it.
    pub people: Vec<Speaker>,
    /// How much of the cut the voice in use lacks: it was lengthened, or
    /// something left out was put back.
    pub missing: Duration,
    /// Words covered since the dub in use was made, which it still says.
    pub uncovered: Vec<String>,
    /// Its latest voice job, while it is at work or did not end well.
    pub job: Option<Job>,
    /// What that job makes.
    pub asked: Option<VoiceOrder>,
    /// The choice that asks for it again, once it stopped or failed.
    pub again: Option<VoiceChoice>,
}

impl HighlightVoice {
    pub fn in_use(&self) -> Option<&MadeVoice> {
        self.voices.iter().find(|voice| voice.in_use)
    }
}

/// What a voice takes, before anything is sent.
#[derive(Debug, Clone, PartialEq)]
pub struct VoicePlan {
    /// The highlight has it already.
    pub in_use: bool,
    /// The sound that is sent; zero when the voice is there already.
    pub sound: Duration,
    pub estimate: SpendEstimate,
    pub missing_key: bool,
}

/// What it takes for a piece to play a voice.
enum Way {
    /// It is there.
    Made(Box<PieceVoice>),
    Make {
        payload: Box<VoicePayload>,
        calls: Vec<PlannedCall>,
        sound: Duration,
    },
}

/// The voice the piece plays, when it is one that was made.
fn playing<'a>(piece: &HighlightPiece, voices: &'a [PieceVoice]) -> Option<&'a PieceVoice> {
    voices.iter().find(|voice| voice.file == piece.voice)
}

impl Bardo {
    /// The narrators a voice of `project` can be changed into: those with a
    /// voice the provider still has.
    pub fn voice_narrators(
        &self,
        project: Option<ProjectId>,
    ) -> Result<Vec<Persona>, HighlightError> {
        Ok(self
            .personas
            .list(self.profile.id)?
            .into_iter()
            .filter(|persona| {
                usable_in(persona.owner_project, project)
                    && persona.voice_flag.is_none()
                    && persona.details.voice().provider() == PROVIDER
            })
            .collect())
    }

    /// The same for one highlight's video.
    pub fn highlight_narrators(
        &self,
        video: VideoProjectId,
    ) -> Result<Vec<Persona>, HighlightError> {
        self.voice_narrators(self.payer_of(video)?)
    }

    /// What `choice` asks for, with the narrator's voice as it is now;
    /// `None` leaves the voice as it was filmed.
    pub(crate) fn voice_order(
        &self,
        choice: &VoiceChoice,
        project: Option<ProjectId>,
    ) -> Result<Option<VoiceOrder>, HighlightError> {
        let change = match choice.treatment {
            VoiceTreatment::AsFilmed => return Ok(None),
            VoiceTreatment::Clean | VoiceTreatment::Dub => None,
            VoiceTreatment::Change => {
                let narrator = self
                    .voice_narrators(project)?
                    .into_iter()
                    .find(|persona| Some(persona.id) == choice.narrator)
                    .ok_or(HighlightError::NoNarrator)?;
                Some(NewVoice {
                    narrator: narrator.details.name().to_owned(),
                    voice: narrator.details.voice().clone(),
                    presets: narrator.details.presets(),
                })
            }
        };
        let order = VoiceOrder {
            change,
            // A dub is of everyone.
            speaker: choice.speaker.filter(|_| choice.dub().is_none()),
            dub: choice.dub().map(|language| DubOrder {
                language,
                masked: Vec::new(),
            }),
        };
        // As it is stored, so the two compare equal.
        Ok(VoiceOrder::from_json(&order.to_json()))
    }

    /// The choice that asks for `order`, with no narrator when the one who
    /// lent the voice is gone.
    fn choice_of(
        &self,
        order: &VoiceOrder,
        project: Option<ProjectId>,
    ) -> Result<VoiceChoice, HighlightError> {
        let narrator = match &order.change {
            Some(new) => self
                .voice_narrators(project)?
                .into_iter()
                .find(|persona| {
                    *persona.details.voice() == new.voice && persona.details.name() == new.narrator
                })
                .map(|persona| persona.id),
            None => None,
        };
        Ok(VoiceChoice {
            treatment: order.treatment(),
            narrator,
            speaker: order.speaker,
            language: (order.dub.as_ref()).map_or_else(Default::default, |dub| dub.language),
        })
    }

    fn voice_job(&self, video: VideoProjectId) -> Option<(Job, VoicePayload)> {
        let project = video.to_string();
        self.jobs().into_iter().rev().find_map(|job| {
            VoicePayload::of(&job)
                .filter(|payload| payload.project == project)
                .map(|payload| (job, payload))
        })
    }

    /// The highlight's latest voice job.
    pub fn highlight_voice_job(&self, video: VideoProjectId) -> Option<Job> {
        self.voice_job(video).map(|(job, _)| job)
    }

    /// The stretches of its piece the highlight plays now.
    pub(crate) fn played(
        &self,
        piece: &HighlightPiece,
    ) -> Result<Vec<SourceRange>, HighlightError> {
        let view = self
            .editor_view(piece.project)
            .map_err(|_| HighlightError::NotFound)?;
        Ok(view
            .timeline
            .map_or_else(|| vec![piece.stretch], |timeline| timeline.piece_played()))
    }

    /// The words said in its piece the highlight's cut covers now.
    fn covered_now(&self, piece: &HighlightPiece) -> Result<Vec<String>, HighlightError> {
        let view = self
            .editor_view(piece.project)
            .map_err(|_| HighlightError::NotFound)?;
        let masked = (view.timeline).and_then(|timeline| timeline.touches().masked.clone());
        Ok(masks_said(&piece.words, &masked.unwrap_or_default()))
    }

    /// `order` for the cut as it is now: a dub is made without the words
    /// that are covered in it.
    pub(crate) fn order_for(
        &self,
        piece: &HighlightPiece,
        mut order: VoiceOrder,
    ) -> Result<VoiceOrder, HighlightError> {
        if let Some(dub) = &mut order.dub {
            dub.masked = self.covered_now(piece)?;
        }
        Ok(order)
    }

    /// What `choice` asks of the highlight's voice as its cut is now.
    fn choice_for(
        &self,
        video: VideoProjectId,
        choice: &VoiceChoice,
    ) -> Result<Option<VoiceOrder>, HighlightError> {
        match self.voice_order(choice, self.payer_of(video)?)? {
            Some(order) => Ok(Some(self.order_for(&self.piece_of(video)?, order)?)),
            None => Ok(None),
        }
    }

    pub(crate) fn piece_of(&self, video: VideoProjectId) -> Result<HighlightPiece, HighlightError> {
        self.highlight_pieces
            .highlight_piece(video)?
            .filter(|piece| piece.owner == self.profile.id)
            .ok_or(HighlightError::NotFound)
    }

    /// The voice of a highlight that is cut; `None` before that.
    pub fn highlight_voice(
        &self,
        video: VideoProjectId,
    ) -> Result<Option<HighlightVoice>, HighlightError> {
        let Some(piece) = self.highlight_pieces.highlight_piece(video)? else {
            return Ok(None);
        };
        let made = self.highlight_pieces.piece_voices(piece.id)?;
        let missing = match playing(&piece, &made) {
            Some(voice) => voice
                .missing(&piece, &self.played(&piece)?)
                .iter()
                .map(SourceRange::length)
                .sum(),
            None => Duration::ZERO,
        };
        let uncovered = match playing(&piece, &made).and_then(|voice| voice.order.dub.as_ref()) {
            Some(dub) => {
                let mut now = self.covered_now(&piece)?;
                now.retain(|word| !dub.masked.contains(word));
                now
            }
            None => Vec::new(),
        };
        let filmed = MadeVoice {
            id: None,
            order: None,
            in_use: playing(&piece, &made).is_none(),
        };
        let voices = std::iter::once(filmed)
            .chain(made.iter().map(|voice| MadeVoice {
                id: Some(voice.id),
                order: Some(voice.order.clone()),
                in_use: voice.file == piece.voice,
            }))
            .collect();
        let mut numbers: Vec<u32> = Vec::new();
        for speaker in piece
            .words
            .iter()
            .filter(|word| word.start >= piece.stretch.start && word.start < piece.stretch.end)
            .filter_map(|word| word.speaker)
        {
            if !numbers.contains(&speaker) {
                numbers.push(speaker);
            }
        }
        let project = self.payer_of(video)?;
        let choice = match playing(&piece, &made) {
            Some(voice) => self.choice_of(&voice.order, project)?,
            None => VoiceChoice::default(),
        };
        let last = self
            .voice_job(video)
            .filter(|(job, _)| job.state() != bardo_domain::JobState::Done);
        let asked = (last.as_ref()).and_then(|(_, payload)| VoiceOrder::from_json(&payload.order));
        let again = match (&last, &asked) {
            (Some((job, _)), Some(order)) if !job.state().is_active() => {
                Some(self.choice_of(order, project)?)
            }
            _ => None,
        };
        Ok(Some(HighlightVoice {
            project,
            choice,
            voices,
            people: self.named(video, numbers)?,
            missing,
            uncovered,
            job: last.map(|(job, _)| job),
            asked,
            again,
        }))
    }

    /// Those people as the source's reading names them, while it is there.
    fn named(
        &self,
        video: VideoProjectId,
        numbers: Vec<u32>,
    ) -> Result<Vec<Speaker>, HighlightError> {
        let people = match self.source_of(video)? {
            Some(source) => self
                .reading_of(&source.file.fingerprint)?
                .people(source.stretch()),
            None => Vec::new(),
        };
        Ok(numbers
            .into_iter()
            .map(|number| Speaker {
                number,
                name: people
                    .iter()
                    .find(|person| person.number == number)
                    .and_then(|person| person.name.clone()),
            })
            .collect())
    }

    /// The people heard in the kept highlights of `source` that are no
    /// video yet, for a batch to choose one of.
    pub fn batch_people(
        &self,
        source: bardo_domain::SourceVideoId,
    ) -> Result<Vec<Speaker>, HighlightError> {
        let highlights = self.to_make(source)?;
        let source = self.own_source(source)?;
        let reading = self.reading_of(&source.file.fingerprint)?;
        let mut people: Vec<Speaker> = Vec::new();
        for highlight in highlights {
            for person in reading.people(highlight.stretch) {
                if !people.iter().any(|held| held.number == person.number) {
                    people.push(Speaker {
                        number: person.number,
                        name: person.name,
                    });
                }
            }
        }
        Ok(people)
    }

    fn way(&self, piece: &HighlightPiece, order: &VoiceOrder) -> Result<Way, HighlightError> {
        let played = self.played(piece)?;
        let further = self
            .highlight_pieces
            .piece_voices(piece.id)?
            .into_iter()
            .rev()
            .find(|voice| voice.order == *order);
        let ranges = match &further {
            Some(voice) => {
                let missing = joined(&voice.missing(piece, &played));
                if missing.is_empty() {
                    return Ok(Way::Made(Box::new(voice.clone())));
                }
                missing
            }
            None => joined(
                &played
                    .iter()
                    .map(|range| match order.dub {
                        Some(_) => *range,
                        None => with_margin(*range, piece.length),
                    })
                    .collect::<Vec<_>>(),
            ),
        };
        let parts = parts_of(order, &piece.words, &ranges);
        if parts.is_empty() {
            return Err(HighlightError::NotHeardThere);
        }
        Ok(Way::Make {
            payload: Box::new(VoicePayload {
                project: piece.project.to_string(),
                piece: piece.id.to_string(),
                voice: PieceVoiceId::new().to_string(),
                order: order.to_json(),
                ranges: ranges
                    .iter()
                    .map(|range| (nanos(range.start), nanos(range.end)))
                    .collect(),
                further: further.map(|voice| voice.id.to_string()),
                masked: match &order.dub {
                    Some(dub) => {
                        let mut masked = dub.masked.clone();
                        masked.extend(self.covered_now(piece)?);
                        masked.sort();
                        masked.dedup();
                        masked
                    }
                    None => Vec::new(),
                },
            }),
            sound: parts.iter().map(sent).sum(),
            calls: parts.iter().map(|part| call(order, sent(part))).collect(),
        })
    }

    fn plan_for(
        &self,
        video: VideoProjectId,
        order: Option<&VoiceOrder>,
    ) -> Result<VoicePlan, HighlightError> {
        let nothing = VoicePlan {
            in_use: self.order_in_use(video)?.as_ref() == order,
            sound: Duration::ZERO,
            estimate: SpendEstimate::default(),
            missing_key: false,
        };
        let Some(order) = order else {
            return Ok(nothing);
        };
        let piece = self.piece_of(video)?;
        Ok(match self.way(&piece, order)? {
            Way::Made(_) => nothing,
            Way::Make {
                payload,
                mut calls,
                mut sound,
            } => {
                // What a job that stopped was paid for is not sent again.
                if let Some((_, before)) = self.stopped_voice(video, &payload) {
                    let left = self.parts_left(&piece, order, &before);
                    sound = left.iter().map(sent).sum();
                    calls = left.iter().map(|part| call(order, sent(part))).collect();
                }
                VoicePlan {
                    in_use: nothing.in_use,
                    sound,
                    estimate: self.estimate_for(self.payer_of(video)?, &calls)?,
                    missing_key: self.key_state_for(self.payer_of(video)?, PROVIDER)
                        == KeyState::NotSet,
                }
            }
        })
    }

    /// What it takes to do `choice` to the highlight's voice. Sends nothing.
    pub fn voice_plan(
        &self,
        video: VideoProjectId,
        choice: &VoiceChoice,
    ) -> Result<VoicePlan, HighlightError> {
        self.plan_for(video, self.choice_for(video, choice)?.as_ref())
    }

    /// What the voice in use takes to have all of the cut.
    pub fn rest_of_voice_plan(&self, video: VideoProjectId) -> Result<VoicePlan, HighlightError> {
        self.plan_for(video, self.order_in_use(video)?.as_ref())
    }

    fn order_in_use(&self, video: VideoProjectId) -> Result<Option<VoiceOrder>, HighlightError> {
        let piece = self.piece_of(video)?;
        let made = self.highlight_pieces.piece_voices(piece.id)?;
        Ok(playing(&piece, &made).map(|voice| voice.order.clone()))
    }

    /// Does `choice` to the highlight's voice: at once and free when that
    /// voice was made before, else with a job. Past a budget or the video's
    /// cap it needs `consent`.
    pub fn treat_voice(
        &self,
        video: VideoProjectId,
        choice: &VoiceChoice,
        consent: BudgetConsent,
    ) -> Result<(), HighlightError> {
        match self.choice_for(video, choice)? {
            None => self.use_voice(video, None),
            Some(order) => {
                self.make_voice(video, &order, consent)?;
                if let Some(language) = choice.dub() {
                    self.captions_follow(video, language)?;
                }
                Ok(())
            }
        }
    }

    /// Makes what the voice in use lacks of the cut, and only that.
    pub fn finish_voice(
        &self,
        video: VideoProjectId,
        consent: BudgetConsent,
    ) -> Result<(), HighlightError> {
        match self.order_in_use(video)? {
            Some(order) => self.make_voice(video, &order, consent),
            None => Ok(()),
        }
    }

    pub(crate) fn make_voice(
        &self,
        video: VideoProjectId,
        order: &VoiceOrder,
        consent: BudgetConsent,
    ) -> Result<(), HighlightError> {
        if self.work_busy(&Work::Voice(video.to_string())) {
            return Err(HighlightError::VoiceBusy);
        }
        let piece = self.piece_of(video)?;
        let (payload, mut calls) = match self.way(&piece, order)? {
            Way::Made(voice) => return self.use_voice(video, Some(voice.id)),
            Way::Make { payload, calls, .. } => (payload, calls),
        };
        // One that stopped on the way has parts that are paid for.
        let stopped = self.stopped_voice(video, &payload);
        if let Some((job, before)) = &stopped {
            calls = self.voice_calls_of(&piece, order, before);
            if calls.is_empty() {
                return self.run_again(job);
            }
        }
        if self.key_state_for(self.payer_of(video)?, PROVIDER) == KeyState::NotSet {
            return Err(HighlightError::NoVoiceKey);
        }
        if let Err(estimate) = self.check_video_budget(video, &calls, consent)? {
            return Err(HighlightError::OverBudget(estimate));
        }
        match stopped {
            Some((job, _)) => self.run_again(&job),
            None => {
                let payload =
                    serde_json::to_string(&payload).expect("a voice's payload becomes JSON");
                self.jobs
                    .enqueue(Job::new(self.profile.id, JobKind::HighlightVoice, payload))
                    .map(drop)
                    .map_err(HighlightError::NotStarted)
            }
        }
    }

    /// The highlight's latest voice job, when it stopped on the way to what
    /// `payload` asks.
    fn stopped_voice(
        &self,
        video: VideoProjectId,
        payload: &VoicePayload,
    ) -> Option<(Job, VoicePayload)> {
        self.voice_job(video)
            .filter(|(job, before)| job.can_retry() && payload.same(before))
    }

    /// Queues a stopped job again; what it costs was agreed to.
    fn run_again(&self, job: &Job) -> Result<(), HighlightError> {
        self.retry_job_with(job.id(), BudgetConsent::Confirmed)
            .map_err(|error| HighlightError::NotStarted(RepositoryError(error.to_string().into())))
    }

    /// The parts of `payload` whose answers are not in the video's folder.
    fn parts_left(
        &self,
        piece: &HighlightPiece,
        order: &VoiceOrder,
        payload: &VoicePayload,
    ) -> Vec<VoicePart> {
        let Some(id) = payload.voice() else {
            return Vec::new();
        };
        let file = piece.voice_file(id);
        parts_of(order, &piece.words, &payload.ranges())
            .into_iter()
            .enumerate()
            .filter(|(index, _)| {
                let made = [part_audio(order, &file, *index), part_record(&file, *index)]
                    .iter()
                    .all(|name| self.files.exists(piece.project, name));
                !made && !dubs::is_ordered(self.files.as_ref(), piece.project, &file, *index)
            })
            .map(|(_, part)| part)
            .collect()
    }

    /// The calls that make them.
    fn voice_calls_of(
        &self,
        piece: &HighlightPiece,
        order: &VoiceOrder,
        payload: &VoicePayload,
    ) -> Vec<PlannedCall> {
        self.parts_left(piece, order, payload)
            .iter()
            .map(|part| call(order, sent(part)))
            .collect()
    }

    /// The paid calls a failed or cancelled voice job still has to make when
    /// it runs again, and the video they are for.
    pub(crate) fn voice_calls_left(&self, job: &Job) -> Option<(VideoProjectId, Vec<PlannedCall>)> {
        let payload = VoicePayload::of(job)?;
        let video: VideoProjectId = uuid::Uuid::parse_str(&payload.project).ok()?.into();
        let order = VoiceOrder::from_json(&payload.order)?;
        let piece = self
            .highlight_pieces
            .highlight_piece(video)
            .ok()
            .flatten()
            .filter(|piece| piece.id.to_string() == payload.piece);
        Some((
            video,
            piece.map_or_else(Vec::new, |piece| {
                self.voice_calls_of(&piece, &order, &payload)
            }),
        ))
    }

    /// Plays the voice `id` in the highlight, or the one it was filmed with:
    /// nothing is sent and no cut or caption changes. A render made with
    /// another one is out of date by itself.
    pub fn use_voice(
        &self,
        video: VideoProjectId,
        id: Option<PieceVoiceId>,
    ) -> Result<(), HighlightError> {
        let piece = self.piece_of(video)?;
        let file = match id {
            None => piece.first_voice(),
            Some(id) => self
                .highlight_pieces
                .piece_voices(piece.id)?
                .into_iter()
                .find(|voice| voice.id == id)
                .map(|voice| voice.file)
                .ok_or(HighlightError::NotFound)?,
        };
        if !self.files.exists(video, &file) {
            return Err(HighlightError::VoiceGone);
        }
        Ok(self.highlight_pieces.use_piece_voice(piece.id, &file)?)
    }

    /// Whether nothing is left to do of the voice `video` is made with: it
    /// asks for none, it is there, or whom it is for says nothing in it.
    pub(crate) fn voice_is_done(&self, video: &HighlightVideo) -> Result<bool, RepositoryError> {
        let Some(order) = &video.voice else {
            return Ok(true);
        };
        let Some(piece) = self.highlight_pieces.highlight_piece(video.project)? else {
            return Ok(false);
        };
        Ok(self
            .highlight_pieces
            .piece_voices(piece.id)?
            .iter()
            .any(|voice| match (&voice.order.dub, &order.dub) {
                // Whatever was covered since: that is another dub to ask for.
                (Some(made), Some(asked)) => made.language == asked.language,
                _ => voice.order == *order,
            })
            || parts_of(
                order,
                &piece.words,
                &[with_margin(piece.stretch, piece.length)],
            )
            .is_empty())
    }

    /// What makes the voice of the highlight synthetic, when it is not what
    /// its people said.
    pub(crate) fn synthetic_voice(
        &self,
        video: VideoProjectId,
    ) -> Result<Option<SyntheticReason>, RepositoryError> {
        let Some(piece) = self.highlight_pieces.highlight_piece(video)? else {
            return Ok(None);
        };
        let made = self.highlight_pieces.piece_voices(piece.id)?;
        Ok(
            playing(&piece, &made).and_then(|voice| match voice.order.treatment() {
                VoiceTreatment::Change => Some(SyntheticReason::ChangedVoice),
                VoiceTreatment::Dub => Some(SyntheticReason::Dub),
                VoiceTreatment::AsFilmed | VoiceTreatment::Clean => None,
            }),
        )
    }
}

#[cfg(test)]
mod tests;
