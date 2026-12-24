//! Having a highlight dubbed (#718, `docs/spec/highlights.md`,
//! *Languages*). A dub is ordered, waited for and fetched: what was ordered
//! is written beside the piece before it is sent, with a reference the
//! provider keeps, so whatever stops the job in between, the next run finds
//! the dub that is paid for and waits for that one.

use super::*;

use bardo_domain::{CostRecordId, DubHandle, DubRequest, DubStanding, DubbedLine};

/// How often in a row a dub may fail to be looked at before the job fails:
/// it is still being made, and the job goes on from there when it is asked
/// for again.
const MOST_HICCUPS: u32 = 5;
/// How long a dub is waited for: many times what the longest highlight
/// takes.
const LONGEST_WAIT: Duration = Duration::from_secs(60 * 60);
/// How many times an order whose answer was lost is looked for: the
/// provider may list it a moment late.
const FINDS: u32 = 3;

/// A dub that was ordered, or is about to be.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Ordered {
    reference: String,
    /// Its record in Costs.
    cost: String,
    /// The sound sent, in seconds.
    seconds: u64,
    /// The provider's, once it said it took the order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    project: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    language: Option<String>,
}

impl Ordered {
    fn new(seconds: u64) -> Self {
        Self {
            reference: uuid::Uuid::new_v4().to_string(),
            cost: CostRecordId::new().to_string(),
            seconds,
            project: None,
            language: None,
        }
    }

    fn handle(&self) -> Option<DubHandle> {
        Some(DubHandle {
            project: self.project.clone()?,
            language: self.language.clone(),
        })
    }

    fn taken(&mut self, dub: DubHandle) {
        self.project = Some(dub.project);
        self.language = dub.language;
    }

    fn cost(&self) -> Option<CostRecordId> {
        let id = uuid::Uuid::parse_str(&self.cost).ok()?;
        Some(CostRecordId::from(id))
    }
}

/// A line of a dub as its part's record keeps it.
#[derive(Serialize, Deserialize)]
pub(super) struct SaidLine {
    text: String,
    from: u64,
    to: u64,
}

impl From<&DubbedLine> for SaidLine {
    fn from(line: &DubbedLine) -> Self {
        Self {
            text: line.text.clone(),
            from: nanos(line.start),
            to: nanos(line.end),
        }
    }
}

impl From<&SaidLine> for DubbedLine {
    fn from(line: &SaidLine) -> Self {
        Self {
            text: line.text.clone(),
            start: Duration::from_nanos(line.from),
            end: Duration::from_nanos(line.to),
        }
    }
}

/// The name an order is kept under.
fn part_order(file: &str, index: usize) -> String {
    format!("{}.part{:02}.order.json", stem(file), index + 1)
}

fn kept(files: &dyn ProjectFiles, video: VideoProjectId, name: &str) -> Option<Ordered> {
    serde_json::from_slice(&files.read(video, name).ok()?).ok()
}

/// Whether part `index` was ordered and taken: it is paid for, and only
/// waited for.
pub(super) fn is_ordered(
    files: &dyn ProjectFiles,
    video: VideoProjectId,
    file: &str,
    index: usize,
) -> bool {
    kept(files, video, &part_order(file, index)).is_some_and(|ordered| ordered.project.is_some())
}

/// `sound` without the covered words: a tone is laid over a video where a
/// word was, and a dub does not say it there.
pub(super) fn silenced(
    sound: &VoiceSound,
    words: &[ReadWord],
    length: Duration,
    masked: &[String],
) -> VoiceSound {
    let mut sound = sound.clone();
    let channels = sound.channels.max(1);
    for range in bardo_domain::covered(words, length, masked) {
        let at =
            |time| (voice::sample_at(time).max(0) as usize * channels).min(sound.samples.len());
        let (start, end) = (at(range.start), at(range.end));
        sound.samples[start..end].fill(0);
    }
    sound
}

impl VoiceHandler {
    fn keep_order(
        &self,
        video: VideoProjectId,
        name: &str,
        ordered: &Ordered,
    ) -> Result<(), JobFailure> {
        let json = serde_json::to_vec(ordered).expect("an order becomes JSON");
        self.files.write(video, name, &json).map_err(unexpected)
    }

    /// Has `asked` dubbed as part `index` of `file` and writes what came:
    /// the dub ordered before, if one was. `None` when the job was stopped
    /// on the way.
    pub(super) fn dub(
        &self,
        video: VideoProjectId,
        order: &VoiceOrder,
        (file, index): (&str, usize),
        asked: &VoiceSound,
        cx: &JobContext,
    ) -> Result<Option<PartRecord>, JobFailure> {
        let language = (order.dub.as_ref())
            .map(|dub| dub.language)
            .ok_or_else(|| unexpected("a dub into no language"))?;
        let key = self.key()?;
        let name = part_order(file, index);
        let mut ordered = kept(self.files.as_ref(), video, &name)
            .unwrap_or_else(|| Ordered::new(billed_seconds(asked.duration())));
        if ordered.project.is_none() {
            let known = self.files.exists(video, &name);
            if !self.order(
                video,
                language,
                (&name, &mut ordered, known),
                &key,
                asked,
                cx,
            )? {
                return Ok(None);
            }
        }
        let mut dub = ordered
            .handle()
            .ok_or_else(|| unexpected("a dub with no project"))?;
        let failed = |detail: String| {
            JobFailure::new(
                JobFailureKind::RequestFailed,
                format!("ElevenLabs: {detail}"),
            )
        };
        let (mut looks, mut hiccups) = (0, 0);
        let (mut waited, mut again) = (Duration::ZERO, false);
        loop {
            match self.dubber.look(&key, &dub) {
                Ok(DubStanding::Done) => break,
                Ok(DubStanding::Working) => hiccups = 0,
                Ok(DubStanding::Refused(detail)) => {
                    // Given back: asked for again, it is another order.
                    if let Some(cost) = ordered.cost() {
                        self.costs.take_back(cost);
                    }
                    let _ = self.files.remove(video, &name);
                    let _ = self.dubber.forget(&key, &dub);
                    return Err(failed(detail));
                }
                Ok(DubStanding::Failed { detail, again: may }) => {
                    if !may {
                        let _ = self.files.remove(video, &name);
                        return Err(failed(detail));
                    }
                    // Once in each run, for nothing.
                    if again {
                        return Err(failed(detail));
                    }
                    again = true;
                    dub = self
                        .dubber
                        .again(&key, &dub, language)
                        .map_err(|failure| provider_failure(PROVIDER, failure))?;
                    ordered.taken(dub.clone());
                    self.keep_order(video, &name, &ordered)?;
                }
                Err(failure) => {
                    let failure = provider_failure(PROVIDER, failure);
                    hiccups += 1;
                    if hiccups >= MOST_HICCUPS
                        || failure.kind != JobFailureKind::ProviderUnavailable
                    {
                        return Err(failure);
                    }
                }
            }
            if waited >= LONGEST_WAIT {
                return Err(JobFailure::new(
                    JobFailureKind::ProviderUnavailable,
                    "ElevenLabs: the dub is still being made",
                ));
            }
            let wait = self.dubber.wait(looks);
            if !cx.sleep(wait) {
                return Ok(None);
            }
            looks += 1;
            waited += wait;
        }
        let made = self
            .dubber
            .fetch(&key, &dub)
            .map_err(|failure| provider_failure(PROVIDER, failure))?;
        let record = PartRecord {
            model: made.model,
            lines: made.lines.iter().map(SaidLine::from).collect(),
        };
        let json = serde_json::to_vec(&record).expect("a record becomes JSON");
        self.files
            .write(video, &part_audio(order, file, index), &made.audio)
            .and_then(|()| self.files.write(video, &part_record(file, index), &json))
            .map_err(unexpected)?;
        // Nothing of the video stays with the provider longer than it takes.
        if let Err(failure) = self.dubber.forget(&key, &dub) {
            tracing::warn!("a dub was not removed from ElevenLabs: {}", failure.detail);
        }
        let _ = self.files.remove(video, &name);
        Ok(Some(record))
    }

    /// Orders the dub, or finds the one an earlier run ordered and never
    /// heard back about (`known`). False when the job was stopped first.
    fn order(
        &self,
        video: VideoProjectId,
        language: bardo_domain::ContentLanguage,
        (name, ordered, known): (&str, &mut Ordered, bool),
        key: &ApiKey,
        asked: &VoiceSound,
        cx: &JobContext,
    ) -> Result<bool, JobFailure> {
        if known {
            let found = self
                .dubber
                .find(key, &ordered.reference)
                .map_err(|failure| provider_failure(PROVIDER, failure))?;
            if let Some(dub) = found {
                ordered.taken(dub);
                self.keep_order(video, name, ordered)?;
                self.record_dub(video, ordered, cx);
                return Ok(true);
            }
            // The provider has none: nothing was billed.
            if let Some(cost) = ordered.cost() {
                self.costs.take_back(cost);
            }
        }
        if cx.should_stop() {
            return Ok(false);
        }
        *ordered = Ordered::new(billed_seconds(asked.duration()));
        self.keep_order(video, name, ordered)?;
        let wav = asked.wav();
        let request = DubRequest {
            audio: &wav,
            // Nothing of the video is in the name it is sent under.
            file_name: "voice.wav",
            language,
            reference: &ordered.reference,
        };
        let taken = match self.dubber.order(key, &request) {
            Err(failure) if failure.kind == bardo_domain::ProviderFailureKind::AnswerLost => {
                let mut found = None;
                for look in 0..FINDS {
                    if let Ok(Some(dub)) = self.dubber.find(key, &ordered.reference) {
                        found = Some(dub);
                        break;
                    }
                    if !cx.sleep(self.dubber.wait(look)) {
                        break;
                    }
                }
                found.ok_or(failure)
            }
            answer => answer,
        };
        match taken {
            Ok(dub) => {
                ordered.taken(dub);
                let kept = self.keep_order(video, name, ordered);
                self.record_dub(video, ordered, cx);
                kept.map(|()| true)
            }
            Err(failure) => {
                if failure.kind == bardo_domain::ProviderFailureKind::AnswerLost {
                    // It may have been taken: counted until it is known,
                    // which the next run asks first.
                    self.record_dub(video, ordered, cx);
                } else {
                    let _ = self.files.remove(video, name);
                }
                Err(provider_failure(PROVIDER, failure))
            }
        }
    }

    /// Counts the order from when it was taken, which is when it is billed;
    /// counting it again changes nothing.
    fn record_dub(&self, video: VideoProjectId, ordered: &Ordered, cx: &JobContext) {
        let Some(cost) = ordered.cost() else {
            return;
        };
        self.costs.record_request(
            cost,
            PaidCall {
                provider: PROVIDER,
                model: bardo_ai::elevenlabs_dubbing::DUBBING_MODEL,
                purpose: CostPurpose::Dubbing,
                usage: Metered::audio_seconds(ordered.seconds),
                job: Some(cx.id()),
                reported: None,
            },
            video,
        );
    }

    /// Removes from the provider the dubs of `names` nobody will fetch.
    pub(super) fn forget_orders(&self, video: VideoProjectId, names: &[String]) {
        let left: Vec<DubHandle> = names
            .iter()
            .filter(|name| name.ends_with(".order.json"))
            .filter_map(|name| kept(self.files.as_ref(), video, name)?.handle())
            .collect();
        if left.is_empty() {
            return;
        }
        if let Ok(key) = self.key() {
            for dub in left {
                let _ = self.dubber.forget(&key, &dub);
            }
        }
    }
}
