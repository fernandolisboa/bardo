//! What a job that asks Claude for text works on, so that two of them
//! never work on the same thing side by side.

use bardo_domain::{Job, JobId, JobKind, PartPlace};
use serde::Deserialize;

use super::Kept;
use crate::Bardo;

/// What a text job works on: one text of a project, the ideas of a
/// channel, the look of a persona, one take of a capture, the sheet of a
/// product or its ad angles for a channel. Two jobs with the same `Work`
/// would pay for the same thing and save over each other, so one is not
/// started, or queued again, while another is at work
/// ([`Bardo::work_busy`]).
///
/// The jobs that draw what such a text describes (a thumbnail's
/// background, a look, a performed take) share the work of their text:
/// its busy check is theirs too. Scenes have their own (`scenes_busy`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Work {
    /// The project's script: written, adapted again for a version, or an
    /// ad's checked against its brief's claims.
    Script(String),
    /// The versions made of the project for other channels.
    Versions(String),
    Chapters(String),
    Thumbnail(String),
    MusicPrompt(String),
    /// The project's post texts: written, or an ad's checked against its
    /// brief's claims.
    Metadata(String),
    /// The ideas proposed and ranked for the channel.
    Themes(String),
    /// The persona's look.
    Look(String),
    /// One take of a capture: its prompt, test, draft and final.
    Take {
        project: String,
        capture: String,
        position: u32,
    },
    /// The product's sheet: researched on the web, or written from the
    /// brief.
    Sheet(String),
    /// The ad angles proposed and ranked for the product, for a channel or
    /// a loose audience (`target`, the one's id: they never match).
    AdAngles {
        product: String,
        target: String,
    },
    /// A backdrop drawn for the project's product shots (#285).
    Backdrop(String),
    /// A concept image drawn for the product (#280).
    Concept(String),
    /// The pose sheets of the world character (#823), one step at a time.
    PoseSheet(String),
    /// The product being cut out of one of its photos (#300).
    Cutout(String),
    /// Claude's reply to a request in a scene's chat (#368): the project
    /// and the scene's position.
    SceneChat {
        project: String,
        scene: usize,
    },
    /// A scene's motion guide, written, drawn and checked (#625): the
    /// project and the scene's position.
    SceneGuide {
        project: String,
        scene: usize,
    },
    /// The learning of a learned style: the analyses of its reference
    /// videos (#384).
    Style(String),
    /// Claude's answer to a help question (#421): one at a time for the
    /// whole profile, whatever it is about.
    Help,
    /// The video's dossier: researched in passes (#436), and later its
    /// story bible (#437).
    Dossier(String),
    /// The media review of the video's candidates (#441): one run at a
    /// time, so no thumbnail is paid for twice.
    MediaReview(String),
    /// The AI review of one kind of thing of the video (#789): one at a
    /// time. It is no work on the thing itself, which it only reads.
    Review {
        project: String,
        kind: String,
    },
    /// The reading of a file, by its fingerprint (#706): two sources of
    /// one file would pay for the same words twice.
    Reading(String),
    /// The search for highlights in a source video, by the source (#707):
    /// each has its own request and its own list.
    Highlights(String),
    /// The video of a highlight, being cut from its source (#709).
    Making(String),
    /// Another voice for the video of a highlight (#714).
    Voice(String),
    /// What a narrator says at one end of a highlight (#715), written or
    /// read.
    NarratedPart {
        project: String,
        place: PartPlace,
    },
    /// A highlight's captions, being translated (#718).
    Captions(String),
    /// A soundtrack being composed (#714): one at a time.
    Soundtrack,
}

/// The fields the payloads of these jobs name what they work on with.
#[derive(Deserialize)]
struct WorksOn {
    #[serde(default)]
    character: Option<String>,
    #[serde(default)]
    project: Option<String>,
    #[serde(default)]
    channel: Option<String>,
    #[serde(default)]
    persona: Option<String>,
    #[serde(default)]
    capture: Option<String>,
    #[serde(default)]
    position: Option<u32>,
    #[serde(default)]
    product: Option<String>,
    /// The product's photo a cutout is made of (#300).
    #[serde(default)]
    photo: Option<String>,
    /// A claims check of an ad's post texts, rather than its script.
    #[serde(default)]
    posts: bool,
    /// The scene a scene chat reply is about.
    #[serde(default)]
    scene: Option<usize>,
    /// The learned style a learning job is of.
    #[serde(default)]
    style: Option<String>,
    /// The loose audience ad angles are written for (#692).
    #[serde(default)]
    audience: Option<String>,
    /// The file a reading is of.
    #[serde(default)]
    fingerprint: Option<String>,
    /// The kind of an AI review.
    #[serde(default)]
    review: Option<String>,
    /// The source video highlights are looked for in.
    #[serde(default)]
    source: Option<String>,
    /// The end of a highlight a narrated part is at.
    #[serde(default)]
    place: Option<PartPlace>,
}

impl Work {
    /// What `job` works on; `None` for a job of another kind.
    pub(crate) fn of(job: &Job) -> Option<Self> {
        let kind = job.kind();
        if !matches!(
            kind,
            JobKind::ScriptGeneration
                | JobKind::ClaimsCheck
                | JobKind::Localization
                | JobKind::Chapters
                | JobKind::Thumbnail
                | JobKind::ThumbnailImage
                | JobKind::MusicPrompt
                | JobKind::Metadata
                | JobKind::ThemeSuggestion
                | JobKind::ThemeRanking
                | JobKind::PersonaLook
                | JobKind::TakePrompt
                | JobKind::PerformedTake
                | JobKind::ProductResearch
                | JobKind::AdAngleSuggestion
                | JobKind::AdAngleRanking
                | JobKind::ShotBackdrop
                | JobKind::ProductConcept
                | JobKind::ProductCutout
                | JobKind::PoseSheet
                | JobKind::SceneChat
                | JobKind::SceneGuide
                | JobKind::StyleLearning
                | JobKind::HelpQuestion
                | JobKind::DossierResearch
                | JobKind::DossierCheck
                | JobKind::ContentReview
                | JobKind::MediaReview
                | JobKind::SourceReading
                | JobKind::HighlightFinding
                | JobKind::HighlightMaking
                | JobKind::HighlightVoice
                | JobKind::NarratedPart
                | JobKind::CaptionTranslation
                | JobKind::Soundtrack
        ) {
            return None;
        }
        let on: WorksOn = serde_json::from_str(job.payload()).ok()?;
        Some(match kind {
            // A check of the post texts works on the metadata it reads.
            JobKind::ClaimsCheck if on.posts => Self::Metadata(on.project?),
            JobKind::ScriptGeneration | JobKind::ClaimsCheck | JobKind::DossierCheck => {
                Self::Script(on.project?)
            }
            // With a channel it makes a version of the project for it;
            // without, it adapts the version's script again.
            JobKind::Localization => match on.channel {
                Some(_) => Self::Versions(on.project?),
                None => Self::Script(on.project?),
            },
            JobKind::Chapters => Self::Chapters(on.project?),
            JobKind::Thumbnail | JobKind::ThumbnailImage => Self::Thumbnail(on.project?),
            JobKind::MusicPrompt => Self::MusicPrompt(on.project?),
            JobKind::Metadata => Self::Metadata(on.project?),
            JobKind::ThemeSuggestion | JobKind::ThemeRanking => Self::Themes(on.channel?),
            JobKind::PersonaLook => Self::Look(on.persona?),
            JobKind::TakePrompt | JobKind::PerformedTake => Self::Take {
                project: on.project?,
                capture: on.capture?,
                position: on.position?,
            },
            JobKind::ProductResearch => Self::Sheet(on.product?),
            JobKind::AdAngleSuggestion | JobKind::AdAngleRanking => Self::AdAngles {
                product: on.product?,
                target: on.channel.or(on.audience)?,
            },
            JobKind::ShotBackdrop => Self::Backdrop(on.project?),
            JobKind::ProductConcept => Self::Concept(on.product?),
            JobKind::ProductCutout => Self::Cutout(on.photo?),
            JobKind::PoseSheet => Self::PoseSheet(on.character?),
            JobKind::SceneChat => Self::SceneChat {
                project: on.project?,
                scene: on.scene?,
            },
            JobKind::SceneGuide => Self::SceneGuide {
                project: on.project?,
                scene: on.scene?,
            },
            JobKind::StyleLearning => Self::Style(on.style?),
            JobKind::HelpQuestion => Self::Help,
            JobKind::DossierResearch => Self::Dossier(on.project?),
            JobKind::ContentReview => Self::Review {
                project: on.project?,
                kind: on.review?,
            },
            JobKind::MediaReview => Self::MediaReview(on.project?),
            JobKind::SourceReading => Self::Reading(on.fingerprint?),
            JobKind::HighlightFinding => Self::Highlights(on.source?),
            JobKind::HighlightVoice => Self::Voice(on.project?),
            JobKind::NarratedPart => Self::NarratedPart {
                project: on.project?,
                place: on.place?,
            },
            JobKind::CaptionTranslation => Self::Captions(on.project?),
            JobKind::Soundtrack => Self::Soundtrack,
            // One that hears its stretch first works on the file's reading.
            JobKind::HighlightMaking => match on.fingerprint {
                Some(file) => Self::Reading(file),
                None => Self::Making(on.project?),
            },
            _ => return None,
        })
    }
}

impl Bardo {
    /// Whether `job` is at work: queued or running, or no longer reading
    /// so while this process still runs its handler. A cancelled job reads
    /// cancelled at once, and its handler may still be in a paid request
    /// it has yet to give up, or saving what that request brought.
    pub(crate) fn at_work(&self, job: &Job) -> bool {
        job.state().is_active() || self.jobs.runs_here(job.id())
    }

    /// Whether a job is at work on `work`: the latest, an older one
    /// queued again from Jobs, or one that was cancelled and is still
    /// stopping.
    pub(crate) fn work_busy(&self, work: &Work) -> bool {
        self.jobs()
            .iter()
            .any(|job| self.at_work(job) && Work::of(job).as_ref() == Some(work))
    }

    /// A paid answer for `work` that is asked for again: the latest job on
    /// `work`, failed or cancelled, that holds an answer it has yet to
    /// apply ([`Kept`]) and that `same` says asked for the same thing. Its
    /// stage queues that job again instead of starting a new one, so
    /// nothing is asked of Claude, or of the budget.
    pub(crate) fn kept_answer(&self, work: &Work, same: impl Fn(&Job) -> bool) -> Option<JobId> {
        self.jobs()
            .into_iter()
            .rev()
            .find(|job| Work::of(job).as_ref() == Some(work))
            .filter(|job| job.can_retry() && Kept::held_by(job) && same(job))
            .map(|job| job.id())
    }

    /// Whether queueing `job` again would put it beside another job at
    /// work on the same thing, itself included until the run that was
    /// cancelled has returned.
    pub(crate) fn retry_beside_its_work(&self, job: &Job) -> bool {
        self.review_beside_another(job)
            .unwrap_or_else(|| Work::of(job).is_some_and(|work| self.work_busy(&work)))
    }
}

#[cfg(test)]
mod tests {
    use bardo_domain::ProfileId;

    use super::*;

    fn work(kind: JobKind, payload: serde_json::Value) -> Option<Work> {
        Work::of(&Job::new(ProfileId::new(), kind, payload.to_string()))
    }

    #[test]
    fn each_text_job_names_what_it_works_on() {
        let on_project = serde_json::json!({"project": "p", "prompt": "…"});
        for (kind, expected) in [
            (JobKind::ScriptGeneration, Work::Script("p".into())),
            // A check works on the script it reads.
            (JobKind::ClaimsCheck, Work::Script("p".into())),
            (JobKind::Chapters, Work::Chapters("p".into())),
            (JobKind::Thumbnail, Work::Thumbnail("p".into())),
            (JobKind::ThumbnailImage, Work::Thumbnail("p".into())),
            (JobKind::ShotBackdrop, Work::Backdrop("p".into())),
            (JobKind::MusicPrompt, Work::MusicPrompt("p".into())),
            (JobKind::Metadata, Work::Metadata("p".into())),
            // Without a channel, the version's script is adapted again.
            (JobKind::Localization, Work::Script("p".into())),
        ] {
            assert_eq!(work(kind, on_project.clone()), Some(expected), "{kind:?}");
        }
        assert_eq!(
            work(
                JobKind::Localization,
                serde_json::json!({"project": "p", "channel": "c", "version": "v"})
            ),
            Some(Work::Versions("p".into()))
        );
        // A check of an ad's post texts works on the metadata it reads.
        assert_eq!(
            work(
                JobKind::ClaimsCheck,
                serde_json::json!({"project": "p", "posts": true})
            ),
            Some(Work::Metadata("p".into()))
        );
        for kind in [JobKind::ThemeSuggestion, JobKind::ThemeRanking] {
            assert_eq!(
                work(kind, serde_json::json!({"channel": "c", "niche": "n"})),
                Some(Work::Themes("c".into()))
            );
        }
        assert_eq!(
            work(JobKind::PersonaLook, serde_json::json!({"persona": "n"})),
            Some(Work::Look("n".into()))
        );
        let take = Work::Take {
            project: "p".into(),
            capture: "c".into(),
            position: 2,
        };
        for kind in [JobKind::TakePrompt, JobKind::PerformedTake] {
            let payload = serde_json::json!({
                "project": "p", "capture": "c", "position": 2, "persona": "n"
            });
            assert_eq!(work(kind, payload), Some(take.clone()));
        }
        assert_eq!(
            work(
                JobKind::ProductResearch,
                serde_json::json!({"product": "d", "source": "research"})
            ),
            Some(Work::Sheet("d".into()))
        );
        for kind in [JobKind::AdAngleSuggestion, JobKind::AdAngleRanking] {
            assert_eq!(
                work(kind, serde_json::json!({"product": "d", "channel": "c"})),
                Some(Work::AdAngles {
                    product: "d".into(),
                    target: "c".into(),
                })
            );
            // A loose audience's (#692).
            assert_eq!(
                work(kind, serde_json::json!({"product": "d", "audience": "a"})),
                Some(Work::AdAngles {
                    product: "d".into(),
                    target: "a".into(),
                })
            );
        }
        // Two sources of one file share its reading, not their highlights.
        let source = serde_json::json!({"source": "s", "fingerprint": "f"});
        assert_eq!(
            work(JobKind::SourceReading, source.clone()),
            Some(Work::Reading("f".into()))
        );
        assert_eq!(
            work(JobKind::HighlightFinding, source),
            Some(Work::Highlights("s".into()))
        );
        // The two ends of a highlight are worked on side by side.
        assert_eq!(
            work(
                JobKind::NarratedPart,
                serde_json::json!({"project": "p", "place": "closing", "step": "read"})
            ),
            Some(Work::NarratedPart {
                project: "p".into(),
                place: PartPlace::Closing,
            })
        );
        // One reply at a time per scene, each scene on its own.
        assert_eq!(
            work(
                JobKind::SceneChat,
                serde_json::json!({"project": "p", "plan": "l", "scene": 2, "request": "r"})
            ),
            Some(Work::SceneChat {
                project: "p".into(),
                scene: 2,
            })
        );
        // One help answer at a time for the whole profile.
        assert_eq!(
            work(
                JobKind::HelpQuestion,
                serde_json::json!({"conversation": "c", "question": "q"})
            ),
            Some(Work::Help)
        );
    }

    #[test]
    fn other_jobs_and_unreadable_payloads_name_nothing() {
        assert_eq!(
            work(JobKind::Render, serde_json::json!({"project": "p"})),
            None
        );
        assert_eq!(
            work(JobKind::ScenePlan, serde_json::json!({"project": "p"})),
            None
        );
        assert_eq!(
            work(JobKind::Chapters, serde_json::json!({"channel": "c"})),
            None
        );
        assert_eq!(
            Work::of(&Job::new(ProfileId::new(), JobKind::Chapters, "not json")),
            None
        );
    }
}
